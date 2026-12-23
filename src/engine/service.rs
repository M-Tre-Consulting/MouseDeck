use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use evdev::Device;

use crate::config::{ActionConfig, ConfigManager};
use crate::drivers::remap::{GestureResult, RemapDriver};
use crate::drivers::{nodes, registry};
use crate::engine::emitter::UInputEmitter;

/// Un controllo del mouse è stato attivato.
#[derive(Clone)]
pub struct GestureEvent {
    pub trigger_id: String,
    pub action: ActionConfig,
    pub timestamp: String,
}

impl GestureEvent {
    fn now(trigger_id: &str, action: &ActionConfig) -> Self {
        Self {
            trigger_id: trigger_id.to_string(),
            action: action.clone(),
            timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
        }
    }
}

/// Riceve gli eventi sul thread del motore.
pub type GestureListener = Arc<dyn Fn(GestureEvent) + Send + Sync>;

pub struct RemapperService {
    listener: GestureListener,
    config_mgr: Arc<Mutex<ConfigManager>>,
    emitter: Arc<Mutex<UInputEmitter>>,
}

impl RemapperService {
    pub fn new(listener: GestureListener, config_mgr: Arc<Mutex<ConfigManager>>) -> Self {
        let emitter = Arc::new(Mutex::new(UInputEmitter::new()));
        Self {
            listener,
            config_mgr,
            emitter,
        }
    }

    pub fn start(&self) {
        let listener = self.listener.clone();
        let cfg_mgr = self.config_mgr.clone();
        let emitter = self.emitter.clone();

        thread::spawn(move || {
            loop {
                // Check if remapping is enabled
                let (is_enabled, active_driver_id) = {
                    let cfg = cfg_mgr.lock().unwrap().load();
                    (cfg.enabled, cfg.active_driver.clone())
                };

                if !is_enabled {
                    thread::sleep(Duration::from_millis(1000));
                    continue;
                }

                let Some(definition) = registry::current().get(&active_driver_id).cloned() else {
                    // Unknown device, or its file was removed
                    thread::sleep(Duration::from_millis(1500));
                    continue;
                };

                // Identify target input node
                let Some(target_path) = nodes::find_node(&definition, &nodes::list_nodes()).map(|n| n.path.clone()) else {
                    thread::sleep(Duration::from_millis(1500));
                    continue;
                };

                // Open device
                let mut dev = match Device::open(&target_path) {
                    Ok(d) => d,
                    Err(_) => {
                        // Permission denied or node disappeared
                        thread::sleep(Duration::from_millis(2000));
                        continue;
                    }
                };

                // Check if virtual device (/dev/uinput) is ready BEFORE attempting exclusive grab!
                // If /dev/uinput is not accessible, grabbing would swallow all pointer events
                // and freeze the mouse cursor.
                let uinput_ready = emitter.lock().unwrap().is_ready();
                let mut is_grabbed = if !uinput_ready {
                    eprintln!("[RemapperService] WARNING: /dev/uinput not ready or missing permissions.");
                    eprintln!("[RemapperService] Exclusive grab DISABLED: running as a passive monitor (the pointer will not freeze).");
                    false
                } else {
                    match dev.grab() {
                        Ok(_) => {
                            println!("[RemapperService] Grabbed {}.", target_path);
                            true
                        }
                        Err(e) => {
                            eprintln!("[RemapperService] Cannot grab {} exclusively (monitoring only): {}", target_path, e);
                            false
                        }
                    }
                };

                let mut driver = RemapDriver::new(&definition);
                let mut last_grab_check = std::time::Instant::now();

                // Event loop for this device
                loop {
                    // Check if still enabled and driver hasn't changed
                    let (enabled, current_driver_id) = {
                        let cfg = cfg_mgr.lock().unwrap().load();
                        (cfg.enabled, cfg.active_driver.clone())
                    };

                    if !enabled || current_driver_id != active_driver_id {
                        break;
                    }

                    // Restart with the new definition when the device file was edited
                    if registry::current().get(&active_driver_id) != Some(&definition) {
                        break;
                    }

                    // If not grabbed yet (e.g. waiting for permissions), periodically try to promote to grab
                    if !is_grabbed && last_grab_check.elapsed() > Duration::from_secs(2) {
                        last_grab_check = std::time::Instant::now();
                        if emitter.lock().unwrap().is_ready() {
                            match dev.grab() {
                                Ok(_) => {
                                    println!("[RemapperService] /dev/uinput is now accessible: grabbed {}.", target_path);
                                    is_grabbed = true;
                                }
                                Err(e) => {
                                    eprintln!("[RemapperService] Grab attempt failed: {}", e);
                                }
                            }
                        }
                    }

                    let mut needs_ungrab = false;
                    let should_break = match dev.fetch_events() {
                        Ok(events) => {
                            for ev in events {
                                let res = match ev.event_type() {
                                    evdev::EventType::KEY => driver.process_key(ev.code(), ev.value()),
                                    evdev::EventType::RELATIVE => driver.process_axis(ev.code(), ev.value()),
                                    evdev::EventType::SYNCHRONIZATION => GestureResult::PassThrough,
                                    _ => GestureResult::PassThrough,
                                };

                                match res {
                                    GestureResult::Trigger(trigger_id) => {
                                        let cfg = cfg_mgr.lock().unwrap().load();
                                        if let Some(action) = cfg.action_for(&trigger_id) {
                                            listener(GestureEvent::now(&trigger_id, &action));
                                            if action.action_type == "passthrough" {
                                                if is_grabbed && !emitter.lock().unwrap().emit_raw_event(&ev) {
                                                    is_grabbed = false;
                                                    needs_ungrab = true;
                                                    eprintln!("[RemapperService] Fail-safe: releasing the grab so the mouse does not freeze.");
                                                }
                                            } else {
                                                emitter.lock().unwrap().execute_action(&action);

                                            }
                                        } else if is_grabbed && !emitter.lock().unwrap().emit_raw_event(&ev) {
                                            // Unmapped: pass through original event
                                            is_grabbed = false;
                                            needs_ungrab = true;
                                            eprintln!("[RemapperService] Fail-safe: releasing the grab so the mouse does not freeze.");
                                        }
                                    }
                                    GestureResult::TriggerRelease(trigger_id) => {
                                        let cfg = cfg_mgr.lock().unwrap().load();
                                        let is_passthrough = match cfg.action_for(&trigger_id) {
                                            Some(action) => action.action_type == "passthrough",
                                            None => true, // unmapped buttons default to passthrough
                                        };

                                        if is_passthrough && is_grabbed && !emitter.lock().unwrap().emit_raw_event(&ev) {
                                            is_grabbed = false;
                                            needs_ungrab = true;
                                            eprintln!("[RemapperService] Fail-safe: releasing the grab so the mouse does not freeze.");
                                        }
                                        // Custom mapped actions consume release automatically
                                    }
                                    GestureResult::PassThrough => {
                                        if is_grabbed && !emitter.lock().unwrap().emit_raw_event(&ev) {
                                            is_grabbed = false;
                                            needs_ungrab = true;
                                            eprintln!("[RemapperService] Fail-safe: releasing the grab so the mouse does not freeze.");
                                        }
                                    }
                                    GestureResult::Consume => {
                                        // Consumed, do not forward
                                    }
                                }
                            }
                            false
                        }
                        Err(e) => {
                            eprintln!("[RemapperService] Cannot read events (disconnected?): {}", e);
                            true
                        }
                    };

                    if needs_ungrab {
                        let _ = dev.ungrab();
                    }

                    if should_break {
                        break;
                    }
                }

                if is_grabbed {
                    let _ = dev.ungrab();
                }
                thread::sleep(Duration::from_millis(1000));
            }
        });
    }

    pub fn simulate_trigger(&self, trigger_id: &str) {
        let cfg = self.config_mgr.lock().unwrap().load();
        if let Some(action) = cfg.action_for(trigger_id) {
            self.emitter.lock().unwrap().execute_action(&action);

            (self.listener)(GestureEvent::now(trigger_id, &action));
        }
    }
}

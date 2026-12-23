//! Collega l'interfaccia Slint (`ui/*.slint`) alla configurazione e al motore.

use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, VecModel};

use crate::autostart::{is_autostart_enabled, set_autostart};
use crate::bluetooth::info::BluetoothDeviceInfo;
use crate::bluetooth::monitor::BluetoothManager;
use crate::config::{get_preset_mappings, ActionConfig, AppConfig, ConfigManager, Theme as ThemeChoice};
use crate::drivers::definition::{Control, DeviceDefinition, LocalizedText};
use crate::drivers::registry::{self, Registry};
use crate::engine::emitter::validate_action;
use crate::engine::service::{GestureEvent, RemapperService};
use crate::i18n;
use crate::permissions::{check_permissions, run_restore_permissions, run_setup_permissions, PermissionStatus};

slint::include_modules!();

const POLL_INTERVAL: Duration = Duration::from_secs(4);
const HIGHLIGHT_TIME: Duration = Duration::from_millis(700);
const HISTORY_LEN: usize = 30;

type SharedConfig = Arc<Mutex<ConfigManager>>;

/// Stato del sistema raccolto fuori dal thread dell'interfaccia.
struct Snapshot {
    device: Option<BluetoothDeviceInfo>,
    permissions: PermissionStatus,
}

struct Ui {
    window: MainWindow,
    tray: Option<Tray>,
    config: SharedConfig,
    service: RemapperService,
    refresh: Sender<()>,
    history: Rc<VecModel<EventRow>>,
    highlight: Timer,
    device: RefCell<Option<BluetoothDeviceInfo>>,
    /// Ultimo stato disegnato: i modelli si ricreano solo se cambia qualcosa,
    /// per non perdere scorrimento e puntatore a ogni aggiornamento.
    drawn: RefCell<String>,
}

thread_local! {
    static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) };
}

/// Esegue `f` sul thread dell'interfaccia, da qualunque thread.
fn on_ui(f: impl FnOnce(&Rc<Ui>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        let ui = UI.with_borrow(Clone::clone);
        if let Some(ui) = ui {
            f(&ui);
        }
    });
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

fn tr<'a>(italian: bool, it: &'a str, en: &'a str) -> &'a str {
    if italian { it } else { en }
}

/// Nome di un tasto come lo accetta il motore; `None` se non è supportato.
fn key_name(text: &str) -> Option<String> {
    let named = [
        (Key::Backspace, "Backspace"),
        (Key::Tab, "Tab"),
        (Key::Backtab, "Tab"),
        (Key::Return, "Enter"),
        (Key::Escape, "Escape"),
        (Key::Delete, "Delete"),
        (Key::Space, "Space"),
        (Key::UpArrow, "Up"),
        (Key::DownArrow, "Down"),
        (Key::LeftArrow, "Left"),
        (Key::RightArrow, "Right"),
        (Key::Insert, "Insert"),
        (Key::Home, "Home"),
        (Key::End, "End"),
        (Key::PageUp, "Page_Up"),
        (Key::PageDown, "Page_Down"),
        (Key::SysReq, "Print"),
        (Key::F1, "F1"),
        (Key::F2, "F2"),
        (Key::F3, "F3"),
        (Key::F4, "F4"),
        (Key::F5, "F5"),
        (Key::F6, "F6"),
        (Key::F7, "F7"),
        (Key::F8, "F8"),
        (Key::F9, "F9"),
        (Key::F10, "F10"),
        (Key::F11, "F11"),
        (Key::F12, "F12"),
    ];
    let mut chars = text.chars();
    let (c, None) = (chars.next()?, chars.next()) else { return None };
    if let Some((_, name)) = named.into_iter().find(|(key, _)| char::from(*key) == c) {
        return Some(name.to_string());
    }
    match c {
        // `+` separa i tasti di una combinazione
        '+' => Some("plus".to_string()),
        '-' => Some("minus".to_string()),
        '=' => Some("equal".to_string()),
        c if c.is_ascii_alphanumeric() => Some(c.to_ascii_lowercase().to_string()),
        _ => None,
    }
}

/// Azioni proposte nell'editor: valore, nome italiano, nome inglese.
type Choices = &'static [(&'static str, &'static str, &'static str)];

const SHORTCUTS: Choices = &[
    ("Ctrl+c", "Copia", "Copy"),
    ("Ctrl+v", "Incolla", "Paste"),
    ("Ctrl+z", "Annulla", "Undo"),
    ("Ctrl+y", "Ripeti", "Redo"),
    ("Super", "Panoramica", "Overview"),
    ("Super+Page_Up", "Area prec.", "Prev. workspace"),
    ("Super+Page_Down", "Area succ.", "Next workspace"),
    ("Alt+F4", "Chiudi finestra", "Close window"),
    ("Ctrl+t", "Nuova scheda", "New tab"),
    ("Ctrl+w", "Chiudi scheda", "Close tab"),
    ("Ctrl+Shift+Tab", "Scheda prec.", "Previous tab"),
    ("Ctrl+Tab", "Scheda succ.", "Next tab"),
];
const MEDIA: Choices = &[
    ("VolumeUp", "Alza volume", "Volume up"),
    ("VolumeDown", "Abbassa volume", "Volume down"),
    ("Mute", "Disattiva audio", "Mute"),
    ("PlayPause", "Riproduci / Pausa", "Play / Pause"),
    ("NextTrack", "Brano successivo", "Next track"),
    ("PreviousTrack", "Brano precedente", "Previous track"),
];
const BUTTONS: Choices = &[
    ("BTN_MIDDLE", "Clic centrale", "Middle click"),
    ("BTN_SIDE", "Indietro", "Back"),
    ("BTN_EXTRA", "Avanti", "Forward"),
    ("BTN_LEFT", "Clic sinistro", "Left click"),
    ("BTN_RIGHT", "Clic destro", "Right click"),
];

fn choices(items: Choices, italian: bool) -> ModelRc<Choice> {
    model(items.iter().map(|(value, it, en)| Choice { value: (*value).into(), label: tr(italian, it, en).into() }).collect())
}

fn known_labels(kind: &str, value: &str) -> Option<(&'static str, &'static str)> {
    let items = match kind {
        "key_combo" => SHORTCUTS,
        "media" => MEDIA,
        "mouse_button" => BUTTONS,
        _ => return None,
    };
    items.iter().find(|(v, ..)| *v == value).map(|(_, it, en)| (*it, *en))
}

fn is_known_label(kind: &str, value: &str, name: &str) -> bool {
    name == value || known_labels(kind, value).is_some_and(|(it, en)| name == it || name == en)
}

/// Nome da mostrare: quello scelto, altrimenti quello proposto, altrimenti il valore.
fn action_name(kind: &str, value: &str, name: &str, italian: bool) -> String {
    match known_labels(kind, value) {
        // Le versioni precedenti salvavano anche i nomi proposti
        _ if !name.is_empty() && !is_known_label(kind, value, name) => name,
        Some((it, en)) => tr(italian, it, en),
        None => value,
    }
    .to_string()
}

/// Data del backup (RFC 3339, UTC) nell'ora locale.
fn local_time(timestamp: &str) -> String {
    let format = tr(i18n::italian(), "%d/%m/%Y %H:%M", "%Y-%m-%d %H:%M");
    chrono::DateTime::parse_from_rfc3339(timestamp)
        .map(|t| t.with_timezone(&chrono::Local).format(format).to_string())
        .unwrap_or_else(|_| timestamp.to_string())
}

fn control_row(control: &Control, config: &AppConfig, language: &str) -> ControlRow {
    let action = config.action_for(&control.id).unwrap_or_else(|| ActionConfig {
        action_type: "passthrough".into(),
        value: String::new(),
        name: Default::default(),
    });
    let italian = language == "it";
    let keys: Vec<SharedString> = if action.action_type == "key_combo" {
        action.value.split('+').map(|k| pretty_key(k.trim()).into()).collect()
    } else {
        Vec::new()
    };
    let name = match action.action_type.as_str() {
        "passthrough" => tr(italian, "Comportamento originale", "Original behavior").to_string(),
        "disabled" => tr(italian, "Nessuna azione", "No action").to_string(),
        kind => action_name(kind, &action.value, action.name.get(language), italian),
    };
    ControlRow {
        id: control.id.as_str().into(),
        name: control.name.get(language).into(),
        description: control.description.as_ref().map_or("", |d| d.get(language)).into(),
        icon: control.icon.as_deref().unwrap_or("mouse").into(),
        action_type: action.action_type.into(),
        action_value: action.value.into(),
        action_name: name.into(),
        keys: model(keys),
        has_position: control.position.is_some(),
        x: control.position.map_or(0.0, |p| p.x),
        y: control.position.map_or(0.0, |p| p.y),
    }
}

fn pretty_key(key: &str) -> String {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) => (first.to_uppercase().collect::<String>() + chars.as_str()).replace('_', " "),
        None => String::new(),
    }
}

/// Controlli raggruppati nell'ordine in cui compaiono nel file.
fn control_groups(def: &DeviceDefinition, rows: &[ControlRow], language: &str) -> Vec<ControlGroup> {
    let mut groups: Vec<(Option<&String>, Vec<ControlRow>)> = Vec::new();
    for (control, row) in def.controls.iter().zip(rows) {
        let key = control.group.as_ref();
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, controls)) => controls.push(row.clone()),
            None => groups.push((key, vec![row.clone()])),
        }
    }
    groups
        .into_iter()
        .map(|(key, controls)| ControlGroup {
            title: key
                .and_then(|k| def.groups.get(k))
                .map_or(tr(language == "it", "Controlli", "Controls"), |t| t.get(language))
                .into(),
            controls: model(controls),
        })
        .collect()
}

fn spec_rows(def: Option<&DeviceDefinition>, device: Option<&BluetoothDeviceInfo>, italian: bool) -> Vec<InfoRow> {
    let language = tr(italian, "it", "en");
    let info = def.map(|d| &d.info);
    let text = |t: Option<&LocalizedText>| t.map(|t| t.get(language).to_string());
    [
        (tr(italian, "Indirizzo", "Address"), device.map(|d| d.address.clone())),
        (
            tr(italian, "ID hardware", "Hardware ID"),
            device.and_then(|d| Some(format!("{}:{}", d.vendor_id.as_ref()?, d.product_id.as_ref()?))),
        ),
        (tr(italian, "Connessione", "Connection"), info.and_then(|i| i.connection.clone())),
        (tr(italian, "Sensore", "Sensor"), text(info.and_then(|i| i.sensor.as_ref()))),
        (tr(italian, "Interruttori", "Switches"), text(info.and_then(|i| i.switches.as_ref()))),
        (tr(italian, "Alimentazione", "Power"), text(info.and_then(|i| i.battery.as_ref()))),
    ]
    .into_iter()
    .filter_map(|(label, value)| Some(InfoRow { label: label.into(), value: value?.into() }))
    .collect()
}

impl Ui {
    fn config(&self) -> AppConfig {
        self.config.lock().unwrap().load()
    }

    /// Modifica e salva la configurazione, poi ridisegna.
    fn change_config(&self, change: impl FnOnce(&mut AppConfig)) -> Result<(), String> {
        let result = {
            let manager = self.config.lock().unwrap();
            let mut config = manager.load();
            change(&mut config);
            manager.save(&config)
        };
        self.draw();
        result
    }

    fn report(&self, result: Result<String, String>) {
        let app = self.window.global::<App>();
        app.set_result_ok(result.is_ok());
        app.set_result_text(result.unwrap_or_else(|e| e).into());
    }

    fn report_error(&self, result: Result<(), String>) {
        if let Err(e) = result {
            self.report(Err(e));
            self.window.global::<App>().set_page(3);
        }
    }

    /// Esegue un'operazione lenta in un altro thread, bloccando i pulsanti.
    fn run_busy(&self, work: impl FnOnce() -> Option<Result<String, String>> + Send + 'static) {
        self.window.global::<App>().set_busy(true);
        let refresh = self.refresh.clone();
        thread::spawn(move || {
            let result = work();
            on_ui(move |ui| {
                ui.window.global::<App>().set_busy(false);
                if let Some(result) = result {
                    ui.report(result);
                }
            });
            let _ = refresh.send(());
        });
    }

    fn apply_snapshot(&self, snapshot: Snapshot) {
        let app = self.window.global::<App>();
        let p = snapshot.permissions;
        app.set_uinput_ok(p.uinput_accessible);
        app.set_nodes_ok(p.input_nodes_accessible);
        app.set_rules_installed(p.rules_installed);
        app.set_backup_exists(p.backup_exists);
        app.set_backup_time(p.backup_timestamp.map(|t| local_time(&t)).unwrap_or_default().into());
        app.set_autostart(is_autostart_enabled());
        *self.device.borrow_mut() = snapshot.device;
        self.draw();
    }

    /// Allinea l'interfaccia a configurazione, file dei dispositivi e mouse.
    fn draw(&self) {
        let config = self.config();
        if i18n::set_italian(config.italian()) {
            registry::reload();
        }
        let registry = registry::current();
        let device = self.device.borrow();
        let signature = format!("{:?}{:?}{:?}", config, registry, device);
        if *self.drawn.borrow() == signature {
            return;
        }
        *self.drawn.borrow_mut() = signature;

        let italian = config.italian();
        let language = tr(italian, "it", "en");
        let editor = self.window.global::<Editor>();
        editor.set_shortcuts(choices(SHORTCUTS, italian));
        editor.set_media(choices(MEDIA, italian));
        editor.set_buttons(choices(BUTTONS, italian));
        self.window.global::<L>().set_italian(italian);
        if let Some(tray) = &self.tray {
            tray.set_italian(italian);
        }
        let theme = self.window.global::<Theme>();
        theme.set_preference(config.theme as i32);
        theme.invoke_apply();

        let app = self.window.global::<App>();
        app.set_enabled(config.enabled);

        let def = registry.get(&config.active_driver).map(|d| d.as_ref());
        app.set_device_name(match (device.as_ref(), def) {
            (Some(d), _) => d.alias.as_str().into(),
            (None, Some(def)) => def.name.as_str().into(),
            (None, None) => tr(italian, "Nessun mouse", "No mouse").into(),
        });
        app.set_connected(device.as_ref().is_some_and(|d| d.connected));
        app.set_battery(device.as_ref().and_then(|d| d.battery_percentage).map_or(-1, i32::from));
        app.set_battery_text(tr(italian, "Livello batteria non disponibile", "Battery level not available").into());
        // Le specifiche sono del mouse collegato, anche se il modello scelto è un altro
        let detected = device.as_ref().and_then(|d| registry.get(d.driver_id.as_ref()?)).map(|d| d.as_ref());
        app.set_specs(model(spec_rows(detected.or(def), device.as_ref(), italian)));

        app.set_definitions(model(registry.devices.iter().map(|d| d.definition.name.as_str().into()).collect()));
        let index = registry.devices.iter().position(|d| d.definition.id == config.active_driver);
        app.set_definition_index(index.map_or(-1, |i| i as i32));
        app.set_definition_name(def.map_or("", |d| d.name.as_str()).into());
        app.set_diagram(def.map_or("generic", |d| d.diagram.as_str()).into());
        let photo = def.and_then(|d| d.image.as_ref()).and_then(|file| {
            slint::Image::load_from_path(&registry::devices_dir().join(file))
                .inspect_err(|_| eprintln!("[Ui] Cannot read image: {}", file))
                .ok()
        });
        app.set_has_photo(photo.is_some());
        app.set_photo(photo.unwrap_or_default());

        let rows: Vec<ControlRow> =
            def.map_or_else(Vec::new, |d| d.controls.iter().map(|c| control_row(c, &config, language)).collect());
        app.set_groups(model(def.map_or_else(Vec::new, |d| control_groups(d, &rows, language))));
        app.set_controls(model(rows));

        let mut presets: Vec<SharedString> = vec![tr(italian, "Predefinito (dal file)", "Default (from file)").into()];
        presets.extend(def.into_iter().flat_map(|d| &d.presets).map(|p| p.label.get(language).into()));
        let preset_index = app.get_preset_index().clamp(0, presets.len() as i32 - 1);
        app.set_presets(model(presets));
        app.set_preset_index(preset_index);

        self.draw_files(&registry);
    }

    fn draw_files(&self, registry: &Registry) {
        let app = self.window.global::<App>();
        app.set_device_files(model(
            registry
                .devices
                .iter()
                .map(|d| DeviceFile {
                    name: d.definition.name.as_str().into(),
                    source: d.file.as_deref().unwrap_or("").into(),
                })
                .collect(),
        ));
        app.set_file_errors(model(
            registry
                .errors
                .iter()
                .map(|e| FileError { file: e.file.as_str().into(), message: e.message.as_str().into() })
                .collect(),
        ));
    }

    fn show_event(&self, event: GestureEvent) {
        let app = self.window.global::<App>();
        let rows = app.get_controls();
        let row = rows.iter().find(|r| r.id == event.trigger_id.as_str());
        let action = match event.action.action_type.as_str() {
            // Testo tradotto, già pronto nella riga
            "passthrough" | "disabled" => row.as_ref().map(|r| r.action_name.clone()).unwrap_or_default(),
            kind => {
                let name = event.action.name.get(i18n::code());
                action_name(kind, &event.action.value, name, i18n::italian()).into()
            }
        };
        let entry = EventRow {
            time: event.timestamp.into(),
            control: row.map_or_else(|| event.trigger_id.as_str().into(), |r| r.name),
            action,
        };
        self.history.insert(0, entry.clone());
        if self.history.row_count() > HISTORY_LEN {
            self.history.remove(HISTORY_LEN);
        }
        app.set_last_event(entry);
        app.set_active_control(event.trigger_id.into());
        let window = self.window.as_weak();
        self.highlight.start(slint::TimerMode::SingleShot, HIGHLIGHT_TIME, move || {
            if let Some(window) = window.upgrade() {
                window.global::<App>().set_active_control("".into());
            }
        });
    }

    fn save_action(&self, id: &str, kind: &str, value: &str, name: &str) -> Result<(), String> {
        let (value, name) = (value.trim(), name.trim());
        let action = ActionConfig {
            action_type: kind.to_string(),
            value: value.to_string(),
            // Un nome proposto dall'app non si salva, così segue la lingua
            name: LocalizedText::Plain(if is_known_label(kind, value, name) { String::new() } else { name.to_string() }),
        };
        if value.is_empty() && !matches!(kind, "passthrough" | "disabled") {
            return Err(tr(i18n::italian(), "Scegli o scrivi un'azione.", "Choose or type an action.").to_string());
        }
        validate_action(&action)?;
        self.change_config(|config| {
            let profile = config.active_profile.clone();
            config.profiles.entry(profile).or_default().insert(id.to_string(), action);
        })
    }

    fn select_definition(&self, index: i32) {
        let registry = registry::current();
        let Some(entry) = usize::try_from(index).ok().and_then(|i| registry.devices.get(i)) else { return };
        let id = entry.definition.id.clone();
        if id == self.config().active_driver {
            return;
        }
        self.window.global::<App>().set_preset_index(0);
        let result = self.change_config(|config| {
            config.active_driver = id;
            config.profiles.insert(config.active_profile.clone(), Default::default());
        });
        self.report_error(result);
        let _ = self.refresh.send(());
    }

    fn apply_preset(&self, index: i32) {
        let config = self.config();
        let registry = registry::current();
        let key = match index {
            0 => Some("default"),
            i => registry
                .get(&config.active_driver)
                .and_then(|d| d.presets.get(usize::try_from(i - 1).ok()?))
                .map(|p| p.id.as_str()),
        };
        if let Some(actions) = key.and_then(|k| get_preset_mappings(k, &config.active_driver)) {
            let result = self.change_config(|config| {
                config.profiles.insert(config.active_profile.clone(), actions);
            });
            self.report_error(result);
        }
    }

    fn show_window(&self) {
        if let Err(e) = self.window.show() {
            eprintln!("[Ui] Cannot show the window: {}", e);
        }
    }

    fn hide_window(&self) {
        let _ = self.window.hide();
    }
}

fn open_devices_folder() -> Result<(), String> {
    let dir = registry::devices_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut child = Command::new("xdg-open").arg(&dir).spawn().map_err(|e| format!("xdg-open: {}", e))?;
    // Attende la fine per non lasciare un processo zombie
    thread::spawn(move || child.wait());
    Ok(())
}

fn connect(ui: &Rc<Ui>) {
    // Chiusura che riceve `Rc<Ui>` senza tenerlo in vita.
    macro_rules! handler {
        ($ui:ident, || $body:expr) => { handler!($ui, | | $body) };
        ($ui:ident, |$($arg:ident),*| $body:expr) => {{
            let weak = Rc::downgrade(ui);
            move |$($arg),*| {
                if let Some($ui) = weak.upgrade() { $body }
            }
        }};
    }

    let app = ui.window.global::<App>();
    app.on_select_definition(handler!(ui, |index| ui.select_definition(index)));
    app.on_apply_preset(handler!(ui, |index| ui.apply_preset(index)));
    app.on_set_enabled(handler!(ui, |enabled| {
        let result = ui.change_config(|c| c.enabled = enabled);
        ui.report_error(result);
    }));
    app.on_set_autostart(handler!(ui, |enabled| {
        let result = set_autostart(enabled).and_then(|()| ui.change_config(|c| c.autostart = enabled));
        ui.window.global::<App>().set_autostart(is_autostart_enabled());
        ui.report_error(result);
    }));
    app.on_set_language(handler!(ui, |italian| {
        let result = ui.change_config(|c| c.language = Some(tr(italian, "it", "en").to_string()));
        ui.report_error(result);
    }));
    app.on_set_theme(handler!(ui, |index| {
        let theme = match index {
            1 => ThemeChoice::Light,
            2 => ThemeChoice::Dark,
            _ => ThemeChoice::System,
        };
        let result = ui.change_config(|c| c.theme = theme);
        ui.report_error(result);
    }));
    app.on_simulate(handler!(ui, |id| ui.service.simulate_trigger(&id)));
    app.on_clear_history(handler!(ui, || {
        ui.history.clear();
        ui.window.global::<App>().set_last_event(EventRow::default());
    }));
    app.on_reconnect(handler!(ui, || {
        let address = ui.device.borrow().as_ref().map(|d| d.address.clone());
        if let Some(address) = address {
            ui.run_busy(move || BluetoothManager::reconnect(&address).err().map(Err));
        }
    }));
    app.on_install_permissions(handler!(ui, || {
        ui.window.global::<App>().set_page(3);
        ui.run_busy(|| Some(run_setup_permissions()));
    }));
    app.on_restore_permissions(handler!(ui, || ui.run_busy(|| Some(run_restore_permissions()))));
    app.on_open_devices_folder(handler!(ui, || ui.report_error(open_devices_folder())));

    let editor = ui.window.global::<Editor>();
    editor.on_key_name(|text| key_name(&text).unwrap_or_default().into());
    let weak = Rc::downgrade(ui);
    editor.on_save(move |id, kind, value, name| {
        let result = weak.upgrade().map_or(Ok(()), |ui| ui.save_action(&id, &kind, &value, &name));
        result.err().unwrap_or_default().into()
    });

    if let Some(tray) = &ui.tray {
        tray.on_show_window(handler!(ui, || ui.show_window()));
        tray.on_hide_window(handler!(ui, || ui.hide_window()));
        tray.on_toggle_window(handler!(ui, || {
            if ui.window.window().is_visible() { ui.hide_window() } else { ui.show_window() }
        }));
        tray.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
    }
}

pub fn run() -> Result<(), slint::PlatformError> {
    if let Err(e) = registry::export_builtin(&registry::devices_dir()) {
        eprintln!("[Registry] Cannot export the examples: {}", e);
    }

    let window = MainWindow::new()?;
    // Associa la finestra a mousedeck.desktop (icona e nome su Wayland)
    slint::set_xdg_app_id("mousedeck")?;
    let tray = Tray::new().inspect_err(|e| eprintln!("[Ui] System tray not available: {}", e)).ok();
    let has_tray = tray.is_some();

    let config: SharedConfig = Arc::new(Mutex::new(ConfigManager::new()));
    let listener = Arc::new(|event: GestureEvent| on_ui(move |ui| ui.show_event(event)));
    let service = RemapperService::new(listener, config.clone());
    let (refresh, refresh_requests) = channel();
    let ui = Rc::new(Ui {
        window,
        tray,
        config: config.clone(),
        service,
        refresh,
        history: Rc::new(VecModel::default()),
        highlight: Timer::default(),
        device: RefCell::new(None),
        drawn: RefCell::new(String::new()),
    });
    let app = ui.window.global::<App>();
    app.set_version(env!("CARGO_PKG_VERSION").into());
    app.set_history(ui.history.clone().into());
    app.set_autostart(is_autostart_enabled());
    connect(&ui);
    ui.draw();
    UI.set(Some(ui.clone()));
    ui.service.start();

    thread::spawn(move || loop {
        let active_driver = config.lock().unwrap().load().active_driver;
        let snapshot = Snapshot {
            device: BluetoothManager::get_target_device(&active_driver),
            permissions: check_permissions(),
        };
        on_ui(move |ui| ui.apply_snapshot(snapshot));
        if let Err(RecvTimeoutError::Disconnected) = refresh_requests.recv_timeout(POLL_INTERVAL) {
            break;
        }
    });

    let minimized = std::env::args().any(|a| a == "--minimized" || a == "--hidden");
    if !(minimized && has_tray) {
        ui.window.show()?;
    }
    // Senza barra di sistema una finestra chiusa non sarebbe più recuperabile
    if has_tray {
        slint::run_event_loop_until_quit()?;
    } else {
        slint::run_event_loop()?;
    }
    UI.set(None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_keys_are_accepted_by_the_engine() {
        let specials = [Key::Backtab, Key::PageUp, Key::Return, Key::F12, Key::SysReq, Key::Delete];
        let texts = specials.into_iter().map(|k| String::from(char::from(k)));
        for text in texts.chain(["T", "7", "+", "-", "=", " "].map(String::from)) {
            let name = key_name(&text).unwrap_or_else(|| panic!("{text:?} non riconosciuto"));
            let action = ActionConfig {
                action_type: "key_combo".into(),
                value: format!("Ctrl+{name}"),
                name: Default::default(),
            };
            assert_eq!(validate_action(&action), Ok(()), "{name}");
        }
        assert_eq!(key_name("è"), None);
        assert_eq!(key_name(""), None);
    }

    #[test]
    fn suggested_actions_are_valid_and_follow_the_language() {
        for (kind, items) in [("key_combo", SHORTCUTS), ("media", MEDIA), ("mouse_button", BUTTONS)] {
            for (value, it, en) in items {
                let action = ActionConfig { action_type: kind.into(), value: value.to_string(), name: Default::default() };
                assert_eq!(validate_action(&action), Ok(()), "{value}");
                assert!(is_known_label(kind, value, it) && is_known_label(kind, value, en));
                assert_eq!(action_name(kind, value, "", true), *it);
                assert_eq!(action_name(kind, value, "", false), *en);
            }
        }
        assert_eq!(action_name("media", "Mute", "Mio nome", false), "Mio nome");
        assert_eq!(action_name("key_combo", "Ctrl+c", "Copia", false), "Copy");
    }
}

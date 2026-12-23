use std::fs;
use std::process::Command;
use std::path::Path;

use crate::bluetooth::info::BluetoothDeviceInfo;
use crate::drivers::definition::DeviceDefinition;
use crate::drivers::nodes;
use crate::drivers::registry::{self, Registry};

/// Indirizzo Bluetooth (`AA:BB:CC:DD:EE:FF`).
fn is_mac(s: &str) -> bool {
    s.split(':').count() == 6 && s.split(':').all(|p| p.len() == 2 && u8::from_str_radix(p, 16).is_ok())
}

pub struct BluetoothManager;

impl BluetoothManager {
    /// Mouse da mostrare: quello del driver attivo se collegato, altrimenti
    /// il primo riconosciuto.
    pub fn get_target_device(active_driver: &str) -> Option<BluetoothDeviceInfo> {
        let registry = registry::current();

        // 1. sysfs power_supply (direct hardware telemetry), then connected input nodes
        let mut found = Self::detect_from_sysfs(&registry);
        found.extend(Self::detect_from_input_nodes(&registry));
        if !found.is_empty() {
            let active = found.iter().position(|d| d.driver_id.as_deref() == Some(active_driver));
            let mut info = found.swap_remove(active.unwrap_or(0));
            if info.battery_percentage.is_none() {
                Self::fill_telemetry(&mut info);
            }
            return Some(info);
        }

        // 2. Paired Bluetooth mice, even if not connected
        let output = Command::new("bluetoothctl").arg("devices").output().ok()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let devices: Vec<(&str, &str)> = stdout
            .lines()
            .filter_map(|l| l.strip_prefix("Device ")?.split_once(' '))
            .collect();
        let build = |mac: &str, name: &str| {
            let definition = registry.find("", "", name);
            let mut info = BluetoothDeviceInfo::new(mac.to_string(), name.to_string(), definition.map(|d| d.as_ref()));
            Self::fill_device_details(&mut info, mac);
            info
        };

        // Prefer the active driver, then any supported mouse, then any mouse
        let is_active = |name: &str| registry.find("", "", name).is_some_and(|d| d.id == active_driver);
        let is_supported = |name: &str| registry.find("", "", name).is_some();
        let is_mouse = |name: &str| {
            let lower = name.to_lowercase();
            lower.contains("mouse") || lower.contains("touchpad")
        };
        devices
            .iter()
            .find(|(_, n)| is_active(n))
            .or_else(|| devices.iter().find(|(_, n)| is_supported(n)))
            .or_else(|| devices.iter().find(|(_, n)| is_mouse(n)))
            .map(|(mac, name)| build(mac, name))
            // If any device is connected, take the first one
            .or_else(|| devices.iter().map(|(mac, name)| build(mac, name)).find(|i| i.connected))
    }

    fn connected_device(address: String, name: String, definition: &DeviceDefinition) -> BluetoothDeviceInfo {
        let mut info = BluetoothDeviceInfo::new(address, name, Some(definition));
        info.connected = true;
        info.paired = true;
        info.trusted = true;
        info
    }

    fn detect_from_sysfs(registry: &Registry) -> Vec<BluetoothDeviceInfo> {
        let read = |p: &Path, file: &str| fs::read_to_string(p.join(file)).map(|s| s.trim().to_string()).ok();
        let mut found = Vec::new();
        for entry in fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten() {
            let p = entry.path();
            let Some(model) = read(&p, "model_name") else { continue };
            let Some(definition) = registry.find("", "", &model) else { continue };

            let serial = read(&p, "serial_number").unwrap_or_else(|| "WIRELESS-DONGLE".to_string());
            let mut info = Self::connected_device(serial, model, definition);
            if let Some(val) = read(&p, "capacity").and_then(|c| c.parse::<u8>().ok()) {
                info.battery_percentage = Some(val);
            }
            found.push(info);
        }
        found
    }

    fn detect_from_input_nodes(registry: &Registry) -> Vec<BluetoothDeviceInfo> {
        nodes::list_nodes()
            .into_iter()
            .filter(|n| n.is_pointer)
            .filter_map(|n| {
                let definition = registry.find(&n.vendor, &n.product, &n.name)?;
                // BlueZ appends the node kind to the device name
                let name = n.name.strip_suffix(" Mouse").filter(|_| is_mac(&n.uniq)).unwrap_or(&n.name);
                let address = if n.uniq.is_empty() { "WIRELESS".to_string() } else { n.uniq.to_uppercase() };
                let mut info = Self::connected_device(address, name.to_string(), definition);
                if definition.matching.products.contains(&n.product) {
                    info.product_id = Some(n.product);
                }
                Some(info)
            })
            .collect()
    }

    fn fill_telemetry(info: &mut BluetoothDeviceInfo) {
        if is_mac(&info.address) {
            let mac = info.address.clone();
            Self::fill_device_details(info, &mac);
        } else {
            Self::check_upower_for_mouse(info);
        }
    }

    fn check_upower_for_mouse(info: &mut BluetoothDeviceInfo) {
        if let Ok(output) = Command::new("upower").arg("-e").output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for dev_path in stdout.lines() {
                let dev_clean = dev_path.trim();
                if dev_clean.contains("mouse") || dev_clean.contains("hidpp") {
                    if let Ok(info_out) = Command::new("upower").args(["-i", dev_clean]).output() {
                        let info_str = String::from_utf8_lossy(&info_out.stdout);
                        let info_lower = info_str.to_lowercase();
                        if info_lower.contains(&info.name.to_lowercase())
                            || info_str.contains(&info.address)
                        {
                            for l in info_str.lines() {
                                if l.trim().starts_with("percentage:") {
                                    if let Some(pct_part) = l.split(':').nth(1) {
                                        let clean = pct_part.trim().trim_end_matches('%').trim();
                                        if let Ok(val) = clean.parse::<f32>() {
                                            let u_val = val.round() as u8;
                                            info.battery_percentage = Some(u_val);
                                            return;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn fill_device_details(info: &mut BluetoothDeviceInfo, mac: &str) {
        // 1. Check bluetoothctl info
        if let Ok(output) = Command::new("bluetoothctl").args(["info", mac]).output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("Connected:") {
                    info.connected = trimmed.contains("yes");
                } else if trimmed.starts_with("Paired:") {
                    info.paired = trimmed.contains("yes");
                } else if trimmed.starts_with("Trusted:") {
                    info.trusted = trimmed.contains("yes");
                } else if trimmed.starts_with("Blocked:") {
                    info.blocked = trimmed.contains("yes");
                } else if trimmed.starts_with("Alias:") {
                    info.alias = trimmed.replace("Alias:", "").trim().to_string();
                } else if trimmed.starts_with("Icon:") {
                    info.icon = trimmed.replace("Icon:", "").trim().to_string();
                } else if trimmed.starts_with("Modalias:") {
                    let modalias = trimmed.replace("Modalias:", "").trim().to_string();
                    info.modalias = modalias.clone();
                    if let Some(idx) = modalias.find("v") {
                        if modalias.len() >= idx + 10 {
                            let v = &modalias[idx + 1..idx + 5];
                            let p = &modalias[idx + 6..idx + 10];
                            info.vendor_id = Some(v.to_lowercase());
                            info.product_id = Some(p.to_lowercase());
                        }
                    }
                } else if trimmed.starts_with("Battery Percentage:") {
                    if let Some(pct_str) = trimmed.split_whitespace().last() {
                        let clean = pct_str.trim_matches(|c| c == '(' || c == ')' || c == '%');
                        if let Ok(val) = clean.parse::<u8>() {
                            info.battery_percentage = Some(val);
                        }
                    }
                }
            }
        }

        // 2. If battery not found, check UPower
        if info.battery_percentage.is_none() {
            if let Ok(output) = Command::new("upower").arg("-e").output() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let mac_clean = mac.replace(":", "_").to_lowercase();
                for dev_path in stdout.lines() {
                    if dev_path.to_lowercase().contains(&mac_clean) || dev_path.contains("mouse") {
                        if let Ok(info_out) = Command::new("upower").args(["-i", dev_path.trim()]).output() {
                            let info_str = String::from_utf8_lossy(&info_out.stdout);
                            for l in info_str.lines() {
                                if l.trim().starts_with("percentage:") {
                                    if let Some(pct_part) = l.split(':').nth(1) {
                                        let clean = pct_part.trim().trim_end_matches('%').trim();
                                        if let Ok(val) = clean.parse::<f32>() {
                                            let u_val = val.round() as u8;
                                            info.battery_percentage = Some(u_val);
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

    }

    pub fn reconnect(address: &str) -> Result<(), String> {
        // If it's a USB or non-Bluetooth address, trigger udev device rescan
        if !address.contains(':') || address.starts_with("LIGHTSPEED") {
            let _ = Command::new("udevadm").args(["trigger", "--subsystem-match=input"]).output();
            return Ok(());
        }

        let _ = Command::new("bluetoothctl").args(["disconnect", address]).output();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let res = Command::new("bluetoothctl").args(["connect", address]).output()
            .map_err(|e| e.to_string())?;
        if res.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&res.stderr).to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_mac;

    #[test]
    fn recognizes_bluetooth_addresses() {
        assert!(is_mac("cc:dd:2b:00:00:01"));
        assert!(!is_mac("WIRELESS"));
        assert!(!is_mac("fc-5d-c3-1a"));
    }
}

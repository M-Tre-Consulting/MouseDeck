use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::drivers::definition::LocalizedText;
use crate::drivers::{nodes, registry};
use crate::i18n;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ActionConfig {
    #[serde(rename = "type")]
    pub action_type: String, // "key_combo", "mouse_button", "media", "command", "disabled", "passthrough"
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub name: LocalizedText,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub enabled: bool,
    pub autostart: bool,
    pub active_profile: String,
    pub active_driver: String,
    /// Lingua dell'interfaccia (`it` o `en`); assente = quella del sistema.
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub theme: Theme,
    pub profiles: HashMap<String, HashMap<String, ActionConfig>>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let registry = registry::current();
        let active_driver = nodes::list_nodes()
            .iter()
            .filter(|n| n.is_pointer)
            .find_map(|n| registry.find(&n.vendor, &n.product, &n.name))
            .map_or_else(|| "microsoft_sculpt_comfort".to_string(), |d| d.id.clone());

        Self {
            enabled: true,
            autostart: false,
            active_profile: "Predefinito".to_string(),
            active_driver,
            language: None,
            theme: Theme::System,
            profiles: HashMap::from([("Predefinito".to_string(), HashMap::new())]),
        }
    }
}

impl AppConfig {
    pub fn italian(&self) -> bool {
        match &self.language {
            Some(language) => language == "it",
            None => i18n::system_is_italian(),
        }
    }

    /// Azione di un controllo: quella scelta dall'utente nel profilo attivo,
    /// altrimenti quella indicata nel file del dispositivo.
    pub fn action_for(&self, trigger_id: &str) -> Option<ActionConfig> {
        self.profiles
            .get(&self.active_profile)
            .and_then(|p| p.get(trigger_id))
            .cloned()
            .or_else(|| {
                let registry = registry::current();
                registry.get(&self.active_driver)?.control(trigger_id)?.action.clone()
            })
    }
}

/// Azioni di un preset. `default` svuota le personalizzazioni, tornando a
/// quanto scritto nel file del dispositivo.
pub fn get_preset_mappings(preset_key: &str, driver_id: &str) -> Option<HashMap<String, ActionConfig>> {
    if preset_key == "default" {
        return Some(HashMap::new());
    }
    let registry = registry::current();
    let preset = registry.get(driver_id)?.presets.iter().find(|p| p.id == preset_key)?;
    Some(preset.actions.clone().into_iter().collect())
}

pub struct ConfigManager {
    config_path: PathBuf,
}

impl ConfigManager {
    pub fn new() -> Self {
        let base_dir = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        let new_dir = base_dir.join("mousedeck");
        let new_file = new_dir.join("config.json");
        
        let old_file = base_dir.join("sculptflow").join("config.json");
        if old_file.exists() && !new_file.exists() {
            fs::create_dir_all(&new_dir).ok();
            fs::copy(&old_file, &new_file).ok();
        } else {
            fs::create_dir_all(&new_dir).ok();
        }

        Self { config_path: new_file }
    }

    pub fn load(&self) -> AppConfig {
        if self.config_path.exists() {
            if let Ok(content) = fs::read_to_string(&self.config_path) {
                if let Ok(mut config) = serde_json::from_str::<AppConfig>(&content) {
                    // Check if profiles are empty or need default
                    if config.profiles.is_empty() {
                        config.profiles.insert("Predefinito".to_string(), HashMap::new());
                        self.save(&config).ok();
                    }
                    return config;
                }
            }
        }
        let default_config = AppConfig::default();
        self.save(&default_config).ok();
        default_config
    }

    pub fn save(&self, config: &AppConfig) -> Result<(), String> {
        let data = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
        fs::write(&self.config_path, data).map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_choice_wins_over_device_file() {
        let mut cfg = AppConfig {
            enabled: true,
            autostart: false,
            active_profile: "P".into(),
            active_driver: "logitech_mx_master_3".into(),
            language: None,
            theme: Theme::System,
            profiles: HashMap::new(),
        };
        assert_eq!(cfg.action_for("back").unwrap().value, "Alt+Left");
        assert_eq!(cfg.action_for("thumb_wheel_left").unwrap().action_type, "passthrough");
        assert!(cfg.action_for("missing").is_none());

        let preset = get_preset_mappings("productivity", &cfg.active_driver).unwrap();
        cfg.profiles.insert("P".into(), preset);
        assert_eq!(cfg.action_for("back").unwrap().value, "Ctrl+c");

        assert!(get_preset_mappings("default", &cfg.active_driver).unwrap().is_empty());
        assert!(get_preset_mappings("missing", &cfg.active_driver).is_none());
    }
}

//! Registro dei mouse supportati, ricaricato quando i file cambiano.
//!
//! Le definizioni in `devices/` sono incluse nel binario; quelle in
//! `~/.config/mousedeck/devices/*.toml` si aggiungono, o le sostituiscono se
//! hanno lo stesso `id`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};


use crate::i18n;
use crate::drivers::definition::DeviceDefinition;

const BUILTIN: &[(&str, &str)] = &[
    ("logitech_g502_x.toml", include_str!("../../devices/logitech_g502_x.toml")),
    ("logitech_mx_anywhere_2s.toml", include_str!("../../devices/logitech_mx_anywhere_2s.toml")),
    ("logitech_mx_anywhere_3.toml", include_str!("../../devices/logitech_mx_anywhere_3.toml")),
    ("logitech_mx_master_3.toml", include_str!("../../devices/logitech_mx_master_3.toml")),
    ("microsoft_sculpt_comfort.toml", include_str!("../../devices/microsoft_sculpt_comfort.toml")),
];

const RELOAD_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceEntry {
    pub definition: Arc<DeviceDefinition>,
    /// File utente di provenienza, assente per le definizioni incluse.
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceFileError {
    pub file: String,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct Registry {
    pub devices: Vec<DeviceEntry>,
    pub errors: Vec<DeviceFileError>,
}

impl Registry {
    pub fn builtin() -> Self {
        let devices = BUILTIN
            .iter()
            .map(|(file, text)| DeviceEntry {
                definition: Arc::new(
                    DeviceDefinition::parse(text)
                        .unwrap_or_else(|e| panic!("invalid bundled definition {file}: {e}")),
                ),
                file: None,
            })
            .collect();
        Self { devices, errors: Vec::new() }
    }

    /// Definizioni incluse più quelle dell'utente. Un file errato viene
    /// segnalato in `errors` e ignorato, senza toccare gli altri.
    pub fn load(dir: &Path) -> Self {
        let mut reg = Self::builtin();
        for path in user_files(dir) {
            let file = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            let parsed = fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|text| DeviceDefinition::parse(&text))
                .and_then(|def| match &def.image {
                    Some(image) if !dir.join(image).is_file() => Err(crate::tr!("immagine \"{}\" non trovata", "image \"{}\" not found", image)),
                    _ => Ok(def),
                });
            let def = match parsed {
                Ok(def) => def,
                Err(message) => {
                    reg.errors.push(DeviceFileError { file, message });
                    continue;
                }
            };
            let existing = reg.devices.iter().position(|d| d.definition.id == def.id);
            let duplicate_of = existing.and_then(|i| reg.devices[i].file.clone());
            if let Some(other) = duplicate_of {
                let message = crate::tr!("id \"{}\" già definito in {}", "id \"{}\" already defined in {}", def.id, other);
                reg.errors.push(DeviceFileError { file, message });
                continue;
            }
            let entry = DeviceEntry { definition: Arc::new(def), file: Some(file) };
            match existing {
                Some(i) => reg.devices[i] = entry,
                None => reg.devices.push(entry),
            }
        }
        reg.devices.sort_by(|a, b| a.definition.name.cmp(&b.definition.name));
        reg
    }

    pub fn get(&self, id: &str) -> Option<&Arc<DeviceDefinition>> {
        self.devices.iter().map(|d| &d.definition).find(|d| d.id == id)
    }

    /// Definizione più adatta a un dispositivo; a parità, quella dell'utente.
    pub fn find(&self, vendor: &str, product: &str, name: &str) -> Option<&Arc<DeviceDefinition>> {
        self.devices
            .iter()
            .filter_map(|d| {
                let score = d.definition.match_score(vendor, product, name)?;
                Some(((score, d.file.is_some()), &d.definition))
            })
            .max_by_key(|(rank, _)| *rank)
            .map(|(_, def)| def)
    }
}

fn user_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml") && p.is_file())
        .collect();
    files.sort();
    files
}

type Fingerprint = Vec<(PathBuf, Option<SystemTime>, u64)>;

fn fingerprint(dir: &Path) -> Fingerprint {
    user_files(dir)
        .into_iter()
        .map(|p| {
            let meta = fs::metadata(&p).ok();
            let modified = meta.as_ref().and_then(|m| m.modified().ok());
            let len = meta.map_or(0, |m| m.len());
            (p, modified, len)
        })
        .collect()
}

struct Store {
    dir: PathBuf,
    fingerprint: Fingerprint,
    checked_at: Instant,
    current: Arc<Registry>,
}

impl Store {
    fn new(dir: PathBuf) -> Self {
        // L'impronta va presa prima della lettura: una modifica concorrente
        // causa al più una ricarica superflua, mai una persa.
        let fingerprint = fingerprint(&dir);
        let current = Arc::new(Registry::load(&dir));
        report_errors(&current, &dir);
        Self { dir, fingerprint, checked_at: Instant::now(), current }
    }

    fn refresh(&mut self) {
        self.checked_at = Instant::now();
        let fingerprint = fingerprint(&self.dir);
        if fingerprint != self.fingerprint {
            self.fingerprint = fingerprint;
            self.current = Arc::new(Registry::load(&self.dir));
            println!("[Registry] Device files reloaded from {}", self.dir.display());
            report_errors(&self.current, &self.dir);
        }
    }
}

/// Il log è in inglese: se serve, rilegge i file per avere gli errori tradotti.
fn report_errors(reg: &Registry, dir: &Path) {
    if reg.errors.is_empty() {
        return;
    }
    for e in &i18n::in_english(|| Registry::load(dir)).errors {
        eprintln!("[Registry] {} ignored: {}", e.file, e.message);
    }
}

pub fn devices_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("mousedeck")
        .join("devices")
}

fn store() -> MutexGuard<'static, Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    let store = STORE.get_or_init(|| Mutex::new(Store::new(devices_dir())));
    store.lock().unwrap_or_else(|e| e.into_inner())
}

/// Registro aggiornato: rilegge i file se sono cambiati (al più una volta al secondo).
pub fn current() -> Arc<Registry> {
    let mut store = store();
    if store.checked_at.elapsed() >= RELOAD_INTERVAL {
        store.refresh();
    }
    store.current.clone()
}

/// Rilegge i file per avere gli errori nella lingua corrente.
pub fn reload() {
    let mut store = store();
    store.current = Arc::new(Registry::load(&store.dir));
}

/// Copia in `devices/builtin/` le definizioni incluse, come esempi da cui
/// partire. Quella cartella non viene letta e viene riallineata a ogni avvio.
pub fn export_builtin(dir: &Path) -> std::io::Result<()> {
    let target = dir.join("builtin");
    fs::create_dir_all(&target)?;
    let write = |name: &str, text: &str| -> std::io::Result<()> {
        let path = target.join(name);
        if fs::read_to_string(&path).ok().as_deref() != Some(text) {
            fs::write(path, text)?;
        }
        Ok(())
    };
    write("DEVICES.md", include_str!("../../docs/DEVICES.md"))?;
    write("DEVICES.it.md", include_str!("../../docs/DEVICES.it.md"))?;
    BUILTIN.iter().try_for_each(|(name, text)| write(name, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mousedeck-test-{}-{}", std::process::id(), name));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn definition(id: &str, name: &str) -> String {
        format!(
            "id = \"{id}\"\nname = \"{name}\"\n[match]\nvendor = \"1234\"\nnames = [\"{name}\"]\n\
             [[controls]]\nid = \"back\"\nname = \"Back\"\nbuttons = [\"BTN_SIDE\"]\n"
        )
    }

    #[test]
    fn every_bundled_file_is_registered() {
        let mut on_disk: Vec<String> = fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/devices"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        on_disk.sort();
        let registered: Vec<&str> = BUILTIN.iter().map(|(f, _)| *f).collect();
        assert_eq!(on_disk, registered);
        for (file, text) in BUILTIN {
            let def = DeviceDefinition::parse(text).unwrap();
            assert_eq!(*file, format!("{}.toml", def.id));
            assert!(def.controls.iter().all(|c| c.action.is_some() && c.group.is_some()));
            assert_eq!(def.presets.len(), 4, "{file}");
        }
    }

    #[test]
    fn identifies_supported_mice() {
        let reg = Registry::builtin();
        let id = |v, p, n| reg.find(v, p, n).map(|d| d.id.as_str());
        assert_eq!(id("046d", "406a", "x"), Some("logitech_mx_anywhere_2s"));
        assert_eq!(id("046D", "B01A", "x"), Some("logitech_mx_anywhere_2s"));
        assert_eq!(id("0000", "0000", "MX Anywhere 2S Mouse"), Some("logitech_mx_anywhere_2s"));
        assert_eq!(id("046d", "b025", "x"), Some("logitech_mx_anywhere_3"));
        assert_eq!(id("0000", "0000", "MX Anywhere 3S"), Some("logitech_mx_anywhere_3"));
        assert_eq!(id("046d", "4082", "x"), Some("logitech_mx_master_3"));
        assert_eq!(id("0000", "0000", "Logitech MX Master 3"), Some("logitech_mx_master_3"));
        assert_eq!(id("046d", "4099", "x"), Some("logitech_g502_x"));
        assert_eq!(id("045e", "07a2", "x"), Some("microsoft_sculpt_comfort"));
        // 4069 è il MX Master 2S, non un MX Anywhere.
        assert_eq!(id("046d", "4069", "Logitech MX Master 2S"), None);
        assert_eq!(id("0000", "0000", "AT Keyboard"), None);
    }

    #[test]
    fn user_files_are_added_overridden_and_reloaded() {
        let dir = temp_dir("reload");
        let mut store = Store::new(dir.clone());
        assert_eq!(store.current.devices.len(), BUILTIN.len());

        fs::write(dir.join("new.toml"), definition("new_mouse", "New Mouse")).unwrap();
        fs::write(dir.join("a.toml"), definition("logitech_mx_master_3", "Custom Master")).unwrap();
        fs::write(dir.join("bad.toml"), "id = ").unwrap();
        fs::write(dir.join("dup.toml"), definition("logitech_mx_master_3", "Again")).unwrap();
        store.refresh();
        assert_eq!(store.current.devices.len(), BUILTIN.len() + 1);
        assert_eq!(store.current.get("logitech_mx_master_3").unwrap().name, "Custom Master");
        let failed: Vec<&str> = store.current.errors.iter().map(|e| e.file.as_str()).collect();
        assert_eq!(failed, ["bad.toml", "dup.toml"]);

        // Senza il file utente torna la definizione inclusa.
        fs::remove_file(dir.join("a.toml")).unwrap();
        fs::remove_file(dir.join("dup.toml")).unwrap();
        store.refresh();
        assert_eq!(store.current.get("logitech_mx_master_3").unwrap().name, "Logitech MX Master 3");
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn exported_examples_are_not_loaded() {
        let dir = temp_dir("export");
        export_builtin(&dir).unwrap();
        assert!(dir.join("builtin/logitech_mx_master_3.toml").exists());
        let reg = Registry::load(&dir);
        assert!(reg.errors.is_empty() && reg.devices.iter().all(|d| d.file.is_none()));
        fs::remove_dir_all(dir).ok();
    }
}

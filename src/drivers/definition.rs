//! Formato dei file `devices/*.toml` e loro validazione.

use std::collections::{BTreeMap, HashSet};
use std::str::FromStr;

use evdev::KeyCode;
use serde::Deserialize;

use crate::config::ActionConfig;
use crate::engine::emitter::validate_action;
use crate::tr;

/// Testo unico (`"Avanti"`) oppure tradotto (`{ it = "Avanti", en = "Forward" }`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, Deserialize)]
#[serde(untagged)]
pub enum LocalizedText {
    Plain(String),
    Translated(BTreeMap<String, String>),
}

impl Default for LocalizedText {
    fn default() -> Self {
        Self::Plain(String::new())
    }
}

impl LocalizedText {
    /// Testo nella lingua chiesta, altrimenti in una qualsiasi disponibile.
    pub fn get(&self, language: &str) -> &str {
        match self {
            Self::Plain(text) => text,
            Self::Translated(texts) => texts
                .get(language)
                .or_else(|| texts.get("en"))
                .or_else(|| texts.values().next())
                .map_or("", String::as_str),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Diagram {
    #[default]
    Generic,
    G502,
    #[serde(rename = "mx_anywhere_2s")]
    MxAnywhere2s,
    #[serde(rename = "mx_anywhere_3")]
    MxAnywhere3,
    MxMaster,
    Sculpt,
}

impl Diagram {
    /// Nome usato in `ui/diagram.slint`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Generic => "generic",
            Self::G502 => "g502",
            Self::MxAnywhere2s => "mx_anywhere_2s",
            Self::MxAnywhere3 => "mx_anywhere_3",
            Self::MxMaster => "mx_master",
            Self::Sculpt => "sculpt",
        }
    }
}

/// Quale nodo di input del mouse va intercettato.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    #[default]
    Mouse,
    Keyboard,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelDirection {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchRules {
    pub vendor: String,
    #[serde(default)]
    pub products: Vec<String>,
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub node: NodeKind,
    /// Scarta i tasti del nodo che non appartengono a nessun controllo.
    #[serde(default)]
    pub swallow_other_keys: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceInfo {
    pub sensor: Option<LocalizedText>,
    pub switches: Option<LocalizedText>,
    pub connection: Option<String>,
    pub battery: Option<LocalizedText>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub id: String,
    pub name: LocalizedText,
    pub description: Option<LocalizedText>,
    pub group: Option<String>,
    pub icon: Option<String>,
    pub position: Option<Position>,

    // Esattamente uno dei quattro campi seguenti descrive l'evento hardware.
    #[serde(default)]
    pub buttons: Vec<String>,
    pub horizontal_wheel: Option<WheelDirection>,
    #[serde(default)]
    pub chord: Vec<String>,
    pub tap: Option<String>,

    /// Azione usata finché l'utente non ne sceglie un'altra dall'interfaccia.
    pub action: Option<ActionConfig>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    pub label: LocalizedText,
    pub actions: BTreeMap<String, ActionConfig>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceDefinition {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub diagram: Diagram,
    /// Immagine dell'utente, nella stessa cartella del file, al posto del disegno.
    pub image: Option<String>,
    #[serde(rename = "match")]
    pub matching: MatchRules,
    #[serde(default)]
    pub info: DeviceInfo,
    #[serde(default)]
    pub groups: BTreeMap<String, LocalizedText>,
    pub controls: Vec<Control>,
    #[serde(default)]
    pub presets: Vec<Preset>,
}

fn is_identifier(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn is_usb_id(s: &str) -> bool {
    s.len() == 4 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// I nomi finiscono nelle regole udev scritte come root: solo caratteri innocui.
fn is_safe_device_name(s: &str) -> bool {
    s.trim().len() >= 3
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
}

/// Converte un nome evdev (`"BTN_SIDE"`) o un codice numerico (`"275"`).
pub fn parse_code(name: &str) -> Result<u16, String> {
    if let Ok(code) = name.parse::<u16>() {
        return Ok(code);
    }
    KeyCode::from_str(name)
        .map(|k| k.code())
        .map_err(|_| tr!("tasto evdev sconosciuto: \"{}\"", "unknown evdev key: \"{}\"", name))
}

impl DeviceDefinition {
    pub fn parse(text: &str) -> Result<Self, String> {
        let def: Self = toml::from_str(text).map_err(|e| e.to_string().trim_end().to_string())?;
        def.validate()?;
        Ok(def)
    }

    pub fn control(&self, id: &str) -> Option<&Control> {
        self.controls.iter().find(|c| c.id == id)
    }

    /// Punteggio di corrispondenza: gli ID esatti battono i nomi e un nome più
    /// lungo (più specifico) batte uno più corto. `None` se non corrisponde.
    pub fn match_score(&self, vendor: &str, product: &str, name: &str) -> Option<usize> {
        let m = &self.matching;
        if vendor.eq_ignore_ascii_case(&m.vendor)
            && m.products.iter().any(|p| p.eq_ignore_ascii_case(product))
        {
            return Some(1000);
        }
        let name = name.to_lowercase();
        m.names
            .iter()
            .filter(|n| name.contains(&n.to_lowercase()))
            .map(|n| n.len())
            .max()
    }

    fn validate(&self) -> Result<(), String> {
        if !is_identifier(&self.id) {
            return Err(tr!("id \"{}\" non valido: usa solo a-z, 0-9 e _", "invalid id \"{}\": use only a-z, 0-9 and _", self.id));
        }
        let m = &self.matching;
        for id in std::iter::once(&m.vendor).chain(&m.products) {
            if !is_usb_id(id) {
                return Err(tr!("[match] \"{}\" non è un ID di 4 cifre esadecimali", "[match] \"{}\" is not a 4-digit hexadecimal ID", id));
            }
        }
        for name in &m.names {
            if !is_safe_device_name(name) {
                return Err(tr!(
                    "[match] nome \"{}\" non valido: almeno 3 caratteri tra lettere, cifre, spazio e - _ .", "[match] invalid name \"{}\": at least 3 characters among letters, digits, space and - _ .",
                    name
                ));
            }
        }
        if m.products.is_empty() && m.names.is_empty() {
            return Err(tr!("[match] serve almeno un elemento in `products` o in `names`", "[match] needs at least one item in `products` or `names`"));
        }
        if let Some(image) = self.image.as_ref().filter(|i| i.contains('/') || i.starts_with('.')) {
            return Err(tr!("image \"{}\": indica solo il nome di un file nella stessa cartella", "image \"{}\": give only the name of a file in the same folder", image));
        }
        if self.controls.is_empty() {
            return Err(tr!("serve almeno un blocco [[controls]]", "at least one [[controls]] block is required"));
        }

        let mut ids = HashSet::new();
        // Ogni evento hardware può appartenere a un solo controllo.
        let mut events = HashSet::new();
        for c in &self.controls {
            let fail = |msg: String| Err(tr!("controllo \"{}\": {}", "control \"{}\": {}", c.id, msg));
            if !is_identifier(&c.id) {
                return fail(tr!("id non valido: usa solo a-z, 0-9 e _", "invalid id: use only a-z, 0-9 and _"));
            }
            if !ids.insert(&c.id) {
                return fail(tr!("id duplicato", "duplicate id"));
            }
            if let Some(g) = c.group.as_ref().filter(|g| !self.groups.contains_key(*g)) {
                return fail(tr!("il gruppo \"{}\" non è definito in [groups]", "group \"{}\" is not defined in [groups]", g));
            }
            let sources = [
                !c.buttons.is_empty(),
                c.horizontal_wheel.is_some(),
                !c.chord.is_empty(),
                c.tap.is_some(),
            ];
            if sources.iter().filter(|s| **s).count() != 1 {
                return fail(tr!("indica uno solo tra `buttons`, `horizontal_wheel`, `chord` e `tap`", "give exactly one of `buttons`, `horizontal_wheel`, `chord` and `tap`"));
            }
            if c.chord.len() == 1 {
                return fail(tr!("`chord` richiede almeno due tasti; per uno solo usa `buttons`", "`chord` needs at least two keys; for a single one use `buttons`"));
            }

            let mut own_events = Vec::new();
            for b in &c.buttons {
                match parse_code(b) {
                    // Senza click sinistro/destro il mouse sarebbe inutilizzabile.
                    Ok(code) if code == KeyCode::BTN_LEFT.code() || code == KeyCode::BTN_RIGHT.code() => {
                        return fail(tr!("{} non è rimappabile", "{} cannot be remapped", b));
                    }
                    Ok(code) => own_events.push(tr!("tasto {}", "key {}", code)),
                    Err(e) => return fail(e),
                }
            }
            if !c.chord.is_empty() {
                let mut codes = Vec::new();
                for k in &c.chord {
                    match parse_code(k) {
                        Ok(code) => codes.push(code.to_string()),
                        Err(e) => return fail(e),
                    }
                }
                own_events.push(tr!("combinazione {}", "chord {}", codes.join("+")));
            }
            if let Some(k) = &c.tap {
                match parse_code(k) {
                    Ok(code) => own_events.push(tr!("tocco {}", "tap {}", code)),
                    Err(e) => return fail(e),
                }
            }
            if let Some(dir) = c.horizontal_wheel {
                own_events.push(tr!("rotella orizzontale {:?}", "horizontal wheel {:?}", dir));
            }
            for ev in own_events {
                if !events.insert(ev.clone()) {
                    return fail(tr!("evento già assegnato ({})", "event already assigned ({})", ev));
                }
            }
            if let Some(action) = &c.action {
                if let Err(e) = validate_action(action) {
                    return fail(e);
                }
            }
        }

        let mut preset_ids = HashSet::new();
        for p in &self.presets {
            if !is_identifier(&p.id) || p.id == "default" || !preset_ids.insert(&p.id) {
                return Err(tr!("preset \"{}\": id non valido, riservato o duplicato", "preset \"{}\": invalid, reserved or duplicate id", p.id));
            }
            for (control, action) in &p.actions {
                if !ids.contains(control) {
                    return Err(tr!("preset \"{}\": il controllo \"{}\" non esiste", "preset \"{}\": control \"{}\" does not exist", p.id, control));
                }
                validate_action(action)
                    .map_err(|e| tr!("preset \"{}\", controllo \"{}\": {}", "preset \"{}\", control \"{}\": {}", p.id, control, e))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"
id = "my_mouse"
name = "My Mouse"
[match]
vendor = "1234"
names = ["My Mouse"]
[[controls]]
id = "back"
name = "Back"
buttons = ["BTN_SIDE"]
"#;

    fn error_for(from: &str, to: &str) -> String {
        let text = MINIMAL.replace(from, to);
        assert_ne!(text, MINIMAL, "sostituzione senza effetto");
        DeviceDefinition::parse(&text).unwrap_err()
    }

    #[test]
    fn minimal_file_is_enough() {
        let def = DeviceDefinition::parse(MINIMAL).unwrap();
        assert_eq!(def.diagram, Diagram::Generic);
        assert_eq!(def.matching.node, NodeKind::Mouse);
        assert!(def.controls[0].action.is_none());
    }

    #[test]
    fn mistakes_are_reported() {
        assert!(error_for("BTN_SIDE", "BTN_SIDEE").contains("BTN_SIDEE"));
        assert!(error_for("BTN_SIDE", "BTN_LEFT").contains("cannot be remapped"));
        assert!(error_for("1234", "xyz").contains("hexadecimal"));
        assert!(error_for("buttons =", "butons =").contains("butons"));
        assert!(error_for("buttons = [\"BTN_SIDE\"]", "").contains("exactly one"));
        assert!(error_for("name = \"Back\"", "name = \"Back\"\ngroup = \"x\"").contains("[groups]"));
        let dup = format!("{MINIMAL}\n[[controls]]\nid = \"b2\"\nname = \"B\"\nbuttons = [\"275\"]\n");
        assert!(DeviceDefinition::parse(&dup).unwrap_err().contains("already assigned"));
        let bad_action = format!("{MINIMAL}action = {{ type = \"key_combo\", value = \"Ctrl+Foo\" }}\n");
        assert!(DeviceDefinition::parse(&bad_action).unwrap_err().contains("Foo"));
    }

    #[test]
    fn names_cannot_inject_udev_rules() {
        for bad in ["a\\\", RUN+=\\\"/bin/sh", "abc\\nKERNEL", "***", "ab"] {
            assert!(error_for("names = [\"My Mouse\"]", &format!("names = [\"{bad}\"]")).contains("invalid"));
        }
    }
}

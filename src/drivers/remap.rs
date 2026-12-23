//! Traduce gli eventi evdev nei controlli descritti da una `DeviceDefinition`.

use std::collections::{HashMap, HashSet};

use evdev::RelativeAxisCode;

use crate::drivers::definition::{parse_code, DeviceDefinition, WheelDirection};

#[derive(Debug, Clone, PartialEq)]
pub enum GestureResult {
    PassThrough,
    Consume,
    /// Il controllo è stato attivato: va eseguita la sua azione.
    Trigger(String),
    /// Evento collegato a un controllo già attivato (es. il rilascio): va
    /// inoltrato solo se il controllo mantiene il comportamento originale.
    TriggerRelease(String),
}

struct Chord {
    modifiers: Vec<u16>,
    key: u16,
    id: String,
}

pub struct RemapDriver {
    buttons: HashMap<u16, String>,
    wheel_left: Option<String>,
    wheel_right: Option<String>,
    chords: Vec<Chord>,
    taps: HashMap<u16, String>,
    /// Tasti che fanno da modificatore in `chord`, o usati da `tap`.
    modifiers: HashSet<u16>,
    swallow_other_keys: bool,

    held: HashSet<u16>,
    active_chord_keys: HashSet<u16>,
    chord_fired: bool,
}

impl RemapDriver {
    pub fn new(def: &DeviceDefinition) -> Self {
        let mut d = Self {
            buttons: HashMap::new(),
            wheel_left: None,
            wheel_right: None,
            chords: Vec::new(),
            taps: HashMap::new(),
            modifiers: HashSet::new(),
            swallow_other_keys: def.matching.swallow_other_keys,
            held: HashSet::new(),
            active_chord_keys: HashSet::new(),
            chord_fired: false,
        };
        // I codici sono già stati convalidati al caricamento del file.
        for c in &def.controls {
            for code in c.buttons.iter().filter_map(|b| parse_code(b).ok()) {
                d.buttons.insert(code, c.id.clone());
            }
            match c.horizontal_wheel {
                Some(WheelDirection::Left) => d.wheel_left = Some(c.id.clone()),
                Some(WheelDirection::Right) => d.wheel_right = Some(c.id.clone()),
                None => {}
            }
            let mut codes: Vec<u16> = c.chord.iter().filter_map(|k| parse_code(k).ok()).collect();
            if let Some(key) = codes.pop() {
                d.modifiers.extend(&codes);
                d.chords.push(Chord { modifiers: codes, key, id: c.id.clone() });
            }
            if let Some(code) = c.tap.as_ref().and_then(|k| parse_code(k).ok()) {
                d.modifiers.insert(code);
                d.taps.insert(code, c.id.clone());
            }
        }
        // Le combinazioni più lunghe hanno la precedenza.
        d.chords.sort_by_key(|c| std::cmp::Reverse(c.modifiers.len()));
        d
    }

    /// `value`: 1 = pressione, 0 = rilascio, 2 = ripetizione.
    pub fn process_key(&mut self, code: u16, value: i32) -> GestureResult {
        if self.modifiers.contains(&code) {
            return self.process_modifier(code, value);
        }

        if value == 1 {
            let chord = self
                .chords
                .iter()
                .find(|c| c.key == code && c.modifiers.iter().all(|m| self.held.contains(m)));
            if let Some(chord) = chord {
                self.chord_fired = true;
                self.active_chord_keys.insert(code);
                return GestureResult::Trigger(chord.id.clone());
            }
        } else if self.active_chord_keys.contains(&code) {
            if value == 0 {
                self.active_chord_keys.remove(&code);
            }
            return GestureResult::Consume;
        }

        match (self.buttons.get(&code), value) {
            (Some(id), 1) => GestureResult::Trigger(id.clone()),
            (Some(id), 0) => GestureResult::TriggerRelease(id.clone()),
            (Some(_), _) => GestureResult::Consume,
            (None, _) if self.swallow_other_keys => GestureResult::Consume,
            (None, _) => GestureResult::PassThrough,
        }
    }

    fn process_modifier(&mut self, code: u16, value: i32) -> GestureResult {
        match value {
            1 => {
                if self.held.is_empty() || self.taps.contains_key(&code) {
                    self.chord_fired = false;
                }
                self.held.insert(code);
            }
            0 => {
                self.held.remove(&code);
                if let Some(id) = self.taps.get(&code) {
                    if !std::mem::take(&mut self.chord_fired) {
                        return GestureResult::Trigger(id.clone());
                    }
                }
            }
            _ => {}
        }
        GestureResult::Consume
    }

    pub fn process_axis(&mut self, code: u16, value: i32) -> GestureResult {
        let hi_res = code == RelativeAxisCode::REL_HWHEEL_HI_RES.0;
        if !hi_res && code != RelativeAxisCode::REL_HWHEEL.0 {
            return GestureResult::PassThrough;
        }
        let id = match value {
            v if v < 0 => &self.wheel_left,
            v if v > 0 => &self.wheel_right,
            _ => return GestureResult::Consume,
        };
        match id {
            None => GestureResult::PassThrough,
            // A ogni scatto il kernel invia sia REL_HWHEEL sia uno o più
            // REL_HWHEEL_HI_RES: solo il primo attiva l'azione.
            Some(id) if hi_res => GestureResult::TriggerRelease(id.clone()),
            Some(id) => GestureResult::Trigger(id.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::registry::Registry;
    use evdev::KeyCode;
    use GestureResult::*;

    fn driver(id: &str) -> RemapDriver {
        RemapDriver::new(Registry::builtin().get(id).unwrap())
    }

    const HWHEEL: u16 = 0x06;
    const HWHEEL_HI_RES: u16 = 0x0c;

    #[test]
    fn mx_mice_buttons() {
        for id in ["logitech_mx_anywhere_2s", "logitech_mx_anywhere_3", "logitech_mx_master_3"] {
            let mut d = driver(id);
            for (key, name) in [
                (KeyCode::BTN_SIDE, "back"),
                (KeyCode::BTN_EXTRA, "forward"),
                (KeyCode::BTN_MIDDLE, "middle_click"),
            ] {
                assert_eq!(d.process_key(key.code(), 1), Trigger(name.into()));
                assert_eq!(d.process_key(key.code(), 2), Consume);
                assert_eq!(d.process_key(key.code(), 0), TriggerRelease(name.into()));
            }
            for key in [KeyCode::BTN_LEFT, KeyCode::BTN_RIGHT] {
                assert_eq!(d.process_key(key.code(), 1), PassThrough);
                assert_eq!(d.process_key(key.code(), 0), PassThrough);
            }
        }
    }

    #[test]
    fn horizontal_wheel_fires_once_per_notch() {
        let mut d = driver("logitech_mx_master_3");
        assert_eq!(d.process_axis(HWHEEL, -1), Trigger("thumb_wheel_left".into()));
        assert_eq!(d.process_axis(HWHEEL_HI_RES, -120), TriggerRelease("thumb_wheel_left".into()));
        assert_eq!(d.process_axis(HWHEEL, 1), Trigger("thumb_wheel_right".into()));
        for axis in [0, 1, 8] {
            assert_eq!(d.process_axis(axis, 5), PassThrough);
        }
    }

    #[test]
    fn g502_alternative_codes() {
        let mut d = driver("logitech_g502_x");
        for (code, id) in [
            (275, "g4_back"), (276, "g5_forward"), (274, "middle_click"),
            (280, "g6_sniper"), (286, "g6_sniper"), (148, "g6_sniper"),
            (278, "g7_dpi_down"), (281, "g7_dpi_down"), (114, "g7_dpi_down"),
            (277, "g8_dpi_up"), (282, "g8_dpi_up"), (115, "g8_dpi_up"),
            (279, "g9_profile"), (283, "g9_profile"), (149, "g9_profile"),
        ] {
            assert_eq!(d.process_key(code, 1), Trigger(id.into()), "{code}");
        }
    }

    #[test]
    fn sculpt_chords_and_tap() {
        const CTRL: u16 = 29;
        const META: u16 = 125;
        let mut d = driver("microsoft_sculpt_comfort");
        for (key, id) in [(14, "swipe_up"), (15, "swipe_down")] {
            assert_eq!(d.process_key(CTRL, 1), Consume);
            assert_eq!(d.process_key(META, 1), Consume);
            assert_eq!(d.process_key(key, 1), Trigger(id.into()));
            assert_eq!(d.process_key(key, 0), Consume);
            assert_eq!(d.process_key(META, 0), Consume);
            assert_eq!(d.process_key(CTRL, 0), Consume);
        }
        assert_eq!(d.process_key(META, 1), Consume);
        assert_eq!(d.process_key(META, 0), Trigger("windows_click".into()));
        // Gli altri tasti di quel nodo non devono mai uscire.
        assert_eq!(d.process_key(30, 1), Consume);
        assert_eq!(d.process_key(14, 1), Consume);
    }
}

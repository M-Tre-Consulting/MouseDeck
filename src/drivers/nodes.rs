//! Lettura dei nodi di input da `/proc/bus/input/devices`.

use crate::drivers::definition::{DeviceDefinition, NodeKind};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct InputNode {
    pub name: String,
    pub vendor: String,
    pub product: String,
    pub uniq: String,
    /// Percorso `/dev/input/eventN`.
    pub path: String,
    pub is_pointer: bool,
    pub is_keyboard: bool,
}

/// Ultima parola (bit 0-31/63) di una riga come `B: KEY=ffff0000 0 0`.
fn low_bits(line: &str) -> u64 {
    line.split(['=', ' '])
        .filter(|s| !s.is_empty())
        .last()
        .and_then(|w| u64::from_str_radix(w, 16).ok())
        .unwrap_or(0)
}

pub fn parse_nodes(content: &str) -> Vec<InputNode> {
    content.split("\n\n").filter_map(parse_block).collect()
}

fn parse_block(block: &str) -> Option<InputNode> {
    const REL_X_AND_Y: u64 = 0b11;
    const KEY_A: u64 = 1 << 30;

    let mut node = InputNode::default();
    let mut has_letters = false;
    for line in block.lines() {
        if let Some(name) = line.strip_prefix("N: Name=") {
            node.name = name.trim_matches('"').to_string();
        } else if let Some(uniq) = line.strip_prefix("U: Uniq=") {
            node.uniq = uniq.trim().to_string();
        } else if let Some(ids) = line.strip_prefix("I: ") {
            for field in ids.split_whitespace() {
                if let Some(v) = field.strip_prefix("Vendor=") {
                    node.vendor = v.to_lowercase();
                } else if let Some(p) = field.strip_prefix("Product=") {
                    node.product = p.to_lowercase();
                }
            }
        } else if let Some(handlers) = line.strip_prefix("H: Handlers=") {
            if let Some(ev) = handlers.split_whitespace().find(|h| h.starts_with("event")) {
                node.path = format!("/dev/input/{}", ev);
            }
        } else if line.starts_with("B: REL=") {
            node.is_pointer = low_bits(line) & REL_X_AND_Y == REL_X_AND_Y;
        } else if line.starts_with("B: KEY=") {
            has_letters = low_bits(line) & KEY_A != 0;
        }
    }
    node.is_keyboard = has_letters && !node.is_pointer;
    (!node.path.is_empty()).then_some(node)
}

pub fn list_nodes() -> Vec<InputNode> {
    std::fs::read_to_string("/proc/bus/input/devices")
        .map(|c| parse_nodes(&c))
        .unwrap_or_default()
}

/// Nodo da intercettare per un dispositivo. Un mouse può esporne diversi
/// (puntatore, tastiera, consumer control): serve quello del tipo richiesto.
pub fn find_node<'a>(def: &DeviceDefinition, nodes: &'a [InputNode]) -> Option<&'a InputNode> {
    nodes
        .iter()
        .filter(|n| match def.matching.node {
            NodeKind::Mouse => n.is_pointer,
            NodeKind::Keyboard => n.is_keyboard,
        })
        .filter_map(|n| def.match_score(&n.vendor, &n.product, &n.name).map(|s| (s, n)))
        // A parità di punteggio vince il primo nodo elencato dal kernel.
        .fold(None, |best: Option<(usize, &InputNode)>, cur| match best {
            Some(b) if b.0 >= cur.0 => Some(b),
            _ => Some(cur),
        })
        .map(|(_, n)| n)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::drivers::registry::Registry;

    /// Rilevato da un MX Anywhere 2S reale collegato via Bluetooth
    /// (indirizzi sostituiti).
    pub const MX_ANYWHERE_2S_BT: &str = r#"I: Bus=0005 Vendor=0000 Product=0000 Version=0000
N: Name="MX Anywhere 2S Keyboard"
P: Phys=00:00:00:00:00:01
S: Sysfs=/devices/virtual/misc/uhid/0005:0000:0000.0007/input/input38
U: Uniq=00:00:00:00:00:02
H: Handlers=sysrq kbd event20 
B: PROP=0
B: EV=100013
B: KEY=1000000000007 ff800000000007ff febeffdfffefffff fffffffffffffffe
B: MSC=10

I: Bus=0005 Vendor=0000 Product=0000 Version=0000
N: Name="MX Anywhere 2S Mouse"
P: Phys=00:00:00:00:00:01
S: Sysfs=/devices/virtual/misc/uhid/0005:0000:0000.0007/input/input39
U: Uniq=00:00:00:00:00:02
H: Handlers=event21 mouse4 
B: PROP=0
B: EV=17
B: KEY=ffff0000 0 0 0 0
B: REL=1943
B: MSC=10
"#;

    #[test]
    fn picks_the_pointer_node_not_the_keyboard_one() {
        let nodes = parse_nodes(MX_ANYWHERE_2S_BT);
        assert_eq!(nodes.len(), 2);
        assert!(nodes[0].is_keyboard && !nodes[0].is_pointer);
        assert!(nodes[1].is_pointer && !nodes[1].is_keyboard);

        let reg = Registry::builtin();
        let found = find_node(reg.get("logitech_mx_anywhere_2s").unwrap(), &nodes).unwrap();
        assert_eq!(found.path, "/dev/input/event21");
        assert!(find_node(reg.get("logitech_mx_anywhere_3").unwrap(), &nodes).is_none());
    }

    #[test]
    fn keyboard_node_can_be_requested() {
        let text = MX_ANYWHERE_2S_BT.replace("MX Anywhere 2S", "Microsoft Sculpt Comfort Mouse");
        let reg = Registry::builtin();
        let nodes = parse_nodes(&text);
        let found = find_node(reg.get("microsoft_sculpt_comfort").unwrap(), &nodes).unwrap();
        assert_eq!(found.path, "/dev/input/event20");
    }
}

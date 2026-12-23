//! Regole udev generate dalle definizioni dei dispositivi.

use crate::drivers::registry::Registry;

const ACCESS: &str = "TAG+=\"uaccess\", MODE=\"0660\", GROUP=\"input\"";

/// I valori interpolati sono già stati convalidati da `DeviceDefinition`.
pub fn rules(reg: &Registry) -> String {
    let mut out = String::from(
        "# MouseDeck - udev rules for supported mice and uinput\n\
         # Generated with: mousedeck --print-udev-rules\n",
    );
    for def in reg.devices.iter().map(|d| &d.definition) {
        let m = &def.matching;
        out += &format!("\n# {}\n", def.id);
        for product in &m.products {
            out += &format!(
                "KERNEL==\"event*\", SUBSYSTEM==\"input\", ATTRS{{id/vendor}}==\"{}\", ATTRS{{id/product}}==\"{}\", {ACCESS}\n",
                m.vendor.to_lowercase(),
                product.to_lowercase()
            );
        }
        for name in &m.names {
            out += &format!("KERNEL==\"event*\", SUBSYSTEM==\"input\", ATTRS{{name}}==\"*{name}*\", {ACCESS}\n");
        }
    }
    out += &format!(
        "\n# Accesso a uinput per emettere tasti e click virtuali\n\
         KERNEL==\"uinput\", SUBSYSTEM==\"misc\", OPTIONS+=\"static_node=uinput\", {ACCESS}\n"
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rigenerare con:
    /// `cargo run -- --print-udev-rules --builtin > ../packaging/arch/70-mousedeck.rules`
    #[test]
    fn packaged_rules_are_up_to_date() {
        let packaged = include_str!("../../packaging/70-mousedeck.rules");
        assert_eq!(packaged, rules(&Registry::load(std::path::Path::new("/nonexistent"))));
    }
}

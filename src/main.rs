mod autostart;
mod bluetooth;
mod config;
mod drivers;
mod engine;
mod i18n;
mod permissions;
mod ui;

use crate::drivers::registry::{self, Registry};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    i18n::set_italian(i18n::system_is_italian());
    if args.len() > 1 {
        // Terzo argomento dei comandi eseguiti con pkexec: la lingua dell'interfaccia
        if let Some(language @ ("it" | "en")) = args.get(3).map(String::as_str) {
            i18n::set_italian(language == "it");
        }
        if args[1] == "--version" || args[1] == "-v" {
            println!("MouseDeck {}", env!("CARGO_PKG_VERSION"));
            std::process::exit(0);
        } else if args[1] == "--print-udev-rules" {
            let registry = if args.get(2).is_some_and(|a| a == "--builtin") {
                Registry::load(std::path::Path::new("/nonexistent"))
            } else {
                registry::current().as_ref().clone()
            };
            print!("{}", drivers::udev::rules(&registry));
            std::process::exit(0);
        } else if args[1] == "--check-devices" {
            let registry = Registry::load(&registry::devices_dir());
            println!("{}", tr!("Cartella: {}", "Folder: {}", registry::devices_dir().display()));
            for d in &registry.devices {
                let bundled = tr!("incluso", "bundled");
                let source = d.file.as_deref().unwrap_or(&bundled);
                println!("  OK      {} ({}) [{}]", d.definition.id, d.definition.name, source);
            }
            for e in &registry.errors {
                println!("{}", tr!("  ERRORE  {}: {}", "  ERROR   {}: {}", e.file, e.message));
            }
            std::process::exit(if registry.errors.is_empty() { 0 } else { 1 });
        } else if args[1] == "--setup-permissions" {
            let target_user = args.get(2).cloned().unwrap_or_else(|| {
                std::env::var("USER").unwrap_or_else(|_| "root".to_string())
            });
            match permissions::perform_native_install(&target_user) {
                Ok(msg) => {
                    println!("{}", msg);
                    std::process::exit(0);
                }
                Err(err) => {
                    eprintln!("{}", err);
                    std::process::exit(1);
                }
            }
        } else if args[1] == "--restore-permissions" {
            let target_user = args.get(2).cloned().unwrap_or_else(|| {
                std::env::var("USER").unwrap_or_else(|_| "root".to_string())
            });
            match permissions::perform_native_restore(&target_user) {
                Ok(msg) => {
                    println!("{}", msg);
                    std::process::exit(0);
                }
                Err(err) => {
                    eprintln!("{}", err);
                    std::process::exit(1);
                }
            }
        }
    }

    if let Err(e) = ui::run() {
        eprintln!("{}", tr!("Impossibile avviare l'interfaccia: {}", "Cannot start the interface: {}", e));
        std::process::exit(1);
    }
}

//! Supporto dei mouse guidato da file.
//!
//! Ogni mouse è descritto da un file TOML (vedi `docs/DEVICES.md`):
//! nessun modello è cablato nel codice Rust.

pub mod definition;
pub mod nodes;
pub mod registry;
pub mod remap;
pub mod udev;

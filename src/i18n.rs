//! Lingua dei messaggi per l'utente. I log restano sempre in inglese.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

thread_local! {
    static FORCE_ENGLISH: Cell<bool> = const { Cell::new(false) };
}
static ITALIAN: AtomicBool = AtomicBool::new(false);

pub fn italian() -> bool {
    ITALIAN.load(Ordering::Relaxed) && !FORCE_ENGLISH.get()
}

/// Esegue `f` con i messaggi in inglese, per i log.
pub fn in_english<T>(f: impl FnOnce() -> T) -> T {
    let previous = FORCE_ENGLISH.replace(true);
    let result = f();
    FORCE_ENGLISH.set(previous);
    result
}

/// Cambia lingua e indica se era diversa.
pub fn set_italian(italian: bool) -> bool {
    ITALIAN.swap(italian, Ordering::Relaxed) != italian
}

pub fn code() -> &'static str {
    if italian() { "it" } else { "en" }
}

pub fn system_is_italian() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
        .is_some_and(|locale| locale.starts_with("it"))
}

/// `tr!("Ciao {}", "Hello {}", name)`: come `format!`, nella lingua corrente.
#[macro_export]
macro_rules! tr {
    ($it:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::italian() { format!($it $(, $arg)*) } else { format!($en $(, $arg)*) }
    };
}

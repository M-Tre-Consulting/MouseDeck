use std::fs;
use std::path::PathBuf;

/// File da eseguire per riavviare l'app. Dentro un'AppImage l'eseguibile sta in
/// un mount temporaneo, quindi serve il percorso dell'AppImage stessa.
pub fn launch_path() -> std::io::Result<PathBuf> {
    match std::env::var_os("APPIMAGE") {
        Some(path) => Ok(path.into()),
        None => std::env::current_exe(),
    }
}

fn get_autostart_desktop_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("autostart/mousedeck.desktop"))
}

pub fn is_autostart_enabled() -> bool {
    get_autostart_desktop_path().map(|p| p.exists()).unwrap_or(false)
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let desktop_path = get_autostart_desktop_path()
        .ok_or_else(|| crate::tr!("Cartella di configurazione utente non trovata", "User configuration folder not found"))?;

    if enabled {
        let parent = desktop_path.parent().ok_or_else(|| crate::tr!("Percorso non valido", "Invalid path"))?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;

        let current_exe = launch_path()
            .map_err(|e| crate::tr!("Impossibile trovare l'eseguibile: {}", "Cannot locate the executable: {}", e))?;

        let content = format!(
            r#"[Desktop Entry]
Type=Application
Name=MouseDeck
GenericName=Mouse remapper
GenericName[it]=Rimappatore per mouse
Comment=Remap mouse buttons and gestures
Comment[it]=Rimappa pulsanti e gesti del mouse
Exec="{}" --minimized
Icon=mousedeck
Terminal=false
Categories=Utility;Settings;HardwareSettings;
StartupNotify=false
X-GNOME-Autostart-enabled=true
"#,
            current_exe.to_string_lossy()
        );

        fs::write(&desktop_path, content)
            .map_err(|e| crate::tr!("Impossibile scrivere il file di avvio: {}", "Cannot write the startup file: {}", e))?;
    } else {
        if desktop_path.exists() {
            fs::remove_file(&desktop_path)
                .map_err(|e| crate::tr!("Impossibile rimuovere il file di avvio: {}", "Cannot remove the startup file: {}", e))?;
        }
    }

    Ok(())
}

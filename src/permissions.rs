use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::Command;
use serde::{Deserialize, Serialize};

use crate::drivers::{nodes, registry, udev};
use crate::{i18n, tr};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub timestamp: String,
    pub target_user: String,
    pub user_was_in_input_group: bool,
    pub rule_file: String,
    pub module_file: String,
    pub backed_up_rules: Option<String>,
    pub backed_up_modules: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PermissionStatus {
    pub uinput_accessible: bool,
    pub input_nodes_accessible: bool,
    pub rules_installed: bool,
    pub backup_exists: bool,
    pub backup_timestamp: Option<String>,
}

fn get_user_home(username: &str) -> PathBuf {
    if let Ok(content) = std::fs::read_to_string("/etc/passwd") {
        for line in content.lines() {
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() >= 6 && parts[0] == username {
                return PathBuf::from(parts[5]);
            }
        }
    }
    PathBuf::from(format!("/home/{}", username))
}

fn is_user_in_group(username: &str, group: &str) -> bool {
    if let Ok(output) = Command::new("id").args(["-nG", username]).output() {
        let groups = String::from_utf8_lossy(&output.stdout);
        groups.split_whitespace().any(|g| g == group)
    } else {
        false
    }
}

pub fn check_permissions() -> PermissionStatus {
    let uinput_ok = OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/uinput")
        .is_ok();

    // Check the input nodes of every known mouse that is connected
    let reg = registry::current();
    let nodes_ok = nodes::list_nodes()
        .iter()
        .filter(|n| reg.find(&n.vendor, &n.product, &n.name).is_some())
        .all(|n| OpenOptions::new().read(true).open(&n.path).is_ok());

    let rule_path = Path::new("/etc/udev/rules.d/70-mousedeck.rules");
    let rules_installed = rule_path.exists();

    // Check for backup manifest in user config or /etc
    let mut backup_exists = false;
    let mut backup_timestamp = None;

    let manifest_candidates = [
        dirs::config_dir().map(|d| d.join("mousedeck/backup/manifest.json")),
        Some(Path::new("/etc/mousedeck/backup/manifest.json").to_path_buf()),
    ];

    for candidate in manifest_candidates.into_iter().flatten() {
        if candidate.exists() {
            if let Ok(data) = std::fs::read_to_string(&candidate) {
                if let Ok(manifest) = serde_json::from_str::<BackupManifest>(&data) {
                    backup_exists = true;
                    backup_timestamp = Some(manifest.timestamp);
                    break;
                }
            }
        }
    }

    PermissionStatus {
        uinput_accessible: uinput_ok,
        input_nodes_accessible: nodes_ok,
        rules_installed,
        backup_exists,
        backup_timestamp,
    }
}

pub fn perform_native_install(target_user: &str) -> Result<String, String> {
    let backup_dir = Path::new("/etc/mousedeck/backup");
    std::fs::create_dir_all(backup_dir)
        .map_err(|e| tr!("Impossibile creare la cartella di backup /etc/mousedeck/backup: {}", "Cannot create the backup folder /etc/mousedeck/backup: {}", e))?;

    let user_home = get_user_home(target_user);
    let user_backup_dir = user_home.join(".config/mousedeck/backup");
    std::fs::create_dir_all(&user_backup_dir).ok();

    let rule_file = Path::new("/etc/udev/rules.d/70-mousedeck.rules");
    let module_file = Path::new("/etc/modules-load.d/mousedeck-uinput.conf");

    // Check if target user was already in input group
    let user_was_in_input = is_user_in_group(target_user, "input");

    // Backup pre-existing rules if not created by MouseDeck
    let mut backed_up_rules = None;
    if rule_file.exists() {
        let content = std::fs::read_to_string(rule_file).unwrap_or_default();
        if !content.contains("MouseDeck") {
            let dest = backup_dir.join("70-mousedeck.rules.orig");
            std::fs::copy(rule_file, &dest).ok();
            backed_up_rules = Some(dest.to_string_lossy().to_string());
        }
    }

    // Backup pre-existing modules config
    let mut backed_up_modules = None;
    if module_file.exists() {
        let content = std::fs::read_to_string(module_file).unwrap_or_default();
        if !content.contains("uinput") {
            let dest = backup_dir.join("mousedeck-uinput.conf.orig");
            std::fs::copy(module_file, &dest).ok();
            backed_up_modules = Some(dest.to_string_lossy().to_string());
        }
    }

    // Remove legacy sculptflow files if any
    std::fs::remove_file("/etc/udev/rules.d/70-sculpt-comfort.rules").ok();
    std::fs::remove_file("/etc/modules-load.d/sculptflow-uinput.conf").ok();

    // Write backup manifest
    let manifest = BackupManifest {
        timestamp: chrono::Utc::now().to_rfc3339(),
        target_user: target_user.to_string(),
        user_was_in_input_group: user_was_in_input,
        rule_file: rule_file.to_string_lossy().to_string(),
        module_file: module_file.to_string_lossy().to_string(),
        backed_up_rules,
        backed_up_modules,
    };

    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| tr!("Errore serializzazione manifest: {}", "Cannot write the backup manifest: {}", e))?;

    std::fs::write(backup_dir.join("manifest.json"), &manifest_json).ok();
    std::fs::write(user_backup_dir.join("manifest.json"), &manifest_json).ok();

    // Write udev rules, including the mice the user added. This runs as root:
    // definitions are validated on load, and parse errors are not reported
    // because they could quote files the user cannot read.
    let reg = registry::Registry::load(&user_home.join(".config/mousedeck/devices"));
    std::fs::create_dir_all("/etc/udev/rules.d").ok();
    std::fs::write(rule_file, udev::rules(&reg))
        .map_err(|e| tr!("Errore scrittura regola udev in {:?}: {}", "Cannot write the udev rules to {:?}: {}", rule_file, e))?;

    // Write modules-load.d
    if Path::new("/etc/modules-load.d").exists() {
        std::fs::write(module_file, "uinput\n").ok();
    }

    // Load uinput
    let _ = Command::new("modprobe").arg("uinput").output();

    // Add user to input group if not already in it
    if !user_was_in_input && !target_user.is_empty() && target_user != "root" {
        let _ = Command::new("usermod").args(["-aG", "input", target_user]).output();
    }

    // Reload udev
    let _ = Command::new("udevadm").args(["control", "--reload-rules"]).output();
    let _ = Command::new("udevadm").args(["trigger", "--subsystem-match=input"]).output();
    let _ = Command::new("udevadm").args(["trigger", "--subsystem-match=misc"]).output();

    // Fix permissions on /dev/uinput
    let _ = Command::new("chmod").args(["0660", "/dev/uinput"]).output();
    let _ = Command::new("chgrp").args(["input", "/dev/uinput"]).output();
    if !target_user.is_empty() && target_user != "root" {
        let _ = Command::new("setfacl")
            .args(["-m", &format!("u:{}:rw", target_user), "/dev/uinput"])
            .output();
    }

    // Fix ownership of user config directory
    let user_mousedeck_dir = user_home.join(".config/mousedeck");
    let _ = Command::new("chown")
        .args(["-R", &format!("{}:{}", target_user, target_user), &user_mousedeck_dir.to_string_lossy()])
        .output();

    Ok(tr!("Regole di accesso installate. Se il mouse non risponde, esci dalla sessione e rientra.", "Access rules installed. If the mouse does not respond, log out and back in."))
}

pub fn perform_native_restore(target_user: &str) -> Result<String, String> {
    let user_home = get_user_home(target_user);
    let manifest_candidates = [
        Path::new("/etc/mousedeck/backup/manifest.json").to_path_buf(),
        user_home.join(".config/mousedeck/backup/manifest.json"),
    ];

    let mut user_was_in_input = true;
    for cand in &manifest_candidates {
        if let Ok(data) = std::fs::read_to_string(cand) {
            if let Ok(manifest) = serde_json::from_str::<BackupManifest>(&data) {
                user_was_in_input = manifest.user_was_in_input_group;
                break;
            }
        }
    }

    let rule_orig = Path::new("/etc/mousedeck/backup/70-mousedeck.rules.orig");
    let rule_file = Path::new("/etc/udev/rules.d/70-mousedeck.rules");
    if rule_orig.exists() {
        std::fs::copy(rule_orig, rule_file).ok();
    } else {
        std::fs::remove_file(rule_file).ok();
        std::fs::remove_file("/etc/udev/rules.d/70-sculpt-comfort.rules").ok();
    }

    let mod_orig = Path::new("/etc/mousedeck/backup/mousedeck-uinput.conf.orig");
    let mod_file = Path::new("/etc/modules-load.d/mousedeck-uinput.conf");
    if mod_orig.exists() {
        std::fs::copy(mod_orig, mod_file).ok();
    } else {
        std::fs::remove_file(mod_file).ok();
        std::fs::remove_file("/etc/modules-load.d/sculptflow-uinput.conf").ok();
    }

    if !user_was_in_input && !target_user.is_empty() && target_user != "root" {
        let _ = Command::new("gpasswd").args(["-d", target_user, "input"]).output();
    }

    if !target_user.is_empty() && target_user != "root" && Path::new("/dev/uinput").exists() {
        let _ = Command::new("setfacl")
            .args(["-x", &format!("u:{}", target_user), "/dev/uinput"])
            .output();
    }

    // Reload udev
    let _ = Command::new("udevadm").args(["control", "--reload-rules"]).output();
    let _ = Command::new("udevadm").args(["trigger", "--subsystem-match=input"]).output();
    let _ = Command::new("udevadm").args(["trigger", "--subsystem-match=misc"]).output();

    // Clean up backup dirs
    std::fs::remove_dir_all("/etc/mousedeck/backup").ok();
    std::fs::remove_dir_all(user_home.join(".config/mousedeck/backup")).ok();

    Ok(tr!("Regole rimosse: il sistema è tornato allo stato iniziale.", "Rules removed: the system is back to its initial state."))
}

pub fn run_permissions_action(action: &str) -> Result<String, String> {
    let current_exe = crate::autostart::launch_path()
        .map_err(|e| tr!("Impossibile individuare il percorso del binario: {}", "Cannot locate the executable: {}", e))?;

    let target_user = std::env::var("USER").unwrap_or_else(|_| "root".to_string());

    let flag = match action {
        "restore" => "--restore-permissions",
        _ => "--setup-permissions",
    };

    let output = Command::new("pkexec")
        .arg(&current_exe)
        .arg(flag)
        .arg(&target_user)
        .arg(i18n::code()) // pkexec azzera le variabili della lingua
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                tr!("'pkexec' (Polkit) non è installato.", "'pkexec' (Polkit) is not installed.")
            } else {
                tr!("Errore durante la richiesta di elevazione privilegi: {}", "Cannot request administrator privileges: {}", e)
            }
        })?;

    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if stdout.is_empty() {
            Ok(match action {
                "restore" => tr!("Regole rimosse.", "Rules removed."),
                _ => tr!("Regole di accesso installate.", "Access rules installed."),
            })
        } else {
            Ok(stdout)
        }
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let code = output.status.code();
        if code == Some(126) || code == Some(127) || stderr.contains("dismissed") || stderr.contains("not granted") {
            Err(tr!("Autenticazione annullata o non autorizzata.", "Authentication cancelled or not authorized."))
        } else if stderr.is_empty() {
            Err(tr!("Operazione non completata.", "The operation did not complete."))
        } else {
            Err(stderr)
        }
    }
}

pub fn run_setup_permissions() -> Result<String, String> {
    run_permissions_action("install")
}

pub fn run_restore_permissions() -> Result<String, String> {
    run_permissions_action("restore")
}

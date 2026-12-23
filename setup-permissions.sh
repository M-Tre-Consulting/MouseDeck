#!/usr/bin/env bash
# =============================================================================
# MouseDeck - Linux system permissions: setup and restore
# =============================================================================
# Installs the udev rules and kernel module configuration, backs up the original
# state, and restores it.
#
# Usage:
#   sudo ./setup-permissions.sh install   (default: install and create a backup)
#   sudo ./setup-permissions.sh restore   (restore the original state of the system)
#   sudo ./setup-permissions.sh status    (show the current state)
# =============================================================================

set -e

ACTION="${1:-install}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# Ask for root privileges if missing (install and restore only)
if [ "$ACTION" != "status" ] && [ "$EUID" -ne 0 ]; then
    echo "This script needs administrator privileges to configure udev."
    if command -v pkexec >/dev/null 2>&1; then
        exec pkexec bash "$0" "$@"
    else
        exec sudo bash "$0" "$@"
    fi
fi

# Find the user who started the script (also through sudo or pkexec)
if [ -n "$PKEXEC_UID" ]; then
    TARGET_USER=$(id -un "$PKEXEC_UID" 2>/dev/null || true)
elif [ -n "$SUDO_USER" ]; then
    TARGET_USER="$SUDO_USER"
else
    TARGET_USER="$(logname 2>/dev/null || whoami)"
fi

TARGET_HOME=""
if [ -n "$TARGET_USER" ]; then
    TARGET_HOME=$(getent passwd "$TARGET_USER" | cut -d: -f6 2>/dev/null || true)
fi
if [ -z "$TARGET_HOME" ]; then
    TARGET_HOME="$HOME"
fi

BACKUP_DIR="/etc/mousedeck/backup"
USER_BACKUP_DIR="${TARGET_HOME}/.config/mousedeck/backup"
MANIFEST_FILE="${BACKUP_DIR}/manifest.json"
USER_MANIFEST_FILE="${USER_BACKUP_DIR}/manifest.json"

RULE_FILE="/etc/udev/rules.d/70-mousedeck.rules"
MODULE_FILE="/etc/modules-load.d/mousedeck-uinput.conf"
OLD_RULE_FILE="/etc/udev/rules.d/70-sculpt-comfort.rules"
OLD_MODULE_FILE="/etc/modules-load.d/sculptflow-uinput.conf"

do_install() {
    echo "=== [MouseDeck] Installing permissions and creating a backup ==="
    mkdir -p "$BACKUP_DIR"

    # 1. Check whether the user was already in the input group
    USER_WAS_IN_INPUT="false"
    if [ -n "$TARGET_USER" ] && id -nG "$TARGET_USER" 2>/dev/null | grep -qw "input"; then
        USER_WAS_IN_INPUT="true"
    fi

    # 2. Back up existing udev rules not created by MouseDeck
    BACKED_UP_RULES=""
    if [ -f "$RULE_FILE" ] && ! grep -q "MouseDeck" "$RULE_FILE" 2>/dev/null; then
        echo "-> Backing up the existing udev rules..."
        cp "$RULE_FILE" "${BACKUP_DIR}/70-mousedeck.rules.orig"
        BACKED_UP_RULES="${BACKUP_DIR}/70-mousedeck.rules.orig"
    fi

    # 3. Back up the existing module configuration
    BACKED_UP_MODULES=""
    if [ -f "$MODULE_FILE" ] && ! grep -q "uinput" "$MODULE_FILE" 2>/dev/null; then
        echo "-> Backing up the existing module configuration..."
        cp "$MODULE_FILE" "${BACKUP_DIR}/mousedeck-uinput.conf.orig"
        BACKED_UP_MODULES="${BACKUP_DIR}/mousedeck-uinput.conf.orig"
    fi

    # 4. Remove old rules that use the former name SculptFlow
    rm -f "$OLD_RULE_FILE" "$OLD_MODULE_FILE"

    TIMESTAMP=$(date -u +"%Y-%m-%dT%H:%M:%SZ")

    # 5. Write the JSON backup manifest
    cat << EOF > "$MANIFEST_FILE"
{
  "timestamp": "$TIMESTAMP",
  "target_user": "$TARGET_USER",
  "user_was_in_input_group": $USER_WAS_IN_INPUT,
  "rule_file": "$RULE_FILE",
  "module_file": "$MODULE_FILE",
  "backed_up_rules": $([ -n "$BACKED_UP_RULES" ] && echo "\"$BACKED_UP_RULES\"" || echo "null"),
  "backed_up_modules": $([ -n "$BACKED_UP_MODULES" ] && echo "\"$BACKED_UP_MODULES\"" || echo "null")
}
EOF

    # 6. Write the MouseDeck udev rules
    echo "-> Writing the udev rules to $RULE_FILE..."
    # Generated from the files in devices/. For mice added by the user in
    # ~/.config/mousedeck/devices/ use the setup in the app.
    install -m 0644 "$SCRIPT_DIR/packaging/70-mousedeck.rules" "$RULE_FILE"

    # 7. uinput kernel module
    echo "-> Loading the uinput kernel module..."
    modprobe uinput 2>/dev/null || true

    if [ -d /etc/modules-load.d ]; then
        echo "uinput" > "$MODULE_FILE"
    fi

    # 8. Add the user to the input group
    if [ -n "$TARGET_USER" ] && id "$TARGET_USER" &>/dev/null; then
        if getent group input >/dev/null; then
            echo "-> Adding user '$TARGET_USER' to the 'input' group..."
            usermod -aG input "$TARGET_USER" || true
        fi
    fi

    # 9. Reload udev
    echo "-> Reloading udev..."
    udevadm control --reload-rules
    udevadm trigger --subsystem-match=input || true
    udevadm trigger --subsystem-match=misc || true

    if [ -e /dev/uinput ]; then
        chmod 0660 /dev/uinput || true
        chgrp input /dev/uinput 2>/dev/null || true
        if [ -n "$TARGET_USER" ] && [ "$TARGET_USER" != "root" ]; then
            setfacl -m u:"$TARGET_USER":rw /dev/uinput 2>/dev/null || true
        fi
    fi

    # 10. Copy the manifest to the user's home, readable without root
    if [ -n "$TARGET_USER" ] && [ -d "$TARGET_HOME" ]; then
        mkdir -p "$USER_BACKUP_DIR"
        cp "$MANIFEST_FILE" "$USER_MANIFEST_FILE"
        chown -R "$TARGET_USER":"$TARGET_USER" "${TARGET_HOME}/.config/mousedeck" 2>/dev/null || true
    fi

    echo ""
    echo "✅ Installation and backup complete."
    echo "Manifest saved in: $MANIFEST_FILE"
}

do_restore() {
    echo "=== [MouseDeck] Restoring permissions ==="

    MANIFEST=""
    if [ -f "$MANIFEST_FILE" ]; then
        MANIFEST="$MANIFEST_FILE"
    elif [ -f "$USER_MANIFEST_FILE" ]; then
        MANIFEST="$USER_MANIFEST_FILE"
    fi

    USER_WAS_IN_INPUT="true"
    if [ -n "$MANIFEST" ]; then
        echo "-> Found backup manifest: $MANIFEST"
        if grep -q '"user_was_in_input_group": false' "$MANIFEST" 2>/dev/null; then
            USER_WAS_IN_INPUT="false"
        fi
    fi

    # 1. Restore or delete the udev rules
    if [ -f "${BACKUP_DIR}/70-mousedeck.rules.orig" ]; then
        echo "-> Restoring the original udev rules..."
        cp "${BACKUP_DIR}/70-mousedeck.rules.orig" "$RULE_FILE"
    else
        echo "-> Removing the MouseDeck udev rules ($RULE_FILE)..."
        rm -f "$RULE_FILE" "$OLD_RULE_FILE"
    fi

    # 2. Restore or delete the module configuration
    if [ -f "${BACKUP_DIR}/mousedeck-uinput.conf.orig" ]; then
        echo "-> Restoring the original module configuration..."
        cp "${BACKUP_DIR}/mousedeck-uinput.conf.orig" "$MODULE_FILE"
    else
        echo "-> Removing the MouseDeck module configuration ($MODULE_FILE)..."
        rm -f "$MODULE_FILE" "$OLD_MODULE_FILE"
    fi

    # 3. Leave the input group only if MouseDeck added the user
    if [ "$USER_WAS_IN_INPUT" = "false" ] && [ -n "$TARGET_USER" ]; then
        echo "-> Removing user '$TARGET_USER' from the 'input' group..."
        gpasswd -d "$TARGET_USER" input 2>/dev/null || true
    fi

    if [ -n "$TARGET_USER" ] && [ "$TARGET_USER" != "root" ] && [ -e /dev/uinput ]; then
        setfacl -x u:"$TARGET_USER" /dev/uinput 2>/dev/null || true
    fi

    # 4. Reload udev
    echo "-> Reloading the udev rules..."
    udevadm control --reload-rules
    udevadm trigger --subsystem-match=input || true
    udevadm trigger --subsystem-match=misc || true

    # 5. Delete the backup files
    echo "-> Cleaning up the backup files..."
    rm -rf "$BACKUP_DIR"
    rm -rf "$USER_BACKUP_DIR"

    echo ""
    echo "✅ Restore complete. The system is back to its original state."
}

do_status() {
    echo "=== MouseDeck permissions ==="
    if [ -f "$RULE_FILE" ]; then
        echo "udev rules: present ($RULE_FILE)"
    else
        echo "udev rules: not present"
    fi

    if [ -f "$MANIFEST_FILE" ] || [ -f "$USER_MANIFEST_FILE" ]; then
        echo "Backup: present"
        [ -f "$MANIFEST_FILE" ] && cat "$MANIFEST_FILE"
    else
        echo "Backup: none"
    fi
}

case "$ACTION" in
    install|setup)
        do_install
        ;;
    restore|uninstall|clean)
        do_restore
        ;;
    status)
        do_status
        ;;
    *)
        echo "Unknown action: $ACTION"
        echo "Usage: $0 [install|restore|status]"
        exit 1
        ;;
esac

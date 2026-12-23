# MouseDeck 🖱️⚡
> **Universal Linux Mouse Dashboard & Gesture Remapper (Logitech G502 X, MX Master 3, MX Anywhere 2S / 3 & Microsoft Sculpt Comfort Mouse)**  
> Built with **Rust**, **[Slint](https://slint.dev)**, and **Linux evdev/uinput**. A single native binary: no WebKit, GTK or Node.js. Native support for **Wayland** (Hyprland, Sway, GNOME, KDE) and **X11**.

---

## 🌟 Overview

**MouseDeck** is a modern Linux desktop utility designed to monitor, configure, and remap advanced pointing devices.
- **Logitech G502 X Lightspeed / PLUS:** Native low-latency Linux driver for LIGHTSPEED 2.4GHz wireless and USB wired connections. Program the G6 Sniper (DPI Shift) paddle, G4/G5 thumb keys, G7/G8 index wing buttons, G9 profile button, and dual-mode 4-way tilt scroll wheel with live telemetry and battery gauge.
- **Logitech MX Anywhere 2S & MX Anywhere 3 / 3S:** Program the thumb buttons (Forward / Back), wheel click, and horizontal scroll, over Bluetooth Low Energy or the Unifying receiver.
- **Logitech MX Master 3 / 3S:** Program the thumb buttons (Forward / Back), side thumb wheel, and wheel click. The gesture and SmartShift buttons are not supported.
- **Microsoft Sculpt Comfort Mouse:** Low-latency driver for the signature capacitive blue touch strip (Windows button), intercepting and canceling hardcoded OS chords.

Every mouse is described by a plain **TOML file**: add a new one, or change an existing one, by editing a file in `~/.config/mousedeck/devices/`. No recompiling, no restart. See [docs/DEVICES.md](docs/DEVICES.md) ([italiano](docs/DEVICES.it.md)).

### Key Features:
- **Zero-Latency Rust Engine:** Grabs hardware input events directly via `evdev` (`EVIOCGRAB`), cancels original OS chords, and emulates custom shortcuts, mouse clicks, media controls, or shell commands through `/dev/uinput`.
- **Zero Interference with Laptop/Desktop Keyboards:** The mouse exposes three distinct input nodes (`pointer`, `consumer control`, and `virtual keyboard`). MouseDeck captures **only** the mouse keyboard node, leaving your physical typing keyboard 100% untouched.
- **Background Execution & System Tray:** Closing the main window cleanly minimizes MouseDeck to the system tray (StatusNotifierItem). Your gesture remappings continue running uninterrupted in the background.
- **Autostart at Boot:** One-click toggle in Settings to register MouseDeck with the XDG Autostart specification (`~/.config/autostart/mousedeck.desktop`). Launches silently minimized to the tray at user login.
- **Native Polkit Privilege Escalation:** Hardware permission setup is completely integrated into the app. When requesting udev permissions, the native desktop Polkit authentication dialog prompts for the administrator password—no terminal, no bash scripting required.
- **Automatic Snapshot Backup & 1-Click Rollback:** Prior to writing udev rules, MouseDeck saves an atomic snapshot of any pre-existing system state. If you ever uninstall or want to revert, a single click restores your pristine system configuration.
- **Multi-Source Battery Telemetry:** Queries BlueZ D-Bus, UPower, and sysfs to display battery status, connection signal, MAC address, and host adapter info. Handles modern BLE rechargeable mice (0–100% gauge) as well as classic BT 3.0 AA alkaline mice.
- **Fluent-Style Interface:** Light and dark themes that follow the system, in Italian and English.
- **Live Test:** A drawing of your mouse whose controls light up as you press them, with an event history.
- **Fail-Safe Cursor Protection:** Exclusive grabbing (`EVIOCGRAB`) is activated only if `/dev/uinput` is writable and verified. If permissions are missing, MouseDeck defaults to passive monitor mode without grabbing, ensuring that your physical mouse pointer never freezes.

---

## 📋 Device & Feature Support Matrix

| Device / Model | Connection Method | Remappable Controls | Telemetry / Battery | Support Status |
| :--- | :--- | :--- | :--- | :--- |
| **Logitech G502 X Lightspeed / PLUS** | LIGHTSPEED 2.4 GHz & USB-C Wired | • G6 Sniper (DPI Shift paddle)<br>• G4 / G5 (Thumb side buttons)<br>• G7 / G8 (Index wing DPI adjustment)<br>• G9 (Profile / top button)<br>• Center wheel click & 4-way tilt (L/R) | ✅ Live percentage (UPower / sysfs hidpp) | **100% Supported** (Native driver) |
| **Logitech G502 HERO / Lightspeed** | LIGHTSPEED 2.4 GHz & USB Wired | • G6 Sniper (DPI Shift)<br>• G4 / G5 Thumb buttons<br>• G7 / G8 Index DPI buttons<br>• G9 Profile button<br>• Center wheel click & 4-way tilt | ✅ Battery / Status via UPower | **100% Supported** (Compatible) |
| **Logitech MX Anywhere 2S** | Bluetooth LE & Unifying Receiver (2.4 GHz) | • Thumb side buttons (Forward / Back)<br>• Middle click<br>• Horizontal tilt wheel (L/R) | ✅ Live percentage (UPower / sysfs / D-Bus) | **Supported** |
| **Logitech MX Anywhere 3 / 3S** | Bluetooth LE & Unifying Receiver (Logi Bolt: see note) | • Thumb side buttons (Forward / Back)<br>• MagSpeed wheel click<br>• Horizontal scroll (hold a side button and scroll) | ✅ Live percentage (UPower / sysfs / D-Bus) | **Supported** |
| **Logitech MX Master 3 / 3S** | Bluetooth LE & Unifying Receiver (Logi Bolt: see note) | • Thumb side buttons (Forward / Back)<br>• Side thumb wheel (L/R)<br>• MagSpeed wheel click | ✅ Live percentage (UPower / sysfs / D-Bus) | **Supported** (not yet tested on hardware) |
| **Microsoft Sculpt Comfort Mouse** | Bluetooth 3.0 / Classic BT | • Blue capacitive touch strip (Swipe Up / Down)<br>• Windows button click (Capacitive tap)<br>• Center wheel click & horizontal tilt | ✅ Voltage / Status via BlueZ D-Bus | **100% Supported** (Native driver) |
| **Any other mouse** | Any | Whatever you describe in a [device file](docs/DEVICES.md) | ℹ️ If reported by the kernel, UPower or BlueZ | 🧩 Via TOML file |

> **Logi Bolt note:** if the kernel lists the receiver only as "Logitech USB Receiver", the mouse behind it cannot be identified automatically. Copy the device file and add the receiver's name or ID to `[match]`.

### 🖥️ Display Server & Desktop Environment Compatibility

| Desktop Environment / Compositor | Display Server | Status | Feature Details |
| :--- | :--- | :--- | :--- |
| **Hyprland** | Wayland | ✅ Tested & Supported | Zero-latency evdev hardware grab + uinput virtual emulation |
| **Sway** | Wayland | ✅ Tested & Supported | Full compatibility with shortcuts, workspaces, and shell commands |
| **GNOME (40+)** | Wayland & X11 | ✅ Tested & Supported | System tray execution (requires AppIndicator extension on GNOME) |
| **KDE Plasma (5/6)** | Wayland & X11 | ✅ Tested & Supported | Full integration with system tray and profile management |
| **Other WMs (i3, bspwm, XFCE)** | X11 / Wayland | ✅ Supported | Requires kernel module `uinput` and `uaccess` permissions |

---

## 🚀 System Requirements

- **Operating System:** Linux (Arch Linux, Omarchy, Fedora, Ubuntu, Debian, openSUSE, etc.)
- **Display Server:** Wayland (Hyprland, Sway, GNOME, KDE Plasma) or X11
- **Kernel:** Linux with `uinput` module enabled (standard on all modern Linux distros)
- **Build Tools:** Rust 1.95+, `pkg-config` and the fontconfig headers (`libfontconfig-dev` / `fontconfig-devel`)

---

## 🛠️ System Permissions & Security (udev + Polkit)

On Linux, user-space applications require `uaccess` udev tags on device nodes to intercept input events and generate virtual keys without running the GUI as `root`.

MouseDeck automates this entire flow:
1. **Within the App (Recommended):**
   - If permissions are missing, a prominent banner appears on launch.
   - Click **"Set up"** (also available in **Settings**).
   - Your desktop environment prompts for your admin password via native Polkit (`pkexec`).
   - MouseDeck creates a backup snapshot in `~/.config/mousedeck/backup/manifest.json`, writes `/etc/udev/rules.d/70-mousedeck.rules`, loads `uinput`, and reloads `udevadm`.
   - To clean up and uninstall, click **"Remove"** in Settings to revert all system modifications.
2. **Headless / CLI Mode:**
   ```bash
   # Install udev rules and create a backup snapshot
   pkexec mousedeck --setup-permissions <username>

   # Revert changes and restore original system state
   pkexec mousedeck --restore-permissions <username>

   # Validate device files / print the generated udev rules
   mousedeck --check-devices
   mousedeck --print-udev-rules
   ```

---

## 🏃 Running and Building

```bash
./run.sh                 # build and run
cargo build --release    # target/release/mousedeck
cargo test
```

---

## 📦 Packages

### Release build

Builds one binary and packages it as `.deb`, `.rpm`, `.pkg.tar.zst` and AppImage, plus `SHA256SUMS.txt`. Only `podman` or `docker` is required:
```bash
# Output in dist/release/v1.1.0/
bash scripts/build-release.sh 1.1.0

# Also create the tag and the GitHub release (requires gh and a clean, pushed tree)
bash scripts/build-release.sh 1.1.0 --publish
```
Pushing a `v*` tag runs the same script on GitHub Actions.

### Arch Linux, without containers
```bash
bash scripts/build-arch-package.sh --install
```

### What is included in all packages:
- 🚀 `/usr/bin/mousedeck` (standalone, stripped, LTO-optimized binary)
- 🖥️ `/usr/share/applications/mousedeck.desktop` (XDG desktop entry)
- 🎨 `/usr/share/icons/hicolor/` (full icon set: 16px, 24px, 32px, 48px, 64px, 128px, 256px, 512px)
- 🔐 `/usr/share/polkit-1/actions/io.github.mousedeck.policy` (native Polkit action)
- ⚙️ `/usr/lib/udev/rules.d/70-mousedeck.rules` (system udev rules for `uaccess` and `input` group)
- 🔌 `/usr/lib/modules-load.d/mousedeck-uinput.conf` (automatic `uinput` module load at boot)

---

## 💡 How the Sculpt Comfort Hardware Works

The Microsoft Sculpt Comfort Mouse exposes three kernel input nodes:
1. `/dev/input/eventX` (Pointer, buttons 1–5, horizontal tilt wheel)
2. `/dev/input/eventY` (Consumer Control / Multimedia)
3. `/dev/input/eventZ` (Hardware Virtual Keyboard)

When interacting with the blue side strip, the mouse hardware transmits:
- **Swipe Up:** `LeftCtrl` + `LeftMeta` + `Backspace`
- **Swipe Down:** `LeftCtrl` + `LeftMeta` + `Tab`
- **Windows Click:** `LeftMeta` (`KEY_LEFTMETA`) alone

MouseDeck's sub-millisecond Rust state machine (`src/drivers/remap.rs`, configured by `devices/microsoft_sculpt_comfort.toml`) intercepts these chord sequences, suppresses the raw OS keypresses, and instantly fires your configured action.

---

## 🧩 Preconfigured Profiles & Presets

MouseDeck includes out-of-the-box profiles that can be loaded with one click:

- 🪟 **Desktop Navigation (Workspaces):**
  - **Swipe Up:** `Super+Page_Up` (Previous Workspace)
  - **Swipe Down:** `Super+Page_Down` (Next Workspace)
  - **Windows Click:** `Super` (Application Overview / Launcher)
- ⚡ **Productivity:**
  - **Swipe Up:** `Ctrl+c` (Copy)
  - **Swipe Down:** `Ctrl+v` (Paste)
  - **Windows Click:** `Super+Space` (Quick Search / Spotlight)
- 🎵 **Multimedia:**
  - **Swipe Up:** `VolumeUp`
  - **Swipe Down:** `VolumeDown`
  - **Windows Click:** `PlayPause`
- 🌐 **Web Browsing:**
  - **Swipe Up:** `Ctrl+Tab` (Next Tab)
  - **Swipe Down:** `Ctrl+Shift+Tab` (Previous Tab)
  - **Windows Click:** `Ctrl+t` (New Tab)

Mappings chosen in the UI are stored in `~/.config/mousedeck/config.json` and override the defaults written in the device files.

---

## 📐 Project Architecture

```
mousedeck/
├── devices/                # Bundled mouse definitions (*.toml)
├── docs/                   # Device file format (English and Italian)
├── ui/                     # Slint interface
│   ├── main.slint          # Window, navigation and tray menu
│   ├── pages.slint         # Overview, buttons, live test, settings
│   ├── editor.slint        # Action editor and shortcut recorder
│   ├── diagram.slint       # Mouse picture with its clickable controls
│   ├── components.slint    # Fluent building blocks
│   ├── globals.slint       # Theme, translations, state shared with Rust
│   ├── mice/               # Mouse illustrations (original artwork)
│   └── icons/              # Microsoft Fluent System Icons (MIT)
├── src/
│   ├── main.rs             # Entry point and CLI
│   ├── ui.rs               # Connects the interface to the backend
│   ├── i18n.rs             # Language of user-facing messages
│   ├── config.rs           # Profiles and JSON persistence
│   ├── autostart.rs        # XDG autostart entry
│   ├── permissions.rs      # Polkit escalation, udev rules and backup
│   ├── bluetooth/          # BlueZ, UPower and battery
│   ├── drivers/            # File-driven mouse support
│   │   ├── definition.rs   # TOML format and validation
│   │   ├── registry.rs     # Bundled + user files, hot reload
│   │   ├── nodes.rs        # Input node discovery
│   │   ├── remap.rs        # evdev events -> controls
│   │   └── udev.rs         # udev rules generated from the files
│   └── engine/             # evdev loop and uinput emitter
├── packaging/              # Desktop entry, icons, udev, Polkit, nFPM, PKGBUILD
└── scripts/                # Release and packaging scripts
```

---

## 📄 License

Released under the **MIT License**. Free to use, modify, and distribute on any Linux system.

The interface uses Slint under its [Royalty-free license](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md), and the [Fluent System Icons](https://github.com/microsoft/fluentui-system-icons) under the MIT License.

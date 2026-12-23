# Device files

*Leggi in [italiano](DEVICES.it.md).*

Every mouse supported by MouseDeck is described by a `.toml` file. To add one,
or change an existing one, all you need is a text editor: no recompiling, no
restart. Changes are picked up automatically within a couple of seconds, the
next time the mouse moves.

| Folder | Contents |
| :--- | :--- |
| `~/.config/mousedeck/devices/*.toml` | **Your files.** Only the ones directly in this folder are read. |
| `~/.config/mousedeck/devices/builtin/` | Copies of the bundled definitions, as examples. They are not read and are rewritten at every start: do not edit them here. |
| `devices/` | The bundled definitions, in the source code. |

You can also open the folder from *Settings → Device files*.

## Changing a supported mouse

1. Copy the file from `builtin/` to the folder above it, for example
   `cp builtin/logitech_mx_master_3.toml .`
2. Edit the copy but keep its `id`: a file of yours with the same `id`
   replaces the bundled definition. Delete it to get the original back.

Actions chosen in the interface (stored in `config.json`) take precedence over
those in the file. To go back to the file, load the **Default (from file)**
preset.

## Adding a new mouse

A complete, working example:

```toml
id = "acme_mouse"            # only a-z, 0-9 and _
name = "Acme Mouse"

[match]
vendor = "1234"
products = ["abcd"]
names = ["Acme Mouse"]

[[controls]]
id = "back"
name = "Back"
buttons = ["BTN_SIDE"]
action = { type = "key_combo", value = "Alt+Left", name = "Previous page" }
```

1. Find the name and IDs in `/proc/bus/input/devices` (lines `N: Name=` and `I: Vendor= Product=`).
   Over Bluetooth the IDs may be `0000`: in that case use `names`.
2. Find the code of each button with `sudo evtest`.
3. Save the file and check it with `mousedeck --check-devices`. Errors are also
   shown in the interface; an invalid file is ignored.
4. In *Settings → Permissions* press **Update** (or **Set up**) to allow access
   to the new mouse. Only needed when the `[match]` section changes.
5. Select the mouse on the *Overview* page.

## Reference

### Header

| Field | Required | Meaning |
| :--- | :---: | :--- |
| `id` | yes | Unique identifier |
| `name` | yes | Name shown |
| `diagram` | no | Drawing: `generic` (default), `mx_anywhere_2s`, `mx_anywhere_3`, `mx_master`, `g502`, `sculpt` |
| `image` | no | Your own PNG, JPEG or SVG picture instead of the drawing, in the same folder as the file. Best at 240×310 proportions with no empty borders; then adjust the `position` of the controls |

Texts (`name` of controls and actions, `description`, `label`...) can be a
plain string or translated: `{ it = "Avanti", en = "Forward" }`.

### `[match]`: how to recognise the mouse

| Field | Meaning |
| :--- | :--- |
| `vendor` | Vendor ID, 4 hexadecimal digits |
| `products` | List of product IDs, one per connection type |
| `names` | Parts of the device name. Keep the same upper and lower case: they are also used in the udev rules |
| `node` | `mouse` (default), or `keyboard` if the buttons come from the mouse's keyboard node. Only one node is captured |
| `swallow_other_keys` | `true` to discard keys from the node that are not assigned to any control |

At least one item in `products` or `names` is required.

### `[info]` and `[groups]` (optional)

`[info]` holds the texts of the Overview page: `sensor`, `switches`,
`connection`, `battery`. `[groups]` defines the headings that group the
controls: `thumb = "Thumb buttons"`.

### `[[controls]]`: one block per button or gesture

| Field | Meaning |
| :--- | :--- |
| `id`, `name` | Required |
| `description`, `group` | Optional. `group` must exist in `[groups]` |
| `icon` | `arrow-left`, `arrow-right`, `arrow-up`, `arrow-down`, `mouse`, `crosshair`, `sliders`, `sparkles` |
| `position` | Point on the mouse drawing: `{ x = 0-240, y = 0-310 }` |
| `action` | Initial action. If missing, the button keeps its own behaviour |

and **exactly one** of:

| Field | Event |
| :--- | :--- |
| `buttons = ["BTN_SIDE"]` | Any of the listed buttons is pressed (evdev name or numeric code) |
| `horizontal_wheel = "left"` | One step of the horizontal wheel, `left` or `right` |
| `chord = ["KEY_LEFTMETA", "KEY_TAB"]` | Key combination sent by the mouse: modifiers, then the final key |
| `tap = "KEY_LEFTMETA"` | A modifier pressed and released on its own |

Left and right click cannot be remapped, so you never lose control of the mouse.

### Actions

`{ type = "...", value = "...", name = "..." }`, where `name` is optional.

| `type` | `value` |
| :--- | :--- |
| `key_combo` | Keys joined by `+`: `Ctrl+Shift+Tab`, `Super+Page_Up`, `F5` |
| `mouse_button` | `BTN_LEFT`, `BTN_RIGHT`, `BTN_MIDDLE`, `BTN_SIDE`, `BTN_EXTRA`, `BTN_FORWARD`, `BTN_BACK`, `BTN_TASK`, `BTN_0` |
| `media` | `VolumeUp`, `VolumeDown`, `Mute`, `PlayPause`, `NextTrack`, `PreviousTrack` |
| `command` | Command run by `sh` with your privileges |
| `passthrough` | Original behaviour |
| `disabled` | No effect |

### `[[presets]]` (optional)

```toml
[[presets]]
id = "browser"
label = { it = "Navigazione Web", en = "Web browsing" }
[presets.actions]
back = { type = "key_combo", value = "Alt+Left" }
```

Controls that are not listed use their own `action`. The id `default` is reserved.

# File dei dispositivi

*Read this in [English](DEVICES.md).*

Ogni mouse supportato da MouseDeck è descritto da un file `.toml`. Per
aggiungerne uno, o modificarne uno esistente, basta un editor di testo: non
serve ricompilare né riavviare. Le modifiche vengono rilette da sole, entro un
paio di secondi, al primo movimento del mouse.

| Cartella | Contenuto |
| :--- | :--- |
| `~/.config/mousedeck/devices/*.toml` | **I tuoi file.** Vengono letti solo quelli direttamente qui dentro. |
| `~/.config/mousedeck/devices/builtin/` | Copie delle definizioni incluse, come esempi. Non vengono lette e sono riscritte a ogni avvio: non modificarle qui. |
| `devices/` | Le definizioni incluse, nel codice sorgente. |

La cartella si apre anche da *Impostazioni → File dei dispositivi*.

## Modificare un mouse già supportato

1. Copia il file da `builtin/` alla cartella superiore, ad esempio
   `cp builtin/logitech_mx_master_3.toml .`
2. Modifica la copia lasciando invariato `id`: un tuo file con lo stesso `id`
   sostituisce la definizione inclusa. Eliminandolo torna l'originale.

Le azioni scelte dall'interfaccia (salvate in `config.json`) hanno la
precedenza su quelle del file. Per tornare a quelle del file, applica il preset
**Predefinito (dal file)**.

## Aggiungere un mouse nuovo

Esempio completo e funzionante:

```toml
id = "acme_mouse"            # solo a-z, 0-9 e _
name = "Acme Mouse"

[match]
vendor = "1234"
products = ["abcd"]
names = ["Acme Mouse"]

[[controls]]
id = "back"
name = "Indietro"
buttons = ["BTN_SIDE"]
action = { type = "key_combo", value = "Alt+Left", name = "Pagina precedente" }
```

1. Trova nome e ID in `/proc/bus/input/devices` (righe `N: Name=` e `I: Vendor= Product=`).
   Via Bluetooth gli ID possono essere `0000`: in quel caso usa `names`.
2. Scopri il codice di ogni pulsante con `sudo evtest`.
3. Salva il file e controllalo con `mousedeck --check-devices`. Gli errori
   compaiono anche nell'interfaccia; un file errato viene ignorato.
4. In *Impostazioni → Permessi* premi **Aggiorna** (o **Configura**) per
   autorizzare l'accesso al nuovo mouse. Serve solo quando cambia la sezione `[match]`.
5. Seleziona il mouse nella schermata *Panoramica*.

## Riferimento

### Intestazione

| Campo | Obbligatorio | Significato |
| :--- | :---: | :--- |
| `id` | sì | Identificativo unico |
| `name` | sì | Nome mostrato |
| `diagram` | no | Disegno: `generic` (predefinito), `mx_anywhere_2s`, `mx_anywhere_3`, `mx_master`, `g502`, `sculpt` |
| `image` | no | Una tua immagine PNG, JPEG o SVG al posto del disegno, nella stessa cartella del file. Proporzioni ideali 240×310, senza bordi vuoti; poi adatta `position` dei controlli |

I testi (`name` di controlli e azioni, `description`, `label`...) possono essere una
stringa oppure tradotti: `{ it = "Avanti", en = "Forward" }`.

### `[match]`: come riconoscere il mouse

| Campo | Significato |
| :--- | :--- |
| `vendor` | ID del produttore, 4 cifre esadecimali |
| `products` | Elenco di ID prodotto, uno per tipo di connessione |
| `names` | Parti del nome del dispositivo. Scrivile con le stesse maiuscole: servono anche alle regole udev |
| `node` | `mouse` (predefinito) o `keyboard`, se i pulsanti arrivano dal nodo tastiera del mouse. Viene intercettato un solo nodo |
| `swallow_other_keys` | `true` per scartare i tasti del nodo non assegnati a nessun controllo |

Serve almeno un elemento in `products` o in `names`.

### `[info]` e `[groups]` (facoltativi)

`[info]` contiene i testi della Panoramica: `sensor`, `switches`, `connection`,
`battery`. `[groups]` definisce i titoli con cui raggruppare i controlli:
`thumb = "Tasti del pollice"`.

### `[[controls]]`: un blocco per ogni pulsante o gesto

| Campo | Significato |
| :--- | :--- |
| `id`, `name` | Obbligatori |
| `description`, `group` | Facoltativi. `group` deve esistere in `[groups]` |
| `icon` | `arrow-left`, `arrow-right`, `arrow-up`, `arrow-down`, `mouse`, `crosshair`, `sliders`, `sparkles` |
| `position` | Punto sul disegno del mouse: `{ x = 0-240, y = 0-310 }` |
| `action` | Azione iniziale. Se manca, il pulsante mantiene il suo comportamento |

e **uno solo** tra:

| Campo | Evento |
| :--- | :--- |
| `buttons = ["BTN_SIDE"]` | Pressione di uno dei tasti elencati (nome evdev o codice numerico) |
| `horizontal_wheel = "left"` | Scatto della rotella orizzontale, `left` o `right` |
| `chord = ["KEY_LEFTMETA", "KEY_TAB"]` | Combinazione inviata dal mouse: modificatori, poi il tasto finale |
| `tap = "KEY_LEFTMETA"` | Un modificatore premuto e rilasciato da solo |

Click sinistro e destro non sono rimappabili, per non perdere il controllo del mouse.

### Azioni

`{ type = "...", value = "...", name = "..." }`, con `name` facoltativo.

| `type` | `value` |
| :--- | :--- |
| `key_combo` | Tasti uniti da `+`: `Ctrl+Shift+Tab`, `Super+Page_Up`, `F5` |
| `mouse_button` | `BTN_LEFT`, `BTN_RIGHT`, `BTN_MIDDLE`, `BTN_SIDE`, `BTN_EXTRA`, `BTN_FORWARD`, `BTN_BACK`, `BTN_TASK`, `BTN_0` |
| `media` | `VolumeUp`, `VolumeDown`, `Mute`, `PlayPause`, `NextTrack`, `PreviousTrack` |
| `command` | Comando eseguito da `sh` con i tuoi privilegi |
| `passthrough` | Comportamento originale |
| `disabled` | Nessun effetto |

### `[[presets]]` (facoltativi)

```toml
[[presets]]
id = "browser"
label = { it = "Navigazione Web", en = "Web browsing" }
[presets.actions]
back = { type = "key_combo", value = "Alt+Left" }
```

I controlli non elencati usano la loro `action`. L'id `default` è riservato.

# MeshCore for Flipper One

A [MeshCore](https://github.com/meshcore-dev/MeshCore) companion app for the Flipper One, running against the **Flipper One LoRa Module** (`flipperone-lora`). It is a separate flipctl app (Rust, `flipctl-slint`) for channels, contacts, direct messages, repeater management and node settings.

In `meshcore` mode the module's second core runs MeshCore's `companion_radio` firmware, which handles the radio, routing, encryption and the contacts/channels/keys store. The app is its USB companion: it sends commands and displays what the node reports.

```
Flipper One: this app --USB CDC "Mesh Console" (if04)--> LoRa module: MeshCore node --LoRa-->
                       --USB CDC "CLI" (if02)----------> module CLI: `mode meshcore`
```

## Features

- **Modem**: finds the LoRa module on USB and selects `meshcore` mode at startup. It then leaves the module alone; if another app switches the mode, the first row reports it and Ok switches back.
- **Channels**: unread counts; open, mark read, info (type and PSK), clear, delete; add hashtag (`#name`, SHA-256 key), create private (random key), join private by key, join Public.
- **Contacts**: filter (all, favourites, users, repeaters, room servers) and sort (recently heard, latest message, A-Z); chat, favourite, share by zero-hop advert, forget path, info (path, key, position), remove. Nodes heard while auto-add is off appear under Discovered Contacts.
- **Messages**: every script supported by GNU Unifont (panel font for Latin/Cyrillic, Unifont for the rest, including CJK, emoji, Arabic joining, Hebrew/Arabic right-to-left and combining marks). Direct messages show ACK/round-trip status and retry like meshcore-open (four path tries, then flood). History is kept per node in `~/.local/share/meshcore-companion/<key>.json`.
- **Repeaters and room servers**: login (password not stored), status (battery, uptime, noise floor, RSSI/SNR, counters, airtime), neighbours and CLI; a stock repeater answers even status only after login.
- **Settings**: device info, node name, radio (49 presets including Russian regions, or manual frequency/bandwidth/SF/CR/TX power), radio stats, location, privacy (position in adverts, multi-ACKs, telemetry permissions), auto-add by type with hop limit, time sync and reboot.
- **Companion CLI**: the node's command line with a list of available commands and their descriptions.

TX power is capped at 14 dBm in Radio Settings (presets included) and in the Companion CLI `set tx`.

## Keys

| Key | Does |
| --- | --- |
| Up / Down | move in a menu, scroll a page |
| Left / Right | change a value in a row with arrows |
| Ok | open or act on the row |
| Menu (second soft key) | selected channel/contact menu or conversation menu |
| Cmds (fourth soft key) | command list in Companion CLI / repeater CLI |
| Write (last soft key) | type a message (flipctl keyboard) |
| Back | one page back; from the home menu, background the app while it keeps running |
| Close (first soft key) | close the app |

## Building

On the Flipper One (aarch64), with `cargo`, `python3` and `curl`:

```sh
git submodule update --init flipper_apps/meshcore_companion/vendor/flipctl-slint
cd flipper_apps/meshcore_companion
./scripts/build.sh --install
```

The script fetches pinned AppImage tools (`tools.lock`) and GNU Unifont 17.0.05 (packed into `../common/radio_panel/assets/unifont.bin`). `--install` writes the AppImage to `~/Apps/Radio Module`; close MeshCore before reopening it. The first build compiles dependencies (about 20 minutes), later builds take about 3 minutes.

## Working on a PC

Except for the Slint pages, the app is plain Rust: protocol, model, USB/serial link and text layout.

```sh
python3 ../common/radio_panel/scripts/pack_unifont.py   # once
cargo test --lib
cargo run --example console         # core app against a module on USB
```

`console` finds the module by USB IDs (or `MESHCORE_CLI`/`MESHCORE_MESH`), selects MeshCore mode and prints changes. Commands: `me`, `ch`, `co`, `st`, `stats`, `say <slot> <text>`, `to #channel <text>`, `join #channel`, `dm <name> <text>`, `adv [flood]`, `q`; `MESHCORE_SCRIPT="wait 8; me; q"` or `MESHCORE_SCRIPT_FILE` runs unattended.

Pages need the Flipper One Wayland stack; `cargo check --target x86_64-unknown-linux-gnu --bin meshcore-app` checks the Rust outside the Slint pages.

## Layout

```
src/
  main.rs      app entry (flipctl_app::main! on ui::Companion)
  link.rs      module discovery, startup mode switch, session thread, history file
  proto/       companion protocol frames, commands, replies and pushes
  model/       command queue, messages/retries, settings, channels, contacts, repeaters
  text.rs      message layout for the panel
  presets.rs   radio presets (from meshcore-open)
  ui/          pages, keys, soft keys and actions
ui/pages.slint framework pages plus embedded glyphs
scripts/       build.sh
examples/      console.rs
```

Shared USB/CLI helpers, font layout and Unifont glyphs are in [`../common/radio_panel`](../common/radio_panel).

## Protocol

Over USB each command is `<` + little-endian u16 length + payload; replies use `>` + length + payload. One command is in flight at a time; codes `0x80+` are unsolicited pushes (waiting message, advert, ACK, login result). Messages are fetched with `SYNC_NEXT_MESSAGE` on `MSG_WAITING` until `NO_MORE_MESSAGES`. The node encrypts and decrypts; the app only sees plain text.

References: `docs/companion_protocol.md`, `docs/companion_cli.md`, `docs/cli_commands.md` and `docs/stats_binary_frames.md` in `firmware/lib/meshcore`, and `examples/companion_radio/MyMesh.cpp` (`handleCmdFrame`). Menus follow [meshcore-open](https://github.com/zjs81/meshcore-open).

## Limitations

- Menu rows (contact/channel names) use the framework fonts: Latin and Cyrillic only; other characters show as `?`; the selected bold face has no Cyrillic. Conversations show every script.
- Right-to-left is simple reordering, not full bidi; Arabic shaping covers Arabic and Persian letters without ligatures other than lam-alef. Accented Latin letters come from Unifont and are larger.
- No "heard N repeats" for channel messages, no path trace, telemetry or ACL pages yet.

## Licences

The app is GPL-3.0-only. GNU Unifont is GPL-2.0-or-later with font embedding exception, or SIL OFL 1.1 (`../common/radio_panel/assets/UNIFONT-LICENSE.txt`). `flipctl-slint` is MIT.

# Meshtastic for Flipper One

A [Meshtastic](https://meshtastic.org) client app for the Flipper One, running against the **Flipper One LoRa Module** (`flipperone-lora`). It is a separate flipctl app (Rust, `flipctl-slint`) for channel and direct messages, nodes and traceroute, channels, and node settings/administration.

In `meshtastic` mode the module's second core runs headless Meshtastic firmware 2.7.26, which handles the radio, routing, encryption (channel keys and PKI for direct messages) and the node database. The app is its USB client over Meshtastic's stream API: protobuf `ToRadio`/`FromRadio` framed as `0x94 0xC3` + big-endian length.

```
Flipper One: this app --USB CDC "Mesh Console" (if04)--> LoRa module: Meshtastic node --LoRa-->
                       --USB CDC "CLI" (if02)----------> module CLI: `mode meshtastic`
```

## Features

Pages follow the official web client.

- **Modem**: finds the LoRa module on USB and selects `meshtastic` mode at startup, then leaves it alone so PTT Radio or MeshCore can take it; the first row reports a conflict and Ok switches back. After configuration it sets the node clock from the Flipper One because the module has no RTC.
- **Messages**: channels in slot order, then direct messages newest first; "New direct message" picks a node. Conversations support every script GNU Unifont has. Message status shows queued, repeated/delivered, or the web client's routing-error wording; replies and reactions are shown. History is kept per node in `~/.local/share/meshtastic-companion/<node>.json`.
- **Nodes**: filter (all, favourites, heard within 2 h, direct, has position) and sort (last heard, name, hops, SNR); per node: message, traceroute (result both ways with SNR per hop), request position, exchange user info (needed for direct messages on 2.7.26), favourite, ignore, details and remove.
- **Channels**: chat plus settings in the chat menu (Menu): name, key (default, random AES-128/256, none), position precision, MQTT uplink/downlink, PSK info, delete, add. Changes apply immediately without a reboot.
- **Settings**: device info, user names/unmessageable flag, LoRa (region, preset, hop limit, TX power, transmit, frequency slot, RX boosted gain, MQTT flags), device (role, rebroadcast mode, node info interval), position, power saving, security/debug log API, supported modules (telemetry; range test, store-and-forward and neighbour info are not built into the module), and administration (time sync, node info broadcast, reboot, node database reset keeping favourites, factory resets). Changes use `begin_edit_settings`/`commit_edit_settings`; the node restarts and the app reconnects.

TX power is offered at 1..14 dBm only; these modules are not run above 14 dBm, and Meshtastic's 0 means the region maximum.

## Keys

| Key | Does |
| --- | --- |
| Up / Down | move in a menu, scroll a page or conversation |
| Left / Right | change a value in a row with arrows |
| Ok | open or act on the row; in a conversation, write |
| Menu (second soft key) | conversation menu |
| Write / Save (last soft key) | type a message; save a settings page |
| Back | one page back; from the home menu, background the app while it keeps running |
| Close (first soft key) | close the app |

## Building

On the Flipper One (aarch64), with `cargo`, `python3` and `curl`:

```sh
git submodule update --init flipper_apps/meshtastic_companion/vendor/flipctl-slint \
    flipper_apps/meshtastic_companion/vendor/protobufs
cd flipper_apps/meshtastic_companion
./scripts/build.sh --install
```

The script fetches pinned AppImage tools (`tools.lock`) and the Unifont glyphs (`../common/radio_panel`), each by checksum. Protobufs are compiled in Rust (`protox`), so `protoc` is not needed. `--install` writes the AppImage to `~/Apps/Radio Module`; close Meshtastic before reopening it.

## Working on a PC

```sh
python3 ../common/radio_panel/scripts/pack_unifont.py   # once
cargo test --lib
cargo run --example probe       # node configuration dump
cargo run --example console     # core app against a module on USB
```

`console` selects Meshtastic mode and prints changes. Commands: `me`, `nodes`, `ch`, `cfg`, `say <slot> <text>`, `dm <name or !hex> <text>`, `info <name or !hex>` (exchange user info), `forget <name or !hex>`, `trace <name or !hex>`, `traces`, `q`; `MESHTASTIC_SCRIPT="wait 10; nodes; q"` or `MESHTASTIC_SCRIPT_FILE` runs unattended.

## Layout

```
src/
  main.rs      app entry (flipctl_app::main! on ui::Companion)
  link.rs      module discovery, startup mode switch, session thread (wake, want_config,
               heartbeat, disconnect), history file
  proto/       generated protobufs and stream framing
  model/       node/nodes/channels/config, messages and delivery, admin transactions
  text.rs      message layout for the panel
  ui/          pages and app glue
ui/pages.slint framework pages plus embedded glyphs
vendor/        flipctl-slint and meshtastic/protobufs
scripts/       build.sh
examples/      probe.rs and console.rs
```

## Protocol

The reference is the node firmware (`firmware/lib/meshtastic/src/mesh/PhoneAPI.cpp`, `modules/AdminModule.cpp`) with the protobufs under `vendor/protobufs`; the official [web client](https://github.com/meshtastic/web) and [Android app](https://github.com/meshtastic/Meshtastic-Android) define UI wording and behavior. After `want_config_id` the node sends its info, metadata, channels, configuration, module configuration and node database, then echoes the id. It then pushes packets as heard; a heartbeat (nonce 0) returns queue status to detect a lost node. Messages use `MeshPacket` on `TEXT_MESSAGE_APP` with `want_ack`; delivery is the queue status plus routing ACK/NAK with our packet id as `request_id`. Admin messages go to our own node on `ADMIN_APP`.

## Limitations

- Menu rows (node/channel names) use the framework fonts (Latin and Cyrillic only); conversations show every script.
- Only modules needing no missing hardware are offered; MQTT and serial are omitted (the module has no network; the serial port belongs to the app).
- No remote administration, canned messages or ringtones, and no waypoints in chat.
- Direct messages to a node whose key is unknown fail on firmware 2.7.26 ("Recipient key unavailable"): exchange user info first. Nodes that changed keys may not be trusted by old peers until removed from their node database.
- A node without the traceroute module answers "not supported"; the app adds the last-hop SNR back itself.

## Licences

The app is GPL-3.0-only. The Meshtastic protobufs are GPL-3.0 (`vendor/protobufs`). GNU Unifont is GPL-2.0-or-later with font embedding exception, or SIL OFL 1.1 (`../common/radio_panel/assets/UNIFONT-LICENSE.txt`). `flipctl-slint` is MIT.

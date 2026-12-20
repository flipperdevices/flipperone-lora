# Meshtastic for Flipper One

A [Meshtastic](https://meshtastic.org) client app for the Flipper One: messages on channels
and to nodes, the node list with traceroute and position requests, channels, and the node's
settings and administration, on the panel and its keys. It is a separate flipctl app (Rust,
on the `flipctl-slint` framework), next to MeshCore and PTT Radio in `~/Apps/Radio Module`.

The mesh itself runs on the Flipper LoRa radio modem: in `meshtastic` mode the modem's
second core runs the Meshtastic firmware (2.7.26), which does the radio, routing,
encryption (channel keys and PKI for direct messages) and keeps the node database. The app
is its client, as the phone and web apps are, over USB: Meshtastic's stream API, protobuf
`ToRadio` / `FromRadio` messages framed as `0x94 0xC3` + a big-endian length.

```
Flipper One: this app  --USB CDC "Mesh Console" (if04)-->  radio modem: Meshtastic node  --LoRa-->
                       --USB CDC "CLI" (if02)----------->  modem CLI: `mode meshtastic`
```

## What it does

Pages follow the official web client.

- **Modem**: finds the radio modem on USB and puts it into Meshtastic mode as the app
  starts; after that it leaves it alone, so PTT Radio or MeshCore can take it, and the first
  row says so (Ok switches back). After the configuration it sets the node's clock from the
  Flipper One's, since the modem has no clock of its own.
- **Messages**: the channels in slot order, then direct messages, newest first; "New
  direct message" picks a node. Conversations are drawn in every script GNU Unifont has
  (see `../common/radio_panel`). Status after each message of ours: `…` queued, `√` heard
  repeated (a channel) or delivered (a direct message), `× reason` with the web client's
  wording of the routing error. Replies and reactions show as such. History is kept per
  node in `~/.local/share/meshtastic-companion/<node>.json`.
- **Nodes**: filter (all, favourites, heard within 2 h, direct, with a position) and sort
  (last heard, name, hops, SNR); per node: message, traceroute (and its result, both ways
  with SNR per hop), request position, exchange user info (how two nodes learn each other's
  keys, which direct messages need on 2.7.26), favourite, ignore, details (role, hardware,
  battery, utilisation, position and distance), remove.
- **Channels**: a channel opens its chat; its settings are in the chat's menu (Menu): name,
  key (default, a new random AES-128 or AES-256 key, or none), position sharing precision,
  MQTT uplink and downlink, info with the PSK, delete; and add. A channel change applies at
  once, without a reboot.
- **Settings**: device info (firmware, region, preset, the node's counters, public key);
  user (long and short name, unmessageable); LoRa (region, preset, hop limit, TX power,
  transmit, frequency slot, RX boosted gain, MQTT flags); device (role, rebroadcast mode,
  node info interval); position (broadcast interval, smart position, GPS, fixed latitude and
  longitude); power saving; security (debug log API); modules (device telemetry: the
  modem's build leaves out range test, store and forward and neighbour info, and the app
  does not offer them); administration (time sync, node info broadcast,
  reboot, node database reset keeping favourites, factory resets). Settings are saved the
  way the web client saves them, in a `begin_edit_settings` / `commit_edit_settings`
  transaction, after which the node restarts and the app reconnects by itself.

TX power is offered from 1 to 14 dBm only: these modules are not run above 14 dBm, and
Meshtastic's 0 means the region's maximum.

## Keys

| Key | Does |
|---|---|
| Up / Down | move in a menu, scroll a page or a conversation |
| Left / Right | change a value in a row with arrows |
| Ok | open or act on the row; in a conversation, write |
| Menu (second soft key) | a conversation's menu |
| Write / Save (last soft key) | type a message; save a settings page |
| Back | one page back; on the home menu, the app goes to the background and keeps running |
| Close (first soft key) | close the app |

## Building on the Flipper One

```sh
git submodule update --init flipper_apps/meshtastic_companion/vendor/flipctl-slint \
    flipper_apps/meshtastic_companion/vendor/protobufs
cd flipper_apps/meshtastic_companion
./scripts/build.sh --install
```

The device needs `cargo`, `python3` and `curl`; the script fetches the AppImage tools by the
framework's `tools.lock` and the Unifont glyphs (`../common/radio_panel`), each by checksum.
The protobufs are compiled in Rust (`protox`), so no `protoc` is needed. The mesh apps share
one target directory, `flipper_apps/target/native`: once one of them has been built, the
other builds in a few minutes.

## Working on a PC

```sh
python3 ../common/radio_panel/scripts/pack_unifont.py   # once: the Unifont glyphs
cargo test --lib
cargo run --example probe       # the node's whole configuration, as it sends it
cargo run --example console     # the app's core against a modem on USB
```

`console` switches the modem to Meshtastic mode and prints what changes; commands: `me`,
`nodes`, `ch`, `cfg`, `say <slot> <text>`, `dm <name or !hex> <text>`, `info <name or !hex>`
(exchange user info), `forget <name or !hex>` (remove from the node database), `trace <name or !hex>`, `traces`, `q`.
`MESHTASTIC_SCRIPT="wait 10; nodes; q"` or `MESHTASTIC_SCRIPT_FILE` runs them unattended.

## Layout

```
src/
  main.rs      the app: flipctl_app::main! on ui::Companion
  link.rs      the modem: finding it, mode switch at start, the session thread (wake,
               want_config, heartbeat every 30 s, silence = gone), history file
  proto/       the protobufs (generated from vendor/protobufs) and the stream framing
  model/       what the app knows: node, nodes, channels, config; messages and their
               delivery; node actions; admin messages and settings transactions
  text.rs      Meshtastic's messages as panel lines
  ui/          the pages: home, messages, chat, nodes, channels, settings, modules, and the
               app glue (keys, soft keys, actions)
ui/pages.slint the framework's pages plus the glyphs to embed
               (../common/radio_panel/scripts/gen_glyphs.py)
vendor/        flipctl-slint, and meshtastic/protobufs at the firmware's version (v2.7.25)
scripts/       build.sh
examples/      probe.rs and console.rs, the core on a PC
```

## Protocol

The reference is the node firmware itself (`firmware/lib/meshtastic/src/mesh/PhoneAPI.cpp`
and `modules/AdminModule.cpp`) with the protobufs under `vendor/protobufs`; the official
[web client](https://github.com/meshtastic/web) and
[Android app](https://github.com/meshtastic/Meshtastic-Android) for what is offered and how
it is labelled. In short: after a `want_config_id` the node sends its own info, metadata,
channels, configuration, module configuration and node database, then echoes the id;
afterwards it pushes packets as it hears them. A heartbeat (nonce 0) is answered with the
queue status, which is how the app knows the node is still there. Messages go out as
`MeshPacket`s on `TEXT_MESSAGE_APP` with `want_ack`; the queue status, then a routing ACK or
NAK with our packet id as `request_id`, give their delivery. Admin messages go to our own
node on `ADMIN_APP`.

## Limits

- Menu rows (node and channel names) are drawn by the framework in the panel's fonts:
  Latin and Cyrillic only; conversations show every script.
- Only the modules that need no hardware the modem lacks are offered; MQTT, serial and
  the like are left out (the modem has no network, and the serial port is the app's).
- No remote administration, canned messages or ringtones, and no waypoints in chat.
- Direct messages to a node whose key is not known fail on firmware 2.7.26 ("Recipient key
  unavailable"): exchange user info first. A node that has made new keys (a new node, or one
  whose region was just set) is not believed by nodes that knew its old key until they
  remove it from their node database.
- A node without the traceroute module answers a traceroute "not supported"; the app adds
  the SNR of the last hop back itself, which the module would add.

## Licences

The app is GPL-3.0-only. The Meshtastic protobufs are GPL-3.0 (`vendor/protobufs`). GNU
Unifont is GPL-2.0-or-later with the font embedding exception, or SIL OFL 1.1
(`../common/radio_panel/assets/UNIFONT-LICENSE.txt`). The `flipctl-slint` framework is MIT.

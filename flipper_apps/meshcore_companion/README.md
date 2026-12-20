# MeshCore for Flipper One

A [MeshCore](https://github.com/meshcore-dev/MeshCore) companion app for the Flipper One:
channels, contacts, direct messages, repeater management and the node's settings, on the
panel and its keys. It is a separate flipctl app (Rust, on the `flipctl-slint` framework), next
to PTT Radio in `~/Apps/Radio Module`.

The mesh itself runs on the Flipper LoRa radio modem: in `meshcore` mode the modem's second
core runs MeshCore's `companion_radio` firmware, which does the radio, the routing, the
encryption and keeps the contacts, channels and keys. The app is its companion, as a phone
app is over Bluetooth, but over USB: it sends the node commands and shows what the node says.

```
Flipper One: this app  --USB CDC "Mesh Console" (if04)-->  radio modem: MeshCore node  --LoRa-->
                       --USB CDC "CLI" (if02)----------->  modem CLI: `mode meshcore`
```

## What it does

- **Modem**: finds the radio modem on USB and puts it into MeshCore mode as the app starts.
  After that it leaves the modem alone: if another app (PTT Radio) switches it to another
  mode, MeshCore says so on its first row and switches back only when asked (Ok there).
- **Channels**: list with unread counts; open, mark read, info (type and PSK), clear, delete;
  add a hashtag channel (`#name`, key = SHA-256 of the name), create a private one (random
  key), join a private one by its key, join Public.
- **Contacts**: filter (all, favourites, users, repeaters, room servers) and sort (heard
  recently, latest messages, A-Z); per contact: chat, favourite, share by zero-hop advert,
  forget path, info (path by hops, key, position), remove. Nodes heard while auto-add is off
  are under Discovered Contacts.
- **Messages**: conversations drawn in every script GNU Unifont has: the panel's own font
  for Latin and Cyrillic, Unifont for the rest, CJK and emoji included, with Arabic letters
  joined, Hebrew and Arabic right to left and combining marks (Devanagari, Thai) over their
  letters. Direct messages show their ACK and round trip and are retried as meshcore-open
  does: four tries along the path, then one flood. History is kept per node in
  `~/.local/share/meshcore-companion/<key>.json`.
- **Repeaters and room servers**: login (the password is not stored), status (battery,
  uptime, noise floor, RSSI/SNR, packet counters, airtime), neighbours, CLI.
- **Settings**, laid out after meshcore-open: device info, node name, radio (49 presets
  including the Russian regions, or frequency, bandwidth, SF, CR and TX power by hand), radio
  stats, location, privacy (position in adverts, multi-ACKs, telemetry permissions), contact
  auto-add by type with a hop limit, time sync, reboot.
- **Companion CLI**: the node's own command line, with a list of its commands and what each
  does.
- **Repeaters**: status, neighbours, login, and the command line of a repeater one is logged
  in to as admin, with the list of a stock repeater's commands. A stock repeater answers
  even its status only after a login.

TX power is capped at 14 dBm, both in Radio Settings (presets included) and for `set tx` in
the Companion CLI.

## Keys

| Key | Does |
|---|---|
| Up / Down | move in a menu, scroll a page |
| Left / Right | change a value in a row with arrows |
| Ok | open or act on the row |
| Menu (second soft key) | the selected channel's or contact's menu, a conversation's menu |
| Cmds (fourth soft key) | in the Companion CLI and a repeater's command line, the list of commands |
| Write (last soft key) | type a message (flipctl's keyboard) |
| Back | one page back; on the home menu, the app goes to the background and keeps running |
| Close (first soft key) | close the app |

## Building on the Flipper One

```sh
git submodule update --init flipper_apps/meshcore_companion/vendor/flipctl-slint
cd flipper_apps/meshcore_companion
./scripts/build.sh --install
```

The device needs `cargo`, `python3` and `curl`. The script fetches what is not in git, each by
a pinned version and checksum: the AppImage tools by the framework's
`tools/appimage/tools.lock`, and GNU Unifont 17.0.05, which
`../common/radio_panel/scripts/pack_unifont.py` packs into that crate's `assets/unifont.bin`. The first build compiles the dependencies, about 20 minutes; after
that a change builds in about 3. `--install` puts the AppImage into `~/Apps/Radio Module`;
a running copy keeps its old file, so close MeshCore (Close) and open it again.

## Working on a PC

Everything but the pages is plain Rust and builds on any machine: the protocol, the model,
the link to the modem (through the `serialport` crate off Linux) and the text layout.

```sh
python3 ../common/radio_panel/scripts/pack_unifont.py   # once: the Unifont glyphs
cargo test --lib
cargo run --example console         # the app's core against a modem on USB
```

`console` finds the modem by its USB IDs (or `MESHCORE_CLI` / `MESHCORE_MESH` name the
ports), switches it to MeshCore mode and prints what changes. Commands: `me`, `ch`, `co`, `st`,
`stats`, `say <slot> <text>`, `to #channel <text>`, `join #channel`, `dm <name> <text>`,
`adv [flood]`, `q`; `MESHCORE_SCRIPT="wait 8; me; q"` or `MESHCORE_SCRIPT_FILE` (one command
a line) runs them unattended.

The pages need the Flipper One's Wayland stack, but their Rust can be checked from a PC with
`cargo check --target x86_64-unknown-linux-gnu --bin meshcore-app` (the slint pages
themselves fail there; errors in `src/` still show).

## Layout

```
src/
  main.rs      the app: flipctl_app::main! on ui::Companion
  link.rs      the modem: finding it, mode switch at start, the session thread, history file
  proto/       the companion protocol: frames, commands, replies and pushes
  model/       what the app knows and asks: the command queue (one in flight), replies,
               messages and retries, settings, channels, contacts, repeaters
  text.rs      MeshCore's messages as panel lines
  presets.rs   radio presets (from meshcore-open)
  ui/          the pages: home, channels, contacts, repeater, chat, settings, cli, and the
               app glue (keys, soft keys, actions)
ui/pages.slint the framework's pages plus the glyphs to embed
               (../common/radio_panel/scripts/gen_glyphs.py)
scripts/       build.sh
examples/      console.rs, the core on a PC
```

The parts the mesh apps share are in [`../common/radio_panel`](../common/radio_panel): the
modem's USB ports and CLI (termios on the Flipper One, serialport elsewhere), the panel's
font widths, wrapping, the mixed-font layout with Arabic and right-to-left, and the Unifont
glyphs.

## Protocol

The node speaks MeshCore's companion protocol. Over USB a command is `<`, a little-endian
u16 length and the payload; the node answers `>`, a length and the payload. One command is
in flight at a time, so every reply is matched to its request; codes `0x80` and up are pushes
the node sends by itself (a message waiting, a new advert, an ACK, a login result). Messages
are not pushed: on `MSG_WAITING` the app asks with `SYNC_NEXT_MESSAGE` until `NO_MORE_MESSAGES`.
The node encrypts and decrypts; the app only sees plain text.

References: `docs/companion_protocol.md`, `docs/companion_cli.md`, `docs/cli_commands.md` and
`docs/stats_binary_frames.md` in the MeshCore sources (`firmware/lib/meshcore`), and above
all the command handler `examples/companion_radio/MyMesh.cpp` (`handleCmdFrame`), which the
formats here were checked against. The menus follow
[meshcore-open](https://github.com/zjs81/meshcore-open).

## Limits

- Menu rows (contact and channel names) are drawn by the framework in the panel's fonts:
  Latin and Cyrillic only, other characters show as `?`; the selected row's bold face has
  no Cyrillic at all. Conversations show every script.
- Right to left is a simple reordering, not the full bidi algorithm; Arabic shaping covers
  Arabic and the Persian letters, without ligatures other than lam-alef.
- Accented Latin letters come from Unifont and are larger than the panel's font.
- No "heard N repeats" for channel messages, no path trace, telemetry or ACL pages yet.

## Licences

The app is GPL-3.0-only. GNU Unifont is GPL-2.0-or-later with the font embedding exception,
or SIL OFL 1.1 (`../common/radio_panel/assets/UNIFONT-LICENSE.txt`, also copied into the
AppImage). The
`flipctl-slint` framework is MIT.

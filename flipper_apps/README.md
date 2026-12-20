# Application examples

Each application lives in its own sub-folder. All of them talk to the
firmware over the RPC USB CDC interface using the protobuf protocol
described in `protobuf/radio_modem.proto`.

## Common library

`common/radiomodem/` is a small shared Python package:

- `framing.py` - stream framing (COBS + CRC-16/CCITT-FALSE), mirrors `firmware/lib/framing`
- `transport.py` - serial transport with port autodetection
- `client.py` - `RadioModemClient`, request/response RPC with async events
- `generated/radio_modem_pb2.py` - generated protobuf bindings

Add `flipper_apps/common` to `PYTHONPATH` (or `sys.path`) to use it; the
applications below do that for you on import.

## Requirements

```sh
pip install protobuf pyserial            # radio_sniffer, and the RPC test suite
```

## Applications

- [radio_sniffer/](radio_sniffer/) - listen to all packets on a channel
- [ptt_radio/](ptt_radio/) - PTT radio, in Rust: `radiomodem` (the RPC client),
  `pttradio-core` (modes, codecs, the link), a terminal panel and a Flipper One
  panel app. No Python dependencies; see its own README.
- [meshcore_companion/](meshcore_companion/) - a MeshCore companion app for the
  Flipper One panel, with the modem in `meshcore` mode; see its own README.
- [meshtastic_companion/](meshtastic_companion/) - a Meshtastic client app for the
  Flipper One panel, with the modem in `meshtastic` mode; see its own README.

`common/radio_panel/` is the Rust the mesh apps share: the modem's USB ports and CLI,
text laid out for the panel in every script (GNU Unifont), and menu navigation (back
returns the cursor to the row a page was opened from).

`common/radio_apps/` is shared by the mesh apps and PTT Radio: which of them is running
(one uses the modem at a time; the others offer to close it with SIGTERM), and the
modem's mode through its CLI.

## Tests

```sh
python -m pytest ../firmware/tests/python      # RPC framing + client (fake device on a pty)
cd ptt_radio && cargo test --workspace         # the Rust crates, no hardware needed
cd ptt_radio/apps/pttradio && cargo test        # the panel app, headlessly
cd common/radio_panel && cargo test             # text layout, navigation
cd common/radio_apps && cargo test              # other radio apps, modem mode
cd meshcore_companion && cargo test             # the app's model, no hardware needed
cd meshtastic_companion && cargo test           # the app's model, no hardware needed
```

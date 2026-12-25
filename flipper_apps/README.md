# Flipper One applications

Apps and tools for the **Flipper One LoRa Module** (`flipperone-lora`).

## Primary panel apps

These run the module's main mesh protocols and talk to core 1 over the `Mesh Console` CDC interface; the mode is selected over the module CLI.

- [meshcore_companion/](meshcore_companion/) — MeshCore companion for the Flipper One panel: channels, contacts, messages, repeaters and settings.
- [meshtastic_companion/](meshtastic_companion/) — Meshtastic client for the Flipper One panel: messages, nodes, traceroute, channels and settings.

The panel apps use the module one at a time. Each sets its own mode when starting; if another radio app is running, it offers to close it, and if another app changes the mode, the affected app offers to switch it back.

## Raw-mode tools

These use the module's secondary direct radio interface and expect `raw` mode (PTT Radio switches the module to `raw` itself).

- [ptt_radio/](ptt_radio/) — PTT voice radio in Rust: `radiomodem` RPC client, `pttradio-core` modes/codecs/link, a terminal client and the Flipper One panel app.
- [radio_sniffer/](radio_sniffer/) — packet sniffer for LoRa and GFSK with metadata output.

## Shared libraries

- `common/radiomodem/` — Python framing (COBS + CRC-16/CCITT-FALSE), serial transport, `RadioModemClient` RPC and generated protobuf bindings for raw-mode tools.
- `common/radio_panel/` — Rust serial-port discovery, CLI mode control, panel text layout and GNU Unifont glyphs shared by the mesh apps.
- `common/radio_apps/` — Rust helpers shared by the mesh apps and PTT Radio: detecting other running radio apps and reading/switching the module mode via the CLI.

Add `flipper_apps/common` to `PYTHONPATH` (or `sys.path`) to use the Python package.

## Requirements and tests

```sh
pip install protobuf pyserial                    # radio_sniffer and host RPC tests
python -m pytest ../firmware/tests/python        # RPC framing + client (fake device on a pty)
cd ptt_radio && cargo test --workspace           # core, RPC client, terminal client
cd ptt_radio/apps/pttradio && cargo test         # panel app, headlessly
cd common/radio_panel && cargo test              # text layout, navigation
cd common/radio_apps && cargo test               # app coordination and modem mode
cd meshcore_companion && cargo test              # model, no hardware needed
cd meshtastic_companion && cargo test            # model, no hardware needed
```

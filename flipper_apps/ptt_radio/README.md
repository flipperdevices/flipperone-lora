# PTT Radio

Raw-mode voice radio for the **Flipper One LoRa Module** (`flipperone-lora`): voice over the SX1262 with Codec2/Opus, five modulation/codec presets, a packet protocol and link handling. This is a secondary raw-mode tool, not one of the module's primary mesh apps.

```
pttradio-tui ─┐
              ├──► pttradio-core ──► radiomodem ──► USB CDC / protobuf RPC
pttradio-app ─┘     (link, codecs, modes, packets)
 (Flipper panel)
```

`pttradio-tui` is the terminal client for a desk; `pttradio-app` is the Flipper One panel app built on `flipctl-slint`. Both use the RPC client and expect the module in `raw` mode; the panel app switches the module to `raw` on startup.

## Layout

```
crates/
  radiomodem/     RPC client: framing, transport, port discovery, protobuf
  pttradio-core/  modes, codecs, packets, resampling, DSP, link and threads
  pttradio-tui/   terminal client (ratatui)
apps/pttradio/    Flipper One panel app (Slint), its own workspace
ci/               cross-build image (flipctl's cross image + protoc/cmake)
scripts/          build and two-board RF checks
vendor/           flipctl-slint and Codec2 submodules
config.json       mode table and radio defaults
```

## Terminal client

```sh
cargo build --release

./target/release/pttradio-tui --modes        # mode table
./target/release/pttradio-tui --list-ports   # LoRa module ports
./target/release/pttradio-tui                # panel on the first board found
./target/release/pttradio-tui --port /dev/ttyACM0 --mode high --record /tmp/rx.wav
```

Keys: `1`–`5` mode, `space` PTT, `d` DSP, `a` abort transmission, `r` reset stats, `+`/`-` frequency (25 kHz), `[`/`]` power, `q` quit. Audio is selected with `--audio auto|alsa|pulse|playback|null`; `null` feeds a tone and discards playback, so the panel works without a sound card.

## Flipper One panel app

`apps/pttradio` draws a 144×256 portrait page through `flipctl-app` widgets. Up/Down select a row, Left/Right change it, Ok opens a list or advances, Back returns or backgrounds the app, Escape closes it. A page with no radio behind it shows the reason and retries every two seconds; the dialog also reports another radio app or mesh mode holding the module, and Ok switches it back.

- **Radio page**: frequency block (modulation, codec, level graph), RSSI/SNR meters, and rows for Frequency, Volume, Power and Preset (mode); the corner shows the Setup key.
- **Setup page**: Audio DSP, Audio in/out device pickers, and link diagnostics (frequency error, RX errors, airtime, queue, jitter, underruns, USB counters).
- Frequency/power stay within the TX window reported in `DeviceInfo`; audio backend changes keep the radio and mode running.
- The panel's **PTT button** toggles transmit on press (keyed / not keyed).

`config.json` remains read-only and supplies defaults; user changes (frequency, power, volume, preset, DSP, audio devices) are written to `settings.json` beside it (`$APPDIR`, else `$HOME/.config/pttradio/`, overridden by `$PTTRADIO_SETTINGS`). A missing or broken file falls back to defaults.

## Building

The app is built and bundled on the host (needs Docker) or cross-compiled for the Flipper One:

```sh
git submodule update --init --recursive

./scripts/build.sh              # target/appimage/pttradio-aarch64.fap.AppImage
./scripts/build.sh --install    # install to ~/Apps/Radio Module
```

The build uses the framework images `ci/cross.Dockerfile` and `ci/bundle.Dockerfile`; this app's `ci/cross.Dockerfile` adds `protoc` and `cmake` for the protobuf build script and Codec2. The bundle is staged by the framework's `tools/appimage/bundle.py` and `tools.lock`; Codec2 is built from `vendor/codec2` into the bundle's library path. `--install` puts the bundle in `~/Apps/Radio Module`; restart `flipctl` to pick up a new bundle.

The TUI needs no bundle:

```sh
cargo build --release -p pttradio-tui
```

## Framework, codecs and modes

`vendor/flipctl-slint` is pinned to the commit this app is built and tested against; bump it deliberately and rerun the tests.

`libcodec2` and `libopus` are loaded via `dlopen`: without a library the app still starts, but modes needing it do not run. A vendored Codec2 with the 450 bit/s mode is searched in `vendor/codec2/lib`, `../ptt_radio/vendor/codec2/lib` and beside the binary; `CODEC2_LIB=/path/to/libcodec2.so` overrides it. The bundle carries an aarch64 Codec2 with the 450 bit/s mode because most distribution builds omit it (so `Lowest` needs the bundled copy).

| # | Mode | Modulation | Codec | Packet | Payload | Airtime | Duty |
|---|------|------------|-------|--------|---------|---------|------|
| 1 | Lowest | LoRa SF9/62.5k CR4/6 | Codec2 450 (bit-packed) | 800 ms | 50 B | 756 ms | 94% |
| 2 | Low | LoRa SF7/62.5k CR4/8 | Codec2 1200 | 360 ms | 59 B | 336 ms | 93% |
| 3 | Medium | LoRa SF6/62.5k CR4/6 | Codec2 3200 | 320 ms | 133 B | 299 ms | 94% |
| 4 | High | GFSK 9.6k | Opus 6 kbit/s | 80 ms | 69 B | 67 ms | 83% |
| 5 | Highest | GFSK 19.2k | Opus 16 kbit/s | 100 ms | 210 B | 92 ms | 92% |

The table lives only in `config.json`; no mode is hard-coded.

## Hardware checks and tests

```sh
cargo test --workspace                        # core, RPC client, terminal client
cd apps/pttradio && cargo test                # panel layout/render tests
PTTRADIO_RENDER=1 cargo test                  # plus rendered PNGs in target/render

# two boards: all modes, TX/RX with recording
cargo build --release -p pttradio-core --example air_check
BIN=./target/release/examples/air_check ./scripts/air_matrix.sh /dev/ttyACM0 /dev/ttyACM2

# TUI on a live board; and receiving with level/pitch check
python3 scripts/tui_hw_check.py --port /dev/ttyACM0 --audio null
python3 scripts/tui_rx_check.py --rx-port /dev/ttyACM2 --tx-port /dev/ttyACM0 --mode high
```

Both boards share the same VID:PID and product string, so port discovery reads the USB interface name (`Radio Modem RPC` / `Radio Modem CLI`) from sysfs instead of trusting `ttyACM*` order. With two boards attached pass the ports explicitly. The `radiomodem` crate compiles the shared `protobuf/radio_modem.proto`, keeping one schema for firmware, Python and Rust clients.

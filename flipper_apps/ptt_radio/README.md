# pttradio — a digital PTT radio in Rust

Host application for the Flipper One radio modem: voice over the SX1262, five codec and
modulation modes, the packet protocol and link behaviour the firmware speaks.

```
pttradio-tui ─┐
              ├──►  pttradio-core  ──►  radiomodem  ──►  USB CDC / protobuf RPC
pttradio-app ─┘     (link, codecs,
 (Flipper panel)     modes, packets)
```

Two shells over one core: `pttradio-tui` is the terminal client for a desk, `pttradio-app`
is the app for the Flipper One panel, built on `flipctl-slint`.

## Layout

```
crates/
  radiomodem/     the RPC client: framing, transport, port discovery, protobuf
  pttradio-core/  modes, codecs, packets, resampling, DSP, the link and its threads
  pttradio-tui/   the terminal client (ratatui)
apps/pttradio/     the panel app (Slint); a workspace of its own, laid out the way
                  flipctl-slint's own apps are
ci/               the cross image, the framework's with protoc and cmake added
scripts/          the build, and the two-board RF checks
vendor/           submodules: flipctl-slint, and Codec2's sources
config.json       the mode table, and the radio parameters a mode inherits
```

## The terminal client

```sh
cargo build --release

./target/release/pttradio-tui --modes        # the mode table
./target/release/pttradio-tui --list-ports   # the radio modem ports
./target/release/pttradio-tui                # the panel on the first board found
./target/release/pttradio-tui --port /dev/ttyACM0 --mode high --record /tmp/rx.wav
```

Panel keys: `1`–`5` mode, `space` PTT, `d` DSP, `a` abort the transmission, `r` reset the
statistics, `+`/`-` frequency (25 kHz steps), `[`/`]` power, `q` quit.

Audio is chosen with `--audio auto|alsa|pulse|playback|null`. `null` feeds a tone instead
of a microphone and discards playback, which is what makes the panel runnable without a
sound card.

## The Flipper One app

`apps/pttradio` is a panel app, not a desktop program: it draws 144x256 through
`flipctl-app`'s widgets and builds against the framework submodule beside it.

```sh
git submodule update --init --recursive
cd apps/pttradio && cargo build --release
```

Two pages, both walked the same way: `Up`/`Down` pick a row, `Left`/`Right` change the one
picked, `Ok` opens a list on a row that has one and steps forward on a row that has none.
`Back` goes up one level and, from the radio page, puts the app in the background with the
radio still running; `Escape` closes the app from any level.

A page with no radio behind it is blocked by the reason it has none, and the dialog stays:
there is nothing a key could do without one, and `Escape` is the way out. The page keeps
trying the modem every two seconds, so plugging it back in - or plugging it in after the app
was started - brings the page back on its own, on the settings it was showing.

| | Radio | Setup |
|---|---|---|
| top | the frequency block: outlined while there is signal, inverted while transmitting, the modulation left and the codec right, the number and the level graph inside | the title |
| middle | the two meters - `RSSI` always, `SNR` in LoRa only - each a label left, its reading right and a scale under them. Until a packet has arrived there is no reading: both say `-` and their scales are empty, because the snapshot's zero would otherwise draw as `0 dBm`, a real figure for a very strong signal | three setting rows: `Audio DSP`, `Audio in`, `Audio out` |
| below | four rows a thumb reaches for: `Frequency`, `Volume`, `Power`, `Preset` | a rule, then seven readings that diagnose a link |
| corner | the bracket and arrow naming the soft key that opens the setup page | none |

`Preset` is the mode: the modulation-and-codec pair is what a preset is on the analogue
handheld this page follows, and the mode table holds that pair, so there is no second list
to keep in step. `Power` is a row on the radio page rather than in the menu - it is the
setting a transmission is actually made with.

The frequency and power rows stay inside the window the device reports in `DeviceInfo`
(`freq_min_hz`..`freq_max_hz`, `power_min_dbm`..`power_max_dbm`): the firmware refuses a
configuration outside it, so the app neither offers nor sends one. A device that reports
none - an older firmware - leaves the chip's own range in place.

`Audio in` and `Audio out` list the host's devices: `pactl` sinks and sources when the
Pulse tools are installed, with monitors filtered out because a monitor is a loopback of
what is already playing, never a microphone; and `aplay -L` / `arecord -L` when they are
not, because that is the backend the app falls back to. The link's backend is swappable, so
a change costs the 20 ms block in flight and the radio, the mode and the queue are
untouched.

The **PTT key is the panel's own button**, not a soft key: the framework delivers only the
press, so the key is keyed / not-keyed - press to transmit, press again to stop.

### The page is laid out in Rust and drawn in Slint

`src/view.rs` works out the geometry and every string; `ui/app.slint` draws it. That split
is the framework's rule - *geometry and measurement in Rust, drawing in Slint* - and it is
what makes the layout testable: a test reads the same numbers the page draws, so a row that
overlaps its neighbour is an assertion rather than a screenshot someone has to squint at.

| file | what it holds |
|---|---|
| `main.rs` | the app struct, its rows, and the wiring |
| `model.rs` | the rows, the screens, and the numbers a key press moves by |
| `labels.rs` | what a row and a statistic print |
| `state.rs` | opening the radio, the tick, the level history |
| `actions.rs` | one method per row's value |
| `input.rs` | the keys |
| `session.rs` | the link, its threads, and the one radio behind them |
| `render.rs` | the Slint event loop, and one frame copied onto the page |
| `error_text.rs` | fitting a sentence into the dialog's box |
| `logging.rs` | the app's log file, which is its only channel on the device |
| `view/` | the page: `shapes.rs` (geometry), `layout.rs` (positions), `pages.rs` (the two screens), `level.rs` (the level line) |

The rotation is the renderer's. A portrait page has to end up on a landscape panel, and
`transform-rotation` in Slint does not do it: the software renderer reports
`supports_transformations() == false` and drops the property without a word. The rotation
is `SoftwareRenderer::set_rendering_rotation(Rotate270)` instead, applied to the whole
framebuffer after the page is drawn - glyphs and shapes turn together.

The page fits between the status strip flipctl paints (13 rows, `metric::STATUS_BAR_H`) and
the soft row, and no measurement is taken with a different face than the one that draws it:
Slint cannot measure a string it is about to draw, so `view.rs` measures and hands a width
over.

Check the drawing without a device:

```sh
cd apps/pttradio
cargo test                  # layout, palette, the turn
PTTRADIO_RENDER=1 cargo test  # plus PNGs in target/render
```

Bundling and installing is one script:

```sh
./scripts/build.sh                  # target/appimage/pttradio-aarch64.fap.AppImage
./scripts/build.sh --install        # ... and put it in the device's ~/Apps
```

A hosted app runs with its working directory set to an empty folder of flipctl's choosing,
so the bundle carries its own data: `scripts/build.sh` copies `config.json` in beside the
manifest, and the app looks for it in `$APPDIR` first, then
`$HOME/.config/pttradio/config.json`, then beside the binary. Dropping a `config.json` into
`$HOME/.config/pttradio/` on the device overrides the one in the bundle without rebuilding.

## What the app remembers

Every setting a person changes by hand - the frequency, the power, the volume, the preset,
the DSP toggle and the two audio devices - is written to `settings.json` as it is changed,
so a restart comes back on the link the person left. The file sits beside `config.json`
(`$APPDIR/settings.json` in a bundle, else `$HOME/.config/pttradio/settings.json`, and
`$PTTRADIO_SETTINGS` overrides both), and a missing or broken one is not an error: the app
starts on the image's defaults exactly as it did before there was anything to remember.

`config.json` stays read-only at runtime and remains the source of truth for a value nobody
has set. Both are plain JSON, so a frequency or a device can be changed by hand.

The bundle also carries an aarch64 build of Codec2 **with the 450 bit/s mode**, compiled
by `scripts/build.sh` from the `vendor/codec2` submodule (`drowe67/codec2-dev`, whose
`src/codec2.h` defines `CODEC2_MODE_450` as 10 - the mode this app asks for by number). The
distro's `libcodec2` does not build that mode, so without it `Lowest` cannot run. If no
codec is available at all the app picks the first mode the installed codecs can run
instead of failing.

## Building

The device is aarch64 Debian and the app takes ~20 minutes to build there against ~1
here, so it is cross-compiled. One script does the lot - the app, the two C libraries it
needs, and the bundle - and the bundling itself is the framework's own:

```sh
git submodule update --init --recursive

./scripts/build.sh              # target/appimage/pttradio-aarch64.fap.AppImage
./scripts/build.sh --install    # ... and put it in the device's ~/Apps
```

The host needs docker and nothing else: the cross build and the packing run in the
framework's own images (`ci/cross.Dockerfile` and `ci/bundle.Dockerfile`), and this app's
`ci/cross.Dockerfile` adds protoc and cmake on top of the cross image for the protobuf
build script and Codec2. No aarch64 toolchain or Rust target on the host.

A bundle copied into a running flipctl's `~/Apps` appears in `/apps.json` at once but not in
the list its launch endpoint uses until it rescans, so restart `flipctl` after `--install`.
`--install` puts it in `~/Apps/Radio Module`, which is the group the panel shows it under and
the first half of its key (`Radio Module-pttradio-aarch64`).

`scripts/build.sh` follows the framework's layout on purpose: `apps/pttradio` is the app,
its `app.toml` is the manifest, and the bundle is staged by the framework's
`tools/appimage/bundle.py` with the appimagetool and AppImage runtime pinned in its
`tools.lock`. Only the two things that are specific to this app are added: another
`cargo build` for it, and Codec2 built from the submodule into
`usr/lib/aarch64-linux-gnu`, which is the directory the bundle's `AppRun` puts on
`LD_LIBRARY_PATH`.

The terminal client needs no bundle:

```sh
cargo build --release -p pttradio-tui
./target/release/pttradio-tui
```

## The framework

`vendor/flipctl-slint` is a submodule of `flipperdevices/flipctl-slint`, pinned to `dev`:
the portrait page, the renderer's quarter turn and the narrow-page widgets this app draws
with were merged there from the `nm/portrait_ui` branch. The submodule's commit is the
version this app is built and tested against - bump it deliberately, and run the tests
after.

## Codecs

`libcodec2` and `libopus` are loaded through `dlopen`, which means:

* without the library the app still starts, and the modes that need it do not run;
* a vendored Codec2 **with the 450 bit/s mode** is looked for in `vendor/codec2/lib`,
  `../ptt_radio/vendor/codec2/lib` and beside the binary. Two builds are kept: `codec2/lib`
  for x86-64 (the TUI on a desk) and `codec2-aarch64/lib` for the device. Both come from
  `drowe67/codec2-dev`, whose `src/codec2.h` defines `CODEC2_MODE_450` as 10 - the mode this
  app asks for by number;
* `CODEC2_LIB=/path/to/libcodec2.so` names the library explicitly.

The system `libcodec2` in most distributions **does not carry** the 450 mode, so without
the vendored build `Lowest` will not start.

## Modes

| # | Mode | Modulation | Codec | Packet | Payload | Airtime | Duty |
|---|------|------------|-------|--------|---------|---------|------|
| 1 | Lowest | LoRa SF9/62.5k CR4/6 | Codec2 450 (bit-packed) | 800 ms | 50 B | 756 ms | 94% |
| 2 | Low | LoRa SF7/62.5k CR4/8 | Codec2 1200 | 360 ms | 59 B | 336 ms | 93% |
| 3 | Medium | LoRa SF6/62.5k CR4/6 | Codec2 3200 | 320 ms | 133 B | 299 ms | 94% |
| 4 | High | GFSK 9.6k | Opus 6 kbit/s | 80 ms | 69 B | 67 ms | 83% |
| 5 | Highest | GFSK 19.2k | Opus 16 kbit/s | 100 ms | 210 B | 92 ms | 92% |

The table lives only in `config.json`: the code reads and validates it, and no mode is
hard-coded.

## Hardware checks

```sh
# both boards: five modes, transmit and receive, recording on the receiver
cargo build --release -p pttradio-core --example air_check
BIN=./target/release/examples/air_check ./scripts/air_matrix.sh /dev/ttyACM0 /dev/ttyACM2

# the TUI on a live board: drawing, modes, PTT, DSP, counters
python3 scripts/tui_hw_check.py --port /dev/ttyACM0 --audio null

# the TUI receiving from the second board, checking level and pitch in the WAV
python3 scripts/tui_rx_check.py --rx-port /dev/ttyACM2 --tx-port /dev/ttyACM0 --mode high
```

Both boards report the same VID:PID and the same product string, so `discover_ports` reads
the USB interface name (`Radio Modem RPC` / `Radio Modem CLI`) from sysfs rather than
trusting `ttyACM*` enumeration order. With two boards attached, pass the port explicitly
(`--port`, `--rx-port`/`--tx-port`): discovery takes the first match.

The `radiomodem` crate compiles the shared `protobuf/radio_modem.proto` in its build
script, so there is one copy of the schema for the firmware, the Python client and the
Rust crates.

## Tests

```sh
cargo test --workspace                        # core, radio client, terminal client
cd apps/pttradio && cargo test                # the panel, headlessly
```

Covered: the mode table and `config.json` validation, the packing kinds, airtime, the
resampler, DSP, the WAV header, the jitter buffer, the panel layout and its rendered
pixels, and the RPC transport against a fake device on a pty.

## What was verified on a real Flipper One

Debian 13 on the RK3576, reached over its USB network link:

* cross-compiled `pttradio-tui` and `pttradio-app` both run there;
* `cargo test --workspace` passes **on the device**;
* the TUI, driven over a pty on the board: 16/16 checks, including the counters moving on a
  live transmission and the 24-row layout;
* all five modes transmit from the board's modem, `Lowest` included once Codec2 with the
  450 mode was built there;
* the panel app launches from the Apps menu and draws both pages.

Not verified there: receiving, because that board had a single modem attached, so the
decode-and-record path was only exercised on the two-board host setup.

On the two-board setup: five modes in both directions with zero packet loss; receiving in
the TUI with recording at −17 dBFS in `Highest` with the 1 kHz tone measured at 1 kHz; PTT,
mode switching, DSP and statistics reset from the panel; and the release drain (100 ms in
`Highest`, 943 ms in `Lowest`).

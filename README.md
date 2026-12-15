# FlipperOne Radio Modem

Firmware for an RP2350 + SX1262 radio modem device. The device is a
transparent USB <-> SX1262 bridge: radio payload data is transferred
as-is and the host controls the modulation parameters, frequency, TX
power, packet shape and raw registers.

The architecture follows the
[flipperone-debug-probe](https://github.com/flipperdevices/flipperone-debug-probe)
framework: pico-sdk + FreeRTOS behind the `furi_*` wrappers, service
threads in `applications/services`, HAL in `targets/*/furi_hal`, drivers
in `lib/drivers`.

## Features

- Three USB CDC interfaces:
  - **RPC port** - protobuf RPC for host interaction
  - **CLI port** - command line interface for debugging
  - **MeshCore Console** - MeshCore companion protocol console
- Optional MeshCore companion: unmodified MeshCore (`firmware/lib/meshcore`)
  runs on core 1 over a minimal Arduino compatibility layer; core 0 keeps USB,
  the SX1262 and the filesystem and serves core 1 through an IPC API. Enable
  and disable it from the CLI with `meshcore on` / `meshcore off`; while it is
  enabled direct modem, GPIO and RPC operations are unavailable
- Transparent radio bridge, payload data 1..255 bytes, as-is
- Full SX1262 control: LoRa (SF5-12, BW 7.8-500 kHz, CR 4/5-4/8, LDRO,
  sync word, CRC, IQ, implicit header) and GFSK (bit rate, deviation,
  Rx bandwidth, shaping, preamble detector, sync word, CRC
  type/seed/polynomial, whitening)
- Frequency, TX power, PA ramp, boosted Rx gain
- Board level hardware options are fixed per target in
  `targets/<target>/config/board_config.h` and are not part of the
  protocol: TCXO voltage/delay, regulator mode, DIO2 TX enable, the PA
  configuration (duty cycle / HP max, tuned for the full -9..+22 dBm range),
  the Tx/Rx fallback mode, the board's transmit window, its front-end gain
  and the receive filter bands. The transmit window is reported in
  `DeviceInfo`.
- RF test modes: unmodulated carrier and infinite preamble
- Raw register read/write access
- RX with metadata: RSSI, SNR, frequency error, CRC status
- TX queue (8 packets deep) with per-packet completion events
- Radio statistics: polled on demand (`GetStats`) and pushed periodically
  as `Event.stats` (1000 ms by default, adjustable or disabled with
  `SetStatsPeriod`)
- Channel level ("noise floor"): the modem samples RSSI-Inst while it listens
  and reports the mean of the last 64 samples in `RadioStats` - the background on
  a quiet channel, the carrier when a generator or a neighbour is on it. Nothing
  is filtered out, so a busy channel measures as readily as an empty one. A new
  configuration starts a fresh measurement. `radio noise` measures the level on
  the spot - a 32-sample window, listening for it when nobody else is - and
  prints it; `radio info` keeps showing the last reading
- Frequency hopping: configurable channel grid (freq min/max, channel
  count), hop sequence seed and packets per channel, ExpressLRS-style
  sequence, both ends derive it from the seed without a sync payload
- Hardware reset, sleep

## Hardware

RP2350 (RP2354 module) + SX1262, 1.8 V TCXO powered from DIO3. The chip drives
the TX enable itself over DIO2; the receive path belongs to the board: a power
line for the front-end, an LNA, and two band filters behind two select lines.

| Signal | GPIO |
| --- | --- |
| UART0 TX/RX, reserved for a future application | 0 / 1 |
| Debug console TX (PIO UART, 230400 8N1) | 17 |
| SX1262 NRST | 2 |
| SX1262 BUSY | 4 |
| SX1262 DIO1 | 5 |
| RX front-end enable (active high) | 6 |
| LNA enable (active low) | 7 |
| RX filter select A (low bit) / B (high bit) | 9 / 8 |
| SX1262 SCK / MOSI / MISO (SPI1) | 10 / 11 / 12 |
| SX1262 NSS | 13 |
| TX LED (active high) | 15 |

The filter select lines carry a two-bit code: `00` isolate, `01` 915 MHz,
`10` 868 MHz, `11` bypass. The code follows the carrier frequency - each filter
covers a band from `board_config.h` (25 MHz wide for now) and anything outside
both bands takes the bypass. The front-end carries both directions: its power
line is high while the chip transmits or receives, and the LNA, being a receive
amplifier, is pulled low (active low) only while it receives. `radio frontend` can drive both lines
by hand (`on`, `off`) or leave them to that path (`auto`, the default).

The transmit power a host asks for is the power at the antenna:
`BOARD_RADIO_FE_GAIN_DB` in `board_config.h` says what the front-end between the
chip and the connector does with it, and the chip is set to `requested - gain`
(0 dB on the current boards, where the PA drives the connector directly).

## Architecture

```
firmware/
  applications/services/
    usb/           USB device task (TinyUSB)
    rpc/           protobuf RPC service, CDC 0
      rpc.c          CDC transport, framing, event forwarding
      rpc_handlers.c request handlers, periodic statistics push
      rpc_codec.c    protobuf <-> driver structure conversion
    cli/           CLI shell service, CDC 1
    meshcore/      MeshCore companion: core 1 bootstrap, IPC mailbox and rings,
                   core 0 FS/radio side, minimal Arduino shim
    radio/         radio service: owns the SX1262, state machine, events
      radio.c        service thread, command dispatch, interrupt entry
      radio_tx.c     Tx queue and transmission results
      radio_rx.c     reception and received packets
      radio_fhss.c   the hop engine
      radio_frontend.c receive front-end: power, LNA, band filters
      radio_config.c board defaults, board limits, power mapping
      radio_bus.c    SPI/GPIO implementation of the driver's bus
      radio_cli*.c   `radio` command: dispatch, parameters, parsing
    notification/  status LED: solid while transmitting, a short blink on RX
  lib/
    drivers/sx1262/  SX1262 driver (transport agnostic, unit tested on device)
      sx1262.c          lifecycle and pure helpers
      sx1262_io.c       SPI command, register and buffer access
      sx1262_config.c   validation and the Set*Config command sequence
      sx1262_packet.c   Tx/Rx entry points, packet status, standby/sleep
    meshcore/  MeshCore submodule (unmodified), littlefs and its deps
    framing/         COBS + CRC16 stream framing for the RPC port
    nanopb/          nanopb runtime (submodule)
    cli/ containers/ toolbox/ corelibs/ freertos/   framework libraries
  targets/f150/
    config/board_config.h   board options, transmit window, front-end, filters
    furi_hal/      GPIO, SPI, UART, USB CDC, flash, ...
  scripts/       gen_proto.sh, regenerates protobuf/ into lib/protobuf and the host package
  tests/python/  host-side pytest suite (framing parity, RPC client)
protobuf/        radio_modem.proto + .options (the shared RPC schema)
flipper_apps/    host applications: common/ Python library, radio_sniffer, ptt_radio
```

Threads and data flow:

- `RadioSrv` runs an event loop: executes synchronous commands from the
  RPC and CLI threads and handles DIO1 interrupts (TX done, RX done,
  CRC error, timeout). Received packets and TX confirmations are
  published on a pubsub (`RECORD_RADIO`).
- `RpcSrv` serializes requests to the radio service and pushes
  `rx_packet` / `tx_done` events back to the host.
- CLI `radio` command uses the same radio service API.
- `NotificationSrv` blinks the TX LED on receive and lights it while
  packets are being transmitted.
- `MeshcoreSrv` owns the third CDC port and the core 0 side of the MeshCore
  IPC. On `meshcore on` it hands the radio over, starts core 1 and serves
  core 1 requests for GPIO/SPI (SX1262), the littlefs flash window and life
  cycle events; `meshcore off` stops core 1, closes the filesystem and
  returns the modem to the radio service.

## RPC protocol

Messages are defined in `protobuf/radio_modem.proto` (proto3). The
wire framing (see `firmware/lib/framing` and `flipper_apps/common/radiomodem/framing.py`):

```
[COBS(pb_bytes(Frame) || crc16_le) || 0x00]
```

- `Frame` wraps `Request` (host -> device), `Response` (device -> host,
  matched by request id) and `Event` (device -> host: `RxPacket`,
  `TxDone`, `stats`).
- CRC-16/CCITT-FALSE, little endian, over the serialized frame.
- COBS encoding with a `0x00` delimiter, max payload 512 bytes.
- `Event.stats` is pushed every `SetStatsPeriod.period_ms` milliseconds
  (default 1000, 0 disables) while a host has the RPC port open. The push
  is droppable: it is skipped when the host is not draining the port, so
  it can never stall request handling.
- `RxStart.timeout` ends reception on expiry (the radio leaves Rx on its
  own), the host has to call `RxStart` again to keep listening.
- `DeviceInfo` (one `GetDeviceInfo` at connect) carries the board's own transmit
  window - `freq_min_hz`, `freq_max_hz`, `power_min_dbm`, `power_max_dbm` - taken
  from `firmware/targets/<target>/config/board_config.h`. The radio service
  refuses a configuration outside it, so a host tunes and sets power inside these
  values instead of a range of its own. The firmware version, git hash, chip uid,
  max payload and capability bits are in the same message.

## CLI

The CLI port runs a shell with the usual `help`/`uptime`/`log`/`top`/
`free` commands plus:

```
radio info                          - counters and state
radio get                           - active radio settings
radio set <param> <value>           - change a setting (applied immediately)
radio set                           - list parameters with descriptions
radio send <hex>                    - send a raw message
radio rx [start [ms] [single]|stop] - receive and print packets
radio test <cw|preamble|stop>        - unmodulated carrier / infinite preamble
radio fhss [on|off|freq_min|freq_max|channels|seed|packets ...]
                                    - frequency hopping schedule and engine state
radio noise                         - measure the channel level (noise floor) and print it
radio frontend [on|off|auto|lna <on|off|auto>|filter <auto|isolate|915|868|bypass>]
                                    - receive front-end, LNA and band filters
radio regs read <addr> [len]        - read radio registers
radio regs write <addr> <hex>       - write radio registers
radio reset | radio sleep
radio diag                          - dump GPIO levels and the last SPI transfers
radio meshcore on|off|status        - same as the `meshcore` command
meshcore on|off|status              - start/stop the MeshCore companion, show state
bootloader                          - reboot to USB bootloader (BOOTSEL)
gpio <pin> [0|1]                    - debug GPIO access (blocked while MeshCore is on)
```

While the MeshCore companion is enabled, direct modem commands (`radio ...`),
`gpio` and all RPC requests except `ping`, `get_device_info`,
`set_stats_period` and `bootloader` are rejected; `meshcore off` returns the
modem to direct control. The MeshCore console is the third CDC interface
(`MeshCore Console`).

`radio set` parameter names (run `radio set` without arguments for the full
one-line-per-parameter list with descriptions): common `modem <lora|fsk>`,
`freq`, `power`, `preamble`, `fixed`, `payload_len`,
`ramp`, `rx_gain`; LoRa `sf`, `bw`, `cr` (5..8), `ldro`, `sw`, `lcrc`,
`implicit`, `iq`, `symb_timeout`; GFSK `bitrate`, `dev`, `rxbw`, `shaping`,
`preamble_detect`, `sync`, `crc`, `crc_seed`, `crc_poly`, `whitening`,
`whitening_seed`. Switching `modem`
resets the modem specific parameters to that modem's defaults and keeps the
frequency; setting a parameter of the inactive modem is refused, because
both groups share one union.

Hardware fixed and therefore not settable: TCXO voltage/delay, regulator
mode, DIO2 TX enable, PA duty cycle / HP max and the fallback mode. They
come from `targets/<target>/config/board_config.h`; the PA configuration
there (`0x04`/`0x07`) is what gives the full -9..+22 dBm range, the host
only picks the power in dBm.

Numbers accept decimal, `0x` hex and `0b` binary forms (`radio regs read
0x0740 2` reads the LoRa sync word registers).

`radio rx start <ms>` prints every packet while it listens and returns when
the timeout expires or, with `single`, after the first packet. `radio rx`
without arguments listens until Ctrl+C.

`radio test cw` keys the transmitter with an unmodulated carrier and
`radio test preamble` with an infinite preamble, both use the active
frequency and Tx power; `radio test stop` ends them. While a test
transmission runs, `Send` and `RxStart` are refused (`STATUS_BUSY`) and
`radio info` shows state `tx`.

`radio diag` prints the last 16 SPI transfers and re-initializes the radio
afterwards, so the dump cannot leave the chip with probe settings.

### GFSK addressing

Not implemented. The SX1262 can compare a node/broadcast address, but only in
fixed-length packets, and the register is shared between "my address" and
"address to transmit", which makes it a poor fit for a transparent bridge.
Filtering is left to the host: put the address in front of the payload and drop
what is not yours before handing it on.

### Sleep

`radio sleep` puts the SX1262 into sleep with the configuration kept
(warm start). The device stays fully responsive - USB, CLI and RPC keep
working - and an armed receiver goes deaf until something wakes the chip. Any
radio command does that: `radio reset`, `radio rx start` or a new
`SetRadioConfig` bring it back and re-arm the receiver where needed.

### Frequency hopping (FHSS)

The hop schedule is part of `RadioConfig` (`FhssConfig`): `enabled`,
`freq_min`, `freq_max`, `channels`, `seed` and `hop_packets`. Channels are
evenly spaced over `[freq_min, freq_max]`. The hop order is the ExpressLRS
scheme reduced to one block: a seeded permutation of the grid whose first entry
is the sync channel (`channels / 2`), so every channel is used exactly once per
cycle. Both ends build the same sequence from the seed, nothing is transferred
over the air. One block instead of the 256 entries ELRS uses is deliberate: it
makes a channel identify its hop uniquely, which is what a receiver needs to
follow the hops without a sync payload.

The hop period is counted in packets, not in time: the radio stays on a channel
for `hop_packets` packets (1..255) and then moves to the next one. One packet
slot is the packet airtime plus a 2 ms turn-around, computed by the firmware
from the modulation parameters (`sx1262_airtime_us`), so the same setting works
for a 4 ms GFSK packet and a 52 ms LoRa one.

- Transmitter: one packet per slot; after `hop_packets` packets it retunes and
  continues on the next channel. An empty queue does not advance the sequence,
  otherwise the transmitter would walk away from the receiver.
- Receiver: counts received packets with the same rule. Listening is
  continuous between hops, and each packet re-anchors the position on the
  channel it arrived on, so a lost packet costs one slot, not the link.

Without a packet the receiver hunts: it waits on the sync channel for two
cycles (the transmitter passes there once per cycle) and then sweeps the grid
once, repeating. Acquisition therefore costs up to one hop cycle - with
`hop_packets` above 1 a single lost packet inside a group costs a re-hunt,
which is why 1 is the most robust setting.

Hopping only changes the carrier: `SetRfFrequency` plus an image calibration
per band, not the 34 ms full apply chain. While hopping runs, the chip is kept
in `STDBY_XOSC` so the TCXO does not have to restart on every hop - on this
board leaving `STDBY_RC` costs about 5 ms per Rx entry, which is what makes a
hop cost roughly a millisecond instead.

`RadioStats` reports `fhss_index`, `fhss_channel`, `fhss_frequency`,
`fhss_hops` and `fhss_locked`; `RxPacket` carries `channel` and `frequency`, so
a host can verify the hop order per received packet. `radio fhss` in the CLI
prints the schedule and the live engine state.

## MeshCore companion

The MeshCore companion is the official upstream MeshCore submodule at
`firmware/lib/meshcore`, pinned to the `companion-v1.19.0` release, together
with its dependencies as submodules (`firmware/lib/littlefs`,
`firmware/lib/cayennelpp`, `firmware/lib/base64`, `firmware/lib/crypto`).
RadioLib is not used: the MeshCore radio adapter talks to our own SX1262
driver on core 0 over the IPC API.  None of the MeshCore/dependency sources
are patched; all adaptation lives in
`firmware/applications/services/meshcore/`.

- **Core 1** runs the minimal Arduino compatibility layer and MeshCore:
  `Arduino.h`, `Print`/`Stream`/`Serial`, littlefs `FS`/`File`. The C++ object
  graph (`DataStore`, `MyMesh`, serial interfaces) is constructed on core 0
  before core 1 starts. Core 1 has no allocator of its own: both cores share
  the single Furi heap, with its existing allocator (`memmgr_heap.c`) executed
  on either core under one hardware spinlock; scheduler-only calls made by the
  allocator are skipped on core 1 by thin link-wrap shims.
- **Core 0** keeps the USB CDCs, the SX1262 driver (SPI, GPIO, DIO1, receive
  front-end) and the flash. Core 1 talks to it through a synchronous
  shared-mailbox IPC plus two lock-free SPSC rings for the MeshCore CDC
  console. The radio adapter on core 1 sends MeshCore radio operations
  (configure, start Rx/Tx, read packet, IRQ status, RSSI, CAD) to the SX1262
  driver on core 0; the DIO1 edge is forwarded through a shared sequence
  counter that core 1 checks.
- **Filesystem** is a 1 MB littlefs partition at flash offset `0x100000`
  (`MESHCORE_FS_FLASH_OFFSET`/`MESHCORE_FS_FLASH_SIZE` in
  `targets/f150/config/board_config.h`), filling the upper half of the 2 MB
  flash. Only core 0 executes littlefs and flash operations; core 1 calls them
  over the FS IPC.
- **Flash safety**: the firmware executes from XIP flash, so core 0 parks
  core 1 in a RAM-resident wait loop before erasing/programming flash (or
  uses the RAM-only IPC wait when core 1 is already blocked in an IPC call).
- Use `meshcore on` / `meshcore off` / `meshcore status` in the main CLI
  (also available as `radio meshcore ...`). The third CDC port carries the
  MeshCore companion protocol while enabled.

## Building

```sh
git submodule update --init --recursive
cd firmware
mkdir build && cd build
cmake ..            # requires pico-sdk 2.2.x (PICO_SDK_PATH or pico-vscode)
ninja
# flash build/flipperone_radio_modem.uf2 via BOOTSEL
```

Protobuf bindings are generated by `firmware/scripts/gen_proto.sh` (protoc +
nanopb generator, python3 with the `protobuf` package) and checked in
under `firmware/lib/protobuf/` and
`flipper_apps/common/radiomodem/generated/`.

## Testing

The C unit tests run **on the device**
```
unit_tests
```

The CLI command runs every suite — COBS, CRC-16, framing, the SX1262 driver
against a mock SPI bus, the hop sequence, the board transmit window, the
receive filter choice and the protobuf roundtrips — and prints a summary:

```
cobs_roundtrip_short()
...
Status: PASSED
Consumed: 4 ms
```

The suites live in `firmware/applications/debug/unit_test_app/` and use minunit, so on
failure the offending expression and file:line are printed. The SX1262 suite
never touches the real radio: the driver talks to a mock bus, so `unit_tests`
is safe to run on a live device.

Host-side Python tests (framing parity + RPC client against a fake device on a
pty) stay on the host:

```sh
pip install protobuf pyserial pytest
python -m pytest firmware/tests/python
cargo test --manifest-path flipper_apps/ptt_radio/Cargo.toml --workspace   # the voice application, no hardware needed
```

## Host applications

See [flipper_apps/README.md](flipper_apps/README.md):

- `flipper_apps/radio_sniffer/` - listen to all packets on a channel
- `flipper_apps/ptt_radio/` - PTT voice radio: Codec2/Opus over the RPC, curses
  TUI and Flipper One UI

## License

GPLv3, see `LICENSE.txt`.

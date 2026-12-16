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

- Three USB CDC interfaces, each with interface string descriptors for the
  control interface, data interface and interface association:
  - **Radio Modem RPC** (+ `Radio Modem RPC Data`) - protobuf RPC for host interaction
  - **Radio Modem CLI** (+ `Radio Modem CLI Data`) - command line interface for debugging
  - **Mesh Console** (+ `Mesh Console Data`) - mesh protocol companion console (CDC 2)
- Multi-protocol mesh backend: core 1 can run one protocol at a time on the
  shared second core (MeshCore or Meshtastic) over a small Arduino
  compatibility shim and an inter-core IPC bridge; core 0 keeps USB, the
  SX1262 and the filesystem and serves core 1 through the IPC API.
  Switch the modem mode with `mode raw|meshcore|meshtastic` (`mode` with no
  argument prints the current mode); the selected mode is stored in the
  device settings file `/settings.conf` on the shared littlefs partition and
  restored after a reboot (including the reboot Meshtastic performs after
  applying settings). While a mesh protocol is enabled direct modem, GPIO and
  RPC operations are unavailable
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

The pin assignments live in `targets/f150/furi_hal/furi_hal_resources_pins.c`:
the `GpioPin` objects there are used on core 0 by `radio_frontend` and
`mesh_radio_server` (front-end, TX LED, SPI and DIO1). Core 1 protocol code has
no pin mappings: MeshCore's `target.h` defines none, Meshtastic's `variant.h`
maps upstream's `LORA_*`/`SX126X_*` names to a "not connected" sentinel, and
`lib/arduino/Arduino.{h,cpp}` stays board-agnostic (no pin numbers, LED/analog
aliases or virtual front-end pins).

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
    mesh_backend/  protocol-agnostic second-core runtime: IPC mailbox + rings,
                   core 1 bootstrap and Arduino runtime setup, core 0 radio/
                   flash/FS servers, flash safety
    meshcore/      MeshCore protocol service: core 1 app wiring (MyMesh, board
                   adapter, Arduino glue) exposed through MeshBackendApp
    meshtastic/    Meshtastic protocol service: core 1 glue over the official
                   Meshtastic firmware submodule (headless RP2350 variant)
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
    arduino/         minimal Arduino compatibility shim (Arduino.h, Print/Stream/
                     Serial, SPI stub, Wire, FS/LittleFS, littlefs flash
                     port, CRC32 and display stubs)
    drivers/sx1262/  SX1262 driver (transport agnostic, unit tested on device)
      sx1262.c          lifecycle and pure helpers
      sx1262_io.c       SPI command, register and buffer access
      sx1262_config.c   validation and the Set*Config command sequence
      sx1262_packet.c   Tx/Rx entry points, packet status, standby/sleep
    meshcore/  MeshCore submodule (unmodified), littlefs and its deps
    meshtastic/  Meshtastic firmware submodule (unmodified, v2.7.26)
    ArduinoThread/  Meshtastic dependency submodule (unmodified)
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
- `MeshBackendSrv` is protocol-agnostic: it owns the core 0 side of the IPC
  (radio/flash/FS servers, flash safety), the second-core bootstrap with
  the Arduino runtime, and the protocol registry (`MeshBackendApp` descriptors).
  A protocol service registers its `prepare`/`run`/`cleanup` callbacks;
  MeshCore (`meshcore_service_app`) and Meshtastic (`meshtastic_service_app`)
  are the implemented apps. Starting an app resets the IPC, hands the radio
  over, starts core 1 and serves core 1 requests; stopping it runs `cleanup`,
  parks core 1, closes the filesystem and returns the modem to the radio
  service.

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
mode [raw|meshcore|meshtastic]    - switch modem mode, show current state
bootloader                          - reboot to USB bootloader (BOOTSEL)
gpio <pin> [0|1]                    - debug GPIO access (blocked while a mesh protocol is on)
```

While a mesh protocol is enabled, direct modem commands (`radio ...`), `gpio`
and all RPC requests except `ping`, `get_device_info`, `set_stats_period` and
`bootloader` are rejected; disabling the protocol returns the modem to direct
control. The mesh companion console is the third CDC interface (`Mesh Console`).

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

## Mesh protocol services

The modem is a multi-protocol design: raw modem mode is the default direct
radio service; MeshCore and Meshtastic are protocol services layered on the
shared second-core runtime. Protocol sources are unmodified git submodules;
all adaptation is outside them, in a service under
`firmware/applications/services/<protocol>/` plus the shared
`firmware/applications/services/mesh_backend/` and
`firmware/lib/arduino/`.

### Mesh backend

`mesh_backend` is the protocol-agnostic core 0 side:

- `mesh_ipc.{c,h}` defines the IPC transport between the cores: a shared
  mailbox (`mesh_ipc_call`, request/response with sequence numbers) and two
  SPSC rings for the protocol console (USB CDC 2 <-> core 1). Naming is strict:
  **IPC** is only inter-core; **RPC** is only the USB protobuf protocol.
- `mesh_backend.{c,h}` owns the lifecycle and the `MeshBackendApp` descriptor
  (`name`, `fs_root`, `uses_radio`, `prepare`, `run`, `cleanup`). Starting an
  app resets the IPC and filesystem root, hands the radio over to the backend,
  calls `prepare`, launches core 1 and reports readiness; stopping runs
  `cleanup`, parks core 1, closes the filesystem and restores direct radio
  access.
- `mesh_core1.{c,h}` is the generic "run on core 1 with the Arduino runtime"
  launcher: it claims the shared heap spinlock and calls the app's `run`
  callback; each protocol's `run` owns its Arduino `loop`/dispatch cycle.
  Core 1 runs the app bare metal; its only hardware interrupt is `SIO_IRQ_FIFO`
  for the radio event callback, and control requests use the shared mailbox.
  `mesh_backend` has no protocol-specific includes.
- `mesh_radio_server.c`, `mesh_fs_server.cpp` and
  `mesh_flash_safety.c` implement the core 0 IPC operations for the SX1262,
  littlefs and XIP-safe flash access. The radio server drives our own
  SX1262 driver; both MeshCore and Meshtastic use it through the high-level
  `MeshIpcOpRadio` operations; radio events reach core 1 through the
  core 0 -> core 1 SIO FIFO interrupt and `attachRadioInterrupt()`. Core 1 has no GPIO IPC or pin mappings: the
  Arduino `pinMode`/`digitalWrite`/`digitalRead` entry points compile as
  no-ops, and the receive front-end / TX LED are driven on core 0 by
  `radio_frontend` and the radio server.

### MeshCore service

The MeshCore service is the protocol-specific core 1 payload:

- Upstream MeshCore is the official `meshcore-dev/MeshCore` submodule at
  `firmware/lib/meshcore`, pinned to `companion-v1.19.0`, with its dependencies
  as submodules (`littlefs`, `cayennelpp`, `base64`, `crypto`).
- `applications/services/meshcore/app/` contains the unmodified-source glue:
  `meshcore_app.cpp` constructs `DataStore`/`MyMesh`, the board adapter is
  `FlipperLoraModuleBoard`, and the radio driver is MeshCore's own upstream
  `CustomSX1262` / `CustomSX1262Wrapper` (from `src/helpers/radiolib/`) built
  on the shared RadioLib-compatible facade in `firmware/lib/radio_shim/`.
  `target.cpp` only constructs that upstream object graph and exposes
  `radio_init()` / `radio_new_identity()`; every radio call still reaches the
  backend IPC radio service. `meshcore_service.c` exports `meshcore_service_app`
  as a `MeshBackendApp` with `.fs_root = "/meshcore"`.
  MeshCore therefore sees the shared littlefs partition rooted at `/meshcore`:
  its `/prefs.json` etc. live in `/meshcore/` inside the partition.
- `lib/arduino/` is the minimal Arduino compatibility layer used by any
  protocol service: `Arduino.h`, `Print`/`Stream`/`Serial`, `SPI`/`Wire`
  stubs, `FS`/`LittleFS` backed by the core 0 FS IPC server, and the littlefs
  flash port hooks on core 0.
- `MeshBackendSrv` is a single core 0 service; protocol code is not linked
  into core 0 paths except through the registered app descriptor.

### Meshtastic service

The Meshtastic service uses the official `meshtastic/firmware` release as an
unmodified submodule at `firmware/lib/meshtastic`, pinned to
`v2.7.26.54e0d8d`, together with its pinned dependency `ArduinoThread`
(`firmware/lib/ArduinoThread`). RadioLib is not a submodule or a dependency:
the upstream radio adapter calls a small shared RadioLib-compatible facade in
`firmware/lib/radio_shim/` which maps those calls to the same core 0
`MeshIpcOpRadio` operations used by MeshCore. Both protocol adapters use this
facade: Meshtastic's `RadioLibInterface`/`SX126xInterface` and MeshCore's
upstream `RadioLibWrappers`/`CustomSX1262Wrapper`.
The firmware is built as the `meshtastic_core` static library with only the
headless RP2350 core enabled (no screen, GPS, I2C, Bluetooth, Wi-Fi, MQTT,
telemetry sensors or optional modules); admin, node info, routing and text
message modules remain available for serial configuration and messaging.

- `applications/services/meshtastic/app/variant.h` and `architecture.h` define
  the Flipper LoRa Module variant. Core 1 has no pin mappings: the SX1262 SPI
  bus, DIO1 and the receive front-end / TX LED live on core 0, so `variant.h`
  maps upstream's `LORA_*` / `SX126X_*` names to a not-connected sentinel and
  leaves `SX126X_RXEN`/`SX126X_TXEN` undefined (no RF switch driven from core 1).
  Board wiring is only in the target HAL resource pins
  (`targets/f150/furi_hal/furi_hal_resources_pins.c`) and driven on core 0 by
  `radio_frontend` and `mesh_radio_server`.
- `meshtastic_app.cpp` invokes the upstream `setup()`/`loop()` on core 1 and
  supplies the RP2xxx platform hooks (MAC address, random seed, power HAL,
  buzzer stubs). It does not touch board GPIOs.
- `firmware/lib/radio_shim/RadioLib.{h,cpp}` provides the shared
  RadioLib-compatible `SX1262`/`Module`/`PhysicalLayer`/`ArduinoHal` subset
  used by upstream Meshtastic `RadioLibInterface` / `SX126xInterface` and
  upstream MeshCore `RadioLibWrapper` / `CustomSX1262Wrapper`. `SX1262` maps
  configuration, start Rx/Tx, IRQ status, packet read, RSSI, CAD and random
  calls to `MeshIpcOpRadio`; the core 0 radio server owns the SX1262 driver,
  board-level TCXO/OCP/0x8B5 settings and the receive front-end (power, LNA,
  band filters, TX LED) through the shared `radio_frontend` owner.
  `setDio1Action` / `setPacketReceivedAction` register a core 1 radio-event
  callback without a core 1 pin.
  DIO1 stays owned by the core 0 radio service: its normal GPIO interrupt
  callback runs the RAM-resident `mesh_radio_server_dio1_hook()` in external
  radio mode and pushes `MESH_IPC_RADIO_EVENT` into the core 0 -> core 1 SIO
  FIFO when `multicore_fifo_wready()` (a dropped token only coalesces; the
  SX1262 DIO1 flags stay latched until cleared). Core 1 enables `SIO_IRQ_FIFO`;
  Furi HAL keeps a separate ISR table per core, so core 1 registers its handler
  with the normal `furi_hal_interrupt_set_isr_ex()` on core 1; the shared
  vector dispatches to the current core's table, drains the FIFO, and calls
  `mesh_arduino_radio_irq_dispatch()` in interrupt context so the radio
  callback runs directly from the IRQ. Both protocol wrappers consume the
  event through their normal RadioLib receive/send state machine; the Arduino
  shim exposes `attachRadioInterrupt()` and has no DIO1 polling. Core 1 masks
  interrupts inside `mesh_ipc_call()` and its flash pause point, so the ISR
  cannot run while core 0 disables XIP. Do not use
  RP2350 SIO doorbells/`SIO_IRQ_BELL` for this: the FreeRTOS RP2350 port owns a
  doorbell and installs an exclusive `SIO_IRQ_BELL` handler. SX1262 DIO1 flags
  stay latched until cleared, so coalescing edges into one FIFO token is safe.
  On a restart after switching to `raw` and then back to `meshtastic`, the
  radio interface is re-initialized without re-running `setup()`.
- `meshtastic_service.c` exports `meshtastic_service_app` as a
  `MeshBackendApp` with `.fs_root = "/meshtastic"`, so Meshtastic's
  `/prefs/...` files live under `/meshtastic/prefs` inside the shared
  littlefs partition.
- The Meshtastic serial console is the existing third CDC interface
  (`Mesh Console`); Meshtastic's framed protobuf PhoneAPI runs there.

### Core 1 and shared heap

Core 1 has no allocator of its own: both cores share the single Furi heap,
with its existing allocator (`memmgr_heap.c`) executed on either core under
one hardware spinlock; scheduler-only calls made by the allocator are skipped
on core 1 by thin link-wrap shims in `mesh_backend/mesh_core1.c`. There is a
TODO there: the proper fix is to make the Furi heap multi-core aware in
corelibs.

### Filesystem and flash safety

- **Filesystem** is a single 1 MB littlefs partition at flash offset `0x100000`
  (`MESH_FS_FLASH_OFFSET`/`MESH_FS_FLASH_SIZE` in
  `targets/f150/config/board_config.h`), filling the upper half of the 2 MB
  flash. All core 1 protocol apps share this partition, but each
  `MeshBackendApp` specifies its own `fs_root` (`/meshcore` for MeshCore,
  `/meshtastic` for Meshtastic; `NULL` or `/` means the partition root). The core 0 FS
  server maps every app-visible path under that root, creates the root
  directory on `LittleFS.begin()`, rejects `..` traversal, and scopes
  `LittleFS.format()` to the app's own subtree so one protocol cannot see,
  modify or erase another's files. Only core 0 executes littlefs and flash
  operations; core 1 calls them over the FS IPC.
- **Flash safety**: the firmware executes from XIP flash, so core 0 parks
  core 1 in a RAM-resident wait loop before erasing/programming flash (or
  uses the RAM-only IPC wait when core 1 is already blocked in an IPC call).
- **Device settings file**: `/settings.conf` at the root of the shared littlefs
  partition (outside the protocol apps' `fs_root` subtrees) stores plain
  `key=value` lines, currently `mode=raw|meshcore|meshtastic`. It is read at
  boot with `mesh_lfs_begin(false)` (never formatting just to read) and written
  only from core 0 while core 1 is stopped, through littlefs's own flash-safe
  write path; unknown keys are preserved. `cli_on_system_start` restores a
  stored `meshcore` / `meshtastic` selection before the CLI is used, so the
  reboot triggered by a Meshtastic web-client settings change comes back into
  Meshtastic instead of raw mode and `Mesh Console` reconnects. The file lives
  outside app roots and survives rooted formats (`MeshFsOpFormat` clears only
  the active app's directory). No flash outside littlefs is reserved for
  settings; the firmware image (~687 KB) stays below the 1 MB littlefs window.
- Use `mode raw`, `mode meshcore` or `mode meshtastic` in the main CLI
  (`mode` alone prints the current mode). Switching directly between mesh
  protocols stops the current one first. The third CDC port
  (`Mesh Console`) carries the active protocol's console while enabled. The
  current firmware image (~687 KB) stays below the 1 MB littlefs window, so the
  1 MB filesystem partition and layout are unchanged.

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
receive filter choice, the protobuf roundtrips, the mesh IPC transport
(`mesh_ipc.h`), the Arduino shim (print/string/streams/Serial/bus stubs,
extended `String` methods and CRC32), the protocol service descriptors
(including Meshtastic's `/meshtastic` root) and end-to-end second-core
execution through the mesh backend (core 1 app launch, IPC ping, shared heap,
Arduino `millis`/`delay`, littlefs `FS` over IPC with file/dir operations,
rename, per-app root mapping/isolation and scoped `format()`) — and prints a
summary:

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

# FlipperOne Radio Modem

Firmware for the FlipperOne Radio Modem, an RP2350 + SX1262 USB radio module.
It can act as a raw SX1262 bridge or run one of two mesh protocols on its second
core: MeshCore or Meshtastic. The firmware follows the
[flipperone-debug-probe](https://github.com/flipperdevices/flipperone-debug-probe)
layout: pico-sdk + FreeRTOS behind the `furi_*` wrappers, services in
`applications/services`, HAL in `targets/*/furi_hal`, drivers in `lib/drivers`.

## Modes: raw, meshcore, meshtastic

The modem has three mutually exclusive modes, selected from the main CLI:

```
mode raw
mode meshcore
mode meshtastic
mode                    # print the current mode and backend state
```

| Mode | What runs | Mesh Console (CDC 2) | Direct modem access |
| --- | --- | --- | --- |
| `raw` | Core 0 radio service only; transparent USB <-> SX1262 bridge | idle | available over RPC and CLI |
| `meshcore` | Upstream MeshCore companion on core 1 over the shared Arduino/IPC runtime | MeshCore companion serial console | blocked; RPC allows only `ping`, `get_device_info`, `set_stats_period`, `bootloader` |
| `meshtastic` | Headless Meshtastic firmware on core 1 over the shared Arduino/IPC runtime | Meshtastic PhoneAPI serial console | blocked; same RPC allowlist as `meshcore` |

- Only one protocol runs at a time on core 1. Core 0 keeps ownership of USB,
  the SX1262, the filesystem and flash in every mode.
- Switching stops the active protocol before starting another one. `mode raw`
  returns the radio to direct control and restores RPC/CLI modem operations.
  `mode` returns once the protocol on core 1 reports ready (at most 30 s; the
  first Meshtastic start after boot takes about 1.5 s), so a following command
  never stops core 1 in the middle of its setup.
- The selected mode is stored in `/settings.conf` on the shared littlefs
  partition and restored at boot before the CLI shell is enabled. The same file
  also stores the direct-mode radio configuration and front-end overrides
  (see the filesystem/settings section below). A missing or invalid mode entry
  selects `raw`. Because the setting is persistent, the reboot Meshtastic
  performs after a settings change comes back into Meshtastic mode.
- While a mesh protocol is active, the main CLI refuses `radio` and `gpio`
  commands, and RPC requests other than the four listed above return
  `STATUS_BUSY`. Switch back to `raw` from the main CLI to use the direct modem
  interfaces again.
- Mode selection is a main-CLI operation; there is no RPC request for changing
  modes.

## Hardware

- RP2350 + SX1262 with 1.8 V TCXO supplied from DIO3; DIO2 drives the TX enable.
- 2 MB QSPI flash. The upper 1 MB at `0x100000` is the shared littlefs
  partition; the firmware image occupies the lower part of the flash.
- Three USB CDC interfaces; USB is the only host data connection. A debug log
  UART is available on GPIO 17 (PIO UART, 230400 8N1, transmit only).
- Board-level radio options (TCXO, DIO2 RF switch, PA duty cycle/HP max,
  fallback mode, frequency/power window and front-end gain) are fixed in
  `firmware/targets/f170/config/board_config.h`. The current board accepts
  150..960 MHz and -9..+22 dBm; the transmit power requested by a host is the
  power at the antenna, with `BOARD_RADIO_FE_GAIN_DB` applied to the chip setting
  (0 dB on the current boards).

Pin assignments live in `firmware/targets/f170/furi_hal/furi_hal_resources_pins.c`
and are used only by core 0 code (`radio_frontend`, `mesh_radio_server`, the
radio bus). Core 1 protocol code has no pin mappings: MeshCore `target.h`
defines none, Meshtastic `variant.h` maps upstream `LORA_*`/`SX126X_*` names to
a not-connected sentinel and leaves `SX126X_RXEN`/`SX126X_TXEN` undefined, and
`lib/arduino/Arduino.{h,cpp}` is board-agnostic.

| Signal | GPIO |
| --- | --- |
| UART0 TX/RX (reserved for a future application) | 0 / 1 |
| Debug console TX (PIO UART, 230400 8N1) | 17 |
| SX1262 NRST | 2 |
| SX1262 BUSY | 4 |
| SX1262 DIO1 | 5 |
| RX front-end enable (active high) | 6 |
| LNA enable (active low) | 7 |
| RX filter select A (low bit) / B (high bit) | 9 / 8 |
| SX1262 SCK / MOSI / MISO (SPI1) | 10 / 11 / 12 |
| SX1262 NSS | 13 |
| TX/status LED (active high) | 15 |

The receive front-end is owned by `radio_frontend` on core 0. Its power line is
high while the chip transmits or receives; the LNA is a receive amplifier and is
enabled only while receiving (active low). The two filter select lines always
carry a code: `00` isolate, `01` 915 MHz, `10` 868 MHz, `11` bypass. By default
the carrier selects the filter automatically: the 868 MHz band covers
855.5..880.5 MHz, the 915 MHz band covers 902.5..927.5 MHz, and carriers outside
both take the bypass. `radio frontend` can override the power, LNA and filter
selection by hand; `auto` restores the path-driven behaviour.

## USB interfaces

All three CDC functions have control and data interface strings and an
Interface Association string with non-zero string indexes. Use the interface
name (for example `/sys/class/tty/ttyACM*/device/interface` on Linux) to pick a
port rather than assuming a `/dev/ttyACM*` order: adding another USB device
shifts the numbering.

| CDC | Interface strings | Purpose |
| --- | --- | --- |
| 0 | `Radio Modem RPC` / `Radio Modem RPC Data` | COBS + CRC-16 protobuf RPC; direct modem control in `raw` mode, limited control requests in mesh modes |
| 1 | `Radio Modem CLI` / `Radio Modem CLI Data` | Main CLI shell, including `mode` |
| 2 | `Mesh Console` / `Mesh Console Data` | Active protocol console: MeshCore companion in `meshcore`, Meshtastic PhoneAPI in `meshtastic`, idle in `raw` |

## Architecture

```
firmware/
  applications/
    applications.c        service registry and CLI command registration
    services/
      usb/                TinyUSB device task
      radio/              core 0 radio service: SX1262 driver state, TX/RX,
                          front-end, configuration, CLI
      rpc/                protobuf RPC service on CDC 0
      cli/                main CLI shell on CDC 1, `mode` command, GPIO command
      notification/       status LED for direct radio mode
      mesh_backend/       protocol-agnostic core 0 mesh runtime: IPC, core 1
                          launcher, radio/FS/flash servers, settings
      meshcore/           MeshCore app descriptor and core 1 glue (`app/`)
      meshtastic/         Meshtastic app descriptor and core 1 glue (`app/`)
    debug/unit_test_app/  on-device unit test runner
  lib/
    drivers/sx1262/       transport-agnostic SX1262 driver
    radio_shim/           shared RadioLib-compatible facade over MeshIpcOpRadio
    arduino/              minimal Arduino compatibility layer for core 1
    meshcore/             official MeshCore submodule (unmodified) + dependencies
    meshtastic/           official Meshtastic firmware submodule (unmodified)
    ArduinoThread/        Meshtastic dependency submodule
    framing/ nanopb/      RPC framing and protobuf runtime
    cli/ containers/ toolbox/ corelibs/ freertos/ tusb/ uart_pio/
  targets/f170/
    config/board_config.h board options, radio/front-end limits, flash window
    furi_hal/             HAL, pin resources, USB CDC, flash, timers
    furi_bsp/ src/main.c  board bring-up and FreeRTOS entry
  scripts/gen_proto.sh    regenerates protobuf bindings
  tests/python/           host-side framing and RPC client tests
protobuf/radio_modem.proto shared RPC schema
flipper_apps/              host applications: Python common library,
                           radio_sniffer, Rust ptt_radio, meshcore_companion,
                           meshtastic_companion and their shared crates
```

### Core 0 services and core 1 runtime

- `RadioSrv` runs the event loop for the SX1262 bus. It executes synchronous
  requests from RPC and CLI, handles DIO1 interrupts in direct radio mode and
  publishes radio events on `RECORD_RADIO`.
- `RpcSrv` frames protobuf requests and events on CDC 0 and serializes radio
  access through the radio service.
- `CliVcpSrv` and the CLI shell expose the main CLI on CDC 1. The autostart
  thread restores `/settings.conf` before enabling the VCP shell.
- `NotificationSrv` drives the status LED from direct radio events: lit while
  transmitting and briefly toggled on reception.
- `MeshBackendSrv` is the protocol-agnostic core 0 side of the mesh runtime. It
  defines the `MeshBackendApp` descriptor (`name`, `fs_root`, `uses_radio`,
  `prepare`, `run`, `cleanup`), owns the IPC transport, starts and resets core 1,
  hands the radio to the selected protocol and serves its radio, filesystem and
  flash requests. Starting an app resets the IPC and filesystem root, calls
  `prepare` on core 0, launches core 1 and exposes the `Mesh Console` ring;
  stopping runs `cleanup`, parks core 1, closes the filesystem and returns the
  radio to the direct radio service. Core 0 holds the heap lock while it resets
  core 1, so a reset never leaves the lock taken.
- Core 1 is bare metal with a 24 KB stack and the generic Arduino shim in
  `lib/arduino/`. It has no allocator of its own: both cores share the single
  Furi heap in `corelibs/lib/furi/core/memmgr_heap.c`. The heap serializes
  access with a recursive HAL memory lock (`furi_hal_memory_lock/unlock`,
  hardware spinlock claimed in preinit on f170) and only calls FreeRTOS
  scheduler functions on the scheduler core (`furi_hal_os_is_scheduler_core`,
  core 0 on f170); off it, heap thread tracing is skipped. On the scheduler
  core the lock suspends the scheduler for the free-list mutation only and
  releases both before validation, `furi_check`/assert reporting, debug prints
  or `memset` (log handlers take mutexes and cannot block while the scheduler
  is suspended); `free_blocks` allocates its snapshot after unlocking, not
  under the lock. Single-core targets get weak no-op/`true` defaults for
  these HAL hooks; no feature-defines or inline-weak pragmas are involved. Its only enabled interrupt is
  `SIO_IRQ_FIFO` for the radio event callback (core 0 also sends a wake token
  through it to end core 1's idle sleep); control requests use the shared
  mailbox.
- Core 1 has no GPIO IPC and no board pins. Arduino `pinMode`/`digitalWrite`/
  `digitalRead` are no-ops on core 1; all pin and front-end control belongs to
  core 0.

### Shared RadioLib facade

`firmware/lib/radio_shim/RadioLib.{h,cpp}` is a single RadioLib-compatible
facade compiled into the firmware executable and shared by both protocol
libraries. It implements the `Module`, `PhysicalLayer`, `SX1262` and
`ArduinoHal` surface used by upstream Meshtastic `RadioLibInterface` /
`SX126xInterface` and upstream MeshCore `RadioLibWrapper` /
`CustomSX1262Wrapper`. No RadioLib source or submodule is compiled.

The facade maps configuration, start RX/TX, IRQ status, packet read, RSSI, CAD
and random calls to the high-level `MeshIpcOpRadio` operations served by core 0.
Configuration setters mark the facade state dirty and push
`MeshRadioOpConfigure` before `StartRx`, `StartTx` or `ScanChannel`. The core 0
radio server owns the SX1262 driver, board-level TCXO/OCP settings and the
receive front-end (the RX sensitivity patch for register 0x8B5 is enabled by
`BOARD_SX1262_RX_SENSITIVITY_PATCH` in `board_config.h` and applied by the
driver in every mode, including raw); `radio_frontend` controls FE power, LNA
and band filters on core 0, and the mesh radio server drives the TX LED.

DIO1 is owned by the core 0 radio service. In external radio mode its GPIO
interrupt callback runs the RAM-resident `mesh_radio_server_dio1_hook()`, which
pushes `MESH_IPC_RADIO_EVENT` into the core 0 -> core 1 SIO FIFO when
`multicore_fifo_wready()` (a dropped token coalesces because SX1262 DIO1 flags
remain latched until cleared). Core 1 enables `SIO_IRQ_FIFO` and registers its
handler with the normal `furi_hal_interrupt_set_isr_ex()`; Furi HAL keeps a
separate ISR table per core, the shared vector dispatches to the current core's
table, drains the FIFO and calls `mesh_arduino_radio_irq_dispatch()` in
interrupt context, which invokes the callback registered by
`attachRadioInterrupt()` / `setPacketReceivedAction()`. There is no DIO1
polling and no GPIO interrupt path on core 1. Core 1 masks interrupts inside
`mesh_ipc_call()` and its flash-pause point so the ISR cannot run while core 0
disables XIP.

### Filesystem, settings and flash safety

- One littlefs partition of 1 MB sits at flash offset `0x100000`
  (`MESH_FS_FLASH_OFFSET` / `MESH_FS_FLASH_SIZE` in `board_config.h`), filling
  the upper half of the 2 MB flash. Only core 0 executes littlefs and flash
  operations; core 1 reaches them through the FS IPC server.
- All protocol apps share the partition but each `MeshBackendApp` specifies its
  own `fs_root`: `/meshcore` for MeshCore, `/meshtastic` for Meshtastic
  (`NULL` or `/` means the partition root). The core 0 FS server maps every
  app-visible path under that root, creates the root directory on
  `LittleFS.begin()`, rejects `..` traversal, and scopes `LittleFS.format()` to
  the app's subtree so one protocol cannot see, modify or erase another's files.
- `/settings.conf` at the partition root, outside the protocol roots, is a
  binary `flipperone.radio_modem.DeviceSettings` protobuf message from
  `protobuf/radio_modem.proto`:
  - `version = 1`;
  - `mode` is `raw`, `meshcore` or `meshtastic`;
  - `radio` is the existing `RadioConfig` message, reusing the same schema as
    RPC;
  - `frontend` is `FrontendConfig` with the front-end/LNA modes (`auto`, `on`,
    `off`) and the filter selection (`auto` plus the manual filter value);
  - `power` is `PowerConfig` with the idle sleep mode (`wfi`, `deep`, `off`)
    and the core clock in MHz (`0` selects the board default, 48 MHz).

  Radio configuration changes are written by the radio service after a
  successful direct-mode configure operation; `radio frontend` changes are
  written by the CLI. Each save reads the current settings, updates its field
  and writes the whole protobuf back, so the other sections survive. The file is
  read at boot with `mesh_lfs_begin(false)` (never formatting just to read) and
  written only from core 0 while core 1 is stopped. Stored radio settings are
  validated against the board window and the SX1262 driver limits before being
  applied; an invalid or missing radio entry falls back to the board defaults.
  `/settings.conf` survives rooted formats because those clear only the active
  app's directory.
- Because the firmware executes from XIP flash, core 0 parks core 1 in a
  RAM-resident wait loop before erasing or programming flash (or uses the
  RAM-only IPC wait when core 1 is already blocked in an IPC call). The flash
  safety code lives in `mesh_backend/mesh_flash_safety.c`.

## Raw modem mode

In `raw` mode the radio service is a transparent USB <-> SX1262 bridge. The
host controls modulation, frequency, TX power, packet shape, registers and RF
test modes; payload bytes are transferred as-is. The RPC port (CDC 0) carries
the protobuf protocol, and the CLI (CDC 1) exposes the same radio service for
debugging.

### RPC protocol

Messages are defined in `protobuf/radio_modem.proto` (proto3). The wire framing
is:

```
[COBS(pb_bytes(Frame) || crc16_le) || 0x00]
```

- `Frame` wraps `Request` (host -> device), `Response` (device -> host, matched
  by request id) and `Event` (device -> host: `RxPacket`, `TxDone`, `stats`).
- CRC-16/CCITT-FALSE is appended little-endian over the serialized frame, then
  the frame and CRC are COBS-encoded and terminated by `0x00`; maximum payload
  is 512 bytes.
- Request types: `ping`, `get_device_info`, `get_radio_config`,
  `set_radio_config`, `send`, `rx_start`, `rx_stop`, `get_stats`, `reset_stats`,
  `register_read`, `register_write`, `reset_radio`, `sleep`, `bootloader`,
  `set_stats_period`.
- `Event.stats` is pushed every `SetStatsPeriod.period_ms` milliseconds (default
  1000, `0` disables, maximum 60000). The push is droppable: it is skipped when
  the host is not connected or the CDC pipe has no room, so it cannot stall
  request handling. `GetStats` polls the same statistics on demand.
- `Send` accepts 1..255 payload bytes and echoes `tx_id` in `TxDone`; the TX
  queue is 8 packets deep. `RxStart` has a timeout (0 = continuous) and a
  `single` flag; reception stops on expiry and the host must call `RxStart`
  again to keep listening.
- `DeviceInfo` reports the firmware version/hash, target, chip UID, protocol
  version, max payload, capability bits and the board transmit window
  (`freq_min_hz`, `freq_max_hz`, `power_min_dbm`, `power_max_dbm`). The radio
  service refuses configurations outside that window.
- `RegisterRead` and `RegisterWrite` access 1..256 raw SX1262 register bytes.
  `ResetRadio` performs a hardware reset and re-applies the active settings;
  `Sleep` enters warm radio sleep (configuration kept) while USB, CLI and RPC
  remain alive. Any radio command wakes the chip. `Bootloader` reboots into the
  USB BOOTSEL bootloader after sending its response.

### Radio capabilities

- LoRa: SF 5..12, supported bandwidths 7.8..500 kHz, coding rate 4/5..4/8,
  LDRO, sync word, payload CRC, implicit header, inverted IQ and symbol timeout.
- GFSK: bit rate 600..300000 bps, frequency deviation 1..200000 Hz, supported
  RX bandwidths, Gaussian shaping, preamble detector, sync word of 0..8 bytes,
  CRC type/seed/polynomial and data whitening.
- Common: modulation selection, carrier frequency, TX power, PA ramp, preamble
  length, fixed-length packets with `payload_len`, boosted RX gain.
- RX metadata includes RSSI, SNR (LoRa), frequency error, CRC status and
  timestamp. Channel level ("noise floor") is measured in raw mode: the
  receiver samples RSSI-Inst while listening and `radio noise` takes a fresh
  32-sample window (50 ms per sample) and stores the mean in
  `RadioStats.noise_floor_dbm`, clamped to -120 dBm; `radio info` keeps showing
  the last reading.
- RF test modes generate an unmodulated carrier (`radio test cw`) or an infinite
  preamble (`radio test preamble`) until `radio test stop`; `Send`/`RxStart` are
  refused while a test transmission runs.
- Direct-mode radio configuration and `radio frontend` overrides are saved
  to `/settings.conf` automatically and restored when the radio service starts;
  see the filesystem/settings section below for the storage format.
- GFSK hardware addressing is not implemented; filtering by address is left to
  the host.

### CLI

The main CLI shell on CDC 1 provides `help`, `uptime`, `log`, `top`, `free`,
`free_blocks` and the modem commands:

```
mode [raw|meshcore|meshtastic]  - switch mode or print current mode/state
bootloader                      - reboot to USB bootloader (BOOTSEL)
power                           - core clock, sleep mode, share of time each core slept
power clock <48|150>            - core clock in MHz (saved, default 48)
power sleep <off|wfi|deep>      - idle sleep of both cores (saved, default wfi)
gpio <pin_name> [0|1]           - debug GPIO access (raw mode only)
unit_tests                      - run on-device unit tests

radio info                      - counters, state and last packet metadata
radio get                       - active radio settings
radio set <param> <value>       - change a setting (applied immediately)
radio set                       - list parameters with descriptions
radio send <hex>                - send one raw packet (1..255 bytes)
radio rx [start [timeout_ms] [single] | stop]
                                - receive and print packets; no args listens until Ctrl+C
radio test <cw|preamble|stop>   - unmodulated carrier / infinite preamble
radio noise                     - measure and print the channel level
radio frontend [on|off|auto|lna <on|off|auto>|filter <auto|isolate|915|868|bypass>]
                                - receive front-end, LNA and band filters
radio regs read <addr> [len]    - read radio registers
radio regs write <addr> <hex>   - write radio registers
radio reset | radio sleep       - hardware reset / warm radio sleep
radio diag                      - dump GPIO levels and last 16 SPI transfers, then reinitialize
```

`power` settings work in every mode and are saved to `/settings.conf`; saving
restarts an active mesh protocol. `wfi` stops the core clocks while a core has
no work; `deep` also gates the peripheral clocks that are not needed while both
cores sleep (USB, timer, GPIO/SIO and PIO keep running, a 1 ms timer wakes core
0 for the FreeRTOS tick). `deep` starts only 10 s after USB has been configured
and falls back to `wfi` while the bus is unconfigured or suspended, so the
host can always enumerate the device. USB stays connected in every mode.

Measured module current with USB connected (the receive front-end LNA/PA rail
is separate and not included):

| Meshtastic, receiving | `off` | `wfi` | `deep` |
|---|---|---|---|
| 150 MHz | 31.1 mA | 24.5 mA | 21.0 mA |
| 48 MHz | 17.9 mA | 15.9 mA | 15.4 mA |

At 48 MHz with `deep`: `raw` with the SX1262 asleep 7.5 mA (RP2350 and USB),
SX1262 in standby 8.1 mA, continuous receive 13.3 mA, Meshtastic 15.4 mA,
MeshCore 15.7 mA.

Numbers accept decimal, `0x` hex and `0b` binary forms. `gpio` names are
`sx_nrst`, `fe`, `lna`, `filter_a`, `filter_b`, `sx_busy`, `sx_dio1` and
`led_tx`; outputs take a value and inputs are read-only. The `radio` and `gpio`
commands are refused while a mesh protocol is active; switch to `mode raw`
first.

`radio set` common parameters: `modem <lora|fsk>`, `freq`, `power`, `preamble`,
`fixed`, `payload_len`, `ramp`, `rx_gain <normal|boost>`. LoRa parameters: `sf`,
`bw`, `cr` (5..8), `ldro`, `sw`, `lcrc`, `implicit`, `iq`, `symb_timeout`.
GFSK parameters: `bitrate`, `dev`, `rxbw`, `shaping`, `preamble_detect`, `sync`,
`crc`, `crc_seed`, `crc_poly`, `whitening`, `whitening_seed`. Changing `modem`
resets the parameters to that modem's defaults and keeps the frequency. Fixed
hardware settings (TCXO voltage/delay, regulator mode, DIO2 TX enable, PA
configuration and fallback mode) are not settable from the host; they live in
`board_config.h`.

## MeshCore mode

The MeshCore service runs the upstream companion application on core 1:

- Official `meshcore-dev/MeshCore` submodule at `firmware/lib/meshcore`, with
  its dependencies (`littlefs`, `cayennelpp`, `base64`, `crypto`) as unmodified
  submodules.
- `applications/services/meshcore/app/` contains the glue:
  `meshcore_app.cpp` constructs `DataStore`/`MyMesh` and the companion
  interfaces; `FlipperLoraModuleBoard` is the minimal board adapter; `target.h`
  and `target.cpp` use MeshCore's upstream `CustomSX1262` and
  `CustomSX1262Wrapper` built on the shared `lib/radio_shim` facade. `target.cpp`
  constructs the `ArduinoHal`/`Module`/`CustomSX1262`/`CustomSX1262Wrapper`
  object graph with `RADIOLIB_NC` pins, implements `radio_init()` with
  `radio.std_init()` and creates new identities with `RadioNoiseListener`.
- `meshcore_core` is the static library built from the upstream MeshCore core,
  companion app, `src/helpers/radiolib/RadioLibWrappers.cpp` and its dependencies;
  the submodule stays unmodified.
- `meshcore_service.c` exports `meshcore_service_app` as a `MeshBackendApp` with
  `.fs_root = "/meshcore"` and `.uses_radio = true`. MeshCore files live under
  `/meshcore` in the shared littlefs partition.
- In `meshcore` mode, `Mesh Console` is the MeshCore companion serial console
  (framed binary companion protocol). There is no BLE or other radio interface.
- `MeshApp` is created once and kept across protocol restarts: MeshCore
  allocates its millisecond clock and packet pool with `new` and never frees
  them, so deleting it would leak them on every restart.

## Meshtastic mode

The Meshtastic service runs a headless Meshtastic firmware build on core 1:

- Official `meshtastic/firmware` release submodule at `firmware/lib/meshtastic`
  pinned to `v2.7.26.54e0d8d`, together with its pinned dependency
  `ArduinoThread` at `firmware/lib/ArduinoThread`.
- RadioLib is not a submodule or dependency. Upstream `RadioLibInterface` and
  `SX126xInterface` compile unchanged against the shared RadioLib-compatible
  facade in `firmware/lib/radio_shim/RadioLib.{h,cpp}`.
- The firmware is built as the `meshtastic_core` static library with the
  headless RP2350 core only: no screen, GPS, I2C, Bluetooth, Wi-Fi, MQTT,
  telemetry sensors or optional modules. Admin, node info, routing, text
  message and traceroute modules remain available for serial configuration,
  messaging and route discovery.
- `applications/services/meshtastic/app/{variant.h,architecture.h,meshtastic_app.cpp,meshtastic_radio_impl.cpp}`
  define the Flipper LoRa Module variant and platform glue. Core 1 has no pin
  mappings: `variant.h` uses a not-connected sentinel and leaves
  `SX126X_RXEN`/`SX126X_TXEN` undefined; `meshtastic_app.cpp` runs upstream
  `setup()`/`loop()` on core 1 and supplies RP2350 hooks (MAC address, random
  seed, power HAL, buzzer stubs) without touching board GPIOs.
- `meshtastic_service.c` exports `meshtastic_service_app` as a `MeshBackendApp`
  with `.fs_root = "/meshtastic"` and `.uses_radio = true`. Meshtastic files
  appear under `/meshtastic` in the shared littlefs partition.
- In `meshtastic` mode, `Mesh Console` carries Meshtastic's framed protobuf
  PhoneAPI console. There is no BLE, Wi-Fi or GPS enabled in this build.
- Upstream `setup()` runs once per boot; later starts only re-initialize the
  radio interface, after unsubscribing its observers so they are not
  registered twice.
- Closing the `Mesh Console` port ends the PhoneAPI session, so packets
  received while no client is connected stay queued for the next one.
- PKI is enabled (`KeyVerificationModule`): encrypted direct messages work
  with stock nodes.
- Traceroute is enabled (`TraceRouteModule`): the node answers traceroute
  requests, relays them and records SNR per hop, and a client can run one
  from the node.

## Known issues

- RSSI is not corrected for the receive LNA gain: with the LNA on, reported
  RSSI is about 20 dB high (SNR is not affected).
- `BOARD_RADIO_FE_GAIN_DB` is 0, so the transmit front-end gain is not
  subtracted: a protocol may request up to +22 dBm on the SX1262 and the power
  at the antenna is higher than the requested value.
- A debugger reset (`SYSRESETREQ`) does not clear the `deep` clock gating; clear
  `CLOCKS_SLEEP_EN0/1` (0x400100b4/0x400100b8) before `reset run`. Firmware
  reboots go through the watchdog and are not affected.

## Building

Prerequisites: pico-sdk 2.2.0 with the ARM toolchain 14_2_Rel1 (via
`PICO_SDK_PATH` or the pico-vscode setup), CMake and Ninja. Protobuf bindings
are checked in; regeneration needs `protoc`, the nanopb generator and Python 3
with the `protobuf` package.

```sh
git submodule update --init --recursive
cd firmware
cmake -G Ninja -S . -B build
ninja -C build
```

The resulting image is `firmware/build/flipperone_radio_modem.uf2`. Flash it via
the RP2350 USB BOOTSEL drive (drag-and-drop or `picotool load -x`).

To regenerate protobuf bindings after editing `protobuf/radio_modem.proto`, run
`firmware/scripts/gen_proto.sh`; it updates `firmware/lib/protobuf/` and
`flipper_apps/common/radiomodem/generated/`.

## Testing

The C unit tests run on the device from the main CLI:

```
unit_tests
```

The suites live in `firmware/applications/debug/unit_test_app/` and cover COBS,
CRC-16, RPC framing, the SX1262 driver against a mock SPI bus, the hop sequence,
board/radio limits, front-end filter selection, the noise-floor window,
protobuf roundtrips, the IPC transport, the Arduino shim, core 1 launch/shared
heap/FS execution and the Meshtastic service descriptor. The SX1262 suite uses a
mock bus and does not touch the real radio, so `unit_tests` is safe to run on a
live device.

Host-side Python tests use a fake device on a pty and stay on the host:

```sh
pip install protobuf pyserial pytest
python -m pytest firmware/tests/python
```

## Host applications

See [flipper_apps/README.md](flipper_apps/README.md):

- `flipper_apps/common/radiomodem/` - shared Python framing, transport and
  `RadioModemClient` RPC library with generated protobuf bindings.
- `flipper_apps/radio_sniffer/` - listen to all packets on a channel.
- `flipper_apps/ptt_radio/` - Rust PTT voice radio: Codec2/Opus over RPC,
  curses TUI and Flipper One UI.
- `flipper_apps/meshcore_companion/` - MeshCore companion app for the Flipper
  One panel, with the modem in `meshcore` mode: channels, contacts, direct
  messages, repeater and room server management, node settings.
- `flipper_apps/meshtastic_companion/` - Meshtastic client app for the Flipper
  One panel, with the modem in `meshtastic` mode: messages, nodes with
  traceroute, channels, node and module settings.
- `flipper_apps/common/radio_panel/` and `flipper_apps/common/radio_apps/` -
  Rust shared by the panel apps: the modem's USB ports and CLI, text in every
  script (GNU Unifont), menu navigation, and finding the other radio apps.

The panel apps use the modem one at a time. Each app puts the modem in its own
mode with the CLI `mode` command as it starts. An app started while another
one holds the modem says so, and Ok closes the other app. When another app
switches the modem away from a running app, that app says so and Ok switches
the modem back.

## License

GPLv3, see [LICENSE.txt](LICENSE.txt).

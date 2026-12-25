# Flipper One LoRa Module

Firmware for the **Flipper One LoRa Module** (`flipperone-lora`), an RP2350 + SX1262 USB LoRa module.

Its primary job is running a mesh protocol on the second core — **MeshCore** or **Meshtastic** — with the matching app on the Flipper One. Core 0 owns USB, the radio, the shared filesystem and flash, and serves the active protocol over IPC. A raw SX1262 mode remains available as a secondary interface for direct radio control: PTT Radio, packet sniffing, diagnostics and development.

The firmware uses pico-sdk + FreeRTOS behind the `furi_*` wrappers: services live in `applications/services`, HAL in `targets/<target>/furi_hal`, and drivers in `lib/drivers`.

## Modes

The module runs one of three mutually exclusive modes, selected on the main CLI (CDC 1). There is no RPC request for changing modes.

```
mode meshcore
mode meshtastic
mode raw                # leave mesh mode, use the direct radio interface
mode                    # print mode and backend state
```

| Mode | Core 1 | Mesh Console (CDC 2) | Direct radio access (RPC/CLI) |
| --- | --- | --- | --- |
| `meshcore` | Upstream MeshCore companion | MeshCore companion serial console | blocked |
| `meshtastic` | Headless Meshtastic firmware | Meshtastic PhoneAPI console | blocked |
| `raw` | idle | idle | available |

- Core 0 keeps ownership of USB, the SX1262, the filesystem and flash in every mode; core 1 protocol code never touches board pins or GPIOs.
- `mode` waits until the protocol on core 1 is ready. Switching stops the active protocol first; `mode raw` returns the radio to the direct service and restores direct RPC/CLI access.
- In a mesh mode the main CLI refuses `radio` and `gpio` commands. RPC accepts only `ping`, `get_device_info`, `set_stats_period` and `bootloader`; other requests return `STATUS_BUSY`.
- The selected mode, direct-mode radio configuration, front-end overrides and power settings are stored in `/settings.conf` on the shared littlefs partition and restored at boot. A missing or invalid mode selects `raw`. Settings are written only while core 1 is stopped, so a protocol restart (for example Meshtastic's reboot after a settings change) returns to the same mode.
- Panel apps set their mode through the CLI when starting. Only one panel app uses the module at a time; an app started while another holds it says so, and Ok closes the other app.

## Hardware

- RP2350 + SX1262, 1.8 V TCXO supplied from DIO3, DIO2 driving the TX enable.
- 2 MB QSPI flash: the lower part holds the firmware, the upper 1 MB at `0x100000` is the shared littlefs partition.
- Three USB CDC interfaces (RPC, CLI, Mesh Console). USB is the host data connection; a debug log UART is available on GPIO 17 (PIO UART, 230400 8N1, transmit only).
- Board-level options live in `firmware/targets/f170/config/board_config.h`: TCXO, DIO2 RF switch, PA settings, fallback mode, 150..960 MHz and -9..+22 dBm limits, front-end gain, and the SX1262 register 0x8B5 RX sensitivity patch (`BOARD_SX1262_RX_SENSITIVITY_PATCH`).
- Pins are defined in `firmware/targets/f170/furi_hal/furi_hal_resources_pins.c` and owned by core 0.

| Signal | GPIO |
| --- | --- |
| UART0 TX/RX (reserved) | 0 / 1 |
| Debug console TX (PIO UART, 230400 8N1) | 17 |
| SX1262 NRST / BUSY / DIO1 | 2 / 4 / 5 |
| RX front-end enable (active high) | 6 |
| LNA enable (active low) | 7 |
| RX filter select A (low bit) / B (high bit) | 9 / 8 |
| SX1262 SCK / MOSI / MISO (SPI1) | 10 / 11 / 12 |
| SX1262 NSS | 13 |
| TX/status LED (active high) | 15 |

The core 0 `radio_frontend` service handles the receive front-end: FE power is high during TX/RX, the LNA is enabled only while receiving, and the filter lines select isolate, 915 MHz, 868 MHz or bypass. The default filter follows the carrier (868 MHz: 855.5..880.5 MHz; 915 MHz: 902.5..927.5 MHz; otherwise bypass); `radio frontend` can override it in raw mode.

## USB interfaces

Each CDC function has control/data interface strings and an Interface Association string with non-zero string indexes. Pick ports by interface name (for example `/sys/class/tty/ttyACM*/device/interface` on Linux), not by `/dev/ttyACM*` enumeration order.

| CDC | Interface strings | Purpose |
| --- | --- | --- |
| 0 | `Radio Modem RPC` / `Radio Modem RPC Data` | COBS + CRC-16 protobuf RPC (direct radio in `raw`; limited allowlist in mesh modes) |
| 1 | `Radio Modem CLI` / `Radio Modem CLI Data` | Main CLI, including `mode` and `power` |
| 2 | `Mesh Console` / `Mesh Console Data` | MeshCore companion console, Meshtastic PhoneAPI console, or idle in `raw` |

## Architecture

```
firmware/
  applications/services/
    usb/ radio/ rpc/ cli/ notification/
    mesh_backend/       core 0 IPC, core 1 launch/reset, radio/FS/flash servers, settings
    meshcore/ meshtastic/  app descriptors and core 1 glue
  applications/debug/unit_test_app/
  lib/
    drivers/sx1262/     transport-agnostic SX1262 driver
    radio_shim/         shared RadioLib-compatible facade over the radio IPC
    arduino/            minimal Arduino compatibility layer for core 1
    meshcore/ meshtastic/  upstream protocol submodules (unmodified)
    corelibs/ freertos/ protobuf/ framing/ tusb/ uart_pio/ ...
  targets/f170/         board config, HAL, BSP and pin resources
  scripts/gen_proto.sh
  tests/python/
protobuf/radio_modem.proto   host RPC schema
flipper_apps/                panel apps and raw-mode tools
```

- **Core 0** runs the FreeRTOS services: `RadioSrv` owns the SX1262 and DIO1, `RpcSrv` serves CDC 0, the CLI serves CDC 1, `NotificationSrv` drives the status LED, and `MeshBackendSrv` launches/resets core 1 and serves its radio, filesystem and flash requests. All littlefs and flash access stays on core 0.
- **Core 1** is bare metal with a 24 KB stack and the Arduino shim. It shares the Furi heap with core 0 through a HAL spinlock, has no GPIO/pin access, and communicates over the shared IPC mailbox and SIO FIFO (radio events and idle wake-up).
- **Shared RadioLib facade**: `lib/radio_shim/RadioLib.{h,cpp}` implements the RadioLib surface used by upstream MeshCore and Meshtastic; no RadioLib submodule is compiled. Protocol configuration is pushed to core 0 before RX/TX; the SX1262 driver applies the 0x8B5 sensitivity patch after calibration in every mode.
- **Filesystem**: one 1 MB littlefs partition is shared by the protocol apps, each rooted at `/meshcore` or `/meshtastic`; the FS server rejects `..` traversal and scopes `LittleFS.format()` to the active app's root. `/settings.conf` sits at the partition root and is a binary `DeviceSettings` protobuf (`version`, `mode`, `radio`, `frontend`, `power`). Flash writes park core 1 safely because the firmware executes from XIP flash.

## Raw modem mode

`raw` turns the radio service into a direct USB ↔ SX1262 interface: the host selects modulation, frequency, TX power, packet format, registers and RF test modes; payload bytes pass through unchanged.

RPC uses `protobuf/radio_modem.proto` (proto3), framed as:

```
[COBS(pb_bytes(Frame) || crc16_le) || 0x00]
```

`Frame` carries `Request`, `Response` (matched by id) or `Event` (`RxPacket`, `TxDone`, `stats`). Requests cover `ping`, `get_device_info`, radio config get/set, `send`, `rx_start`/`rx_stop`, `get_stats`/`reset_stats`, `set_stats_period`, register read/write, `reset_radio`, `sleep` and `bootloader`. `DeviceInfo` exposes the firmware version/hash, target, chip UID, capabilities and the board TX window. `Send` accepts 1..255 bytes with an 8-packet TX queue; `RxStart` supports a timeout and single-shot mode; periodic stats are droppable and `GetStats` polls on demand. LoRa and GFSK parameters, noise-floor measurement, raw register access and CW/preamble test modes are available through RPC and the CLI. GFSK hardware addressing is left to the host.

Main CLI commands (run `help` or `radio set` for details):

```
mode [meshcore|meshtastic|raw]
bootloader
power [clock <48|150> | sleep <off|wfi|deep>]
gpio <pin_name> [0|1]          # raw mode only
unit_tests
radio info | get | set | send <hex> | rx [start|stop] | noise
radio test <cw|preamble|stop>
radio frontend [on|off|auto|lna ...|filter ...]
radio regs read <addr> [len] | write <addr> <hex>
radio reset | sleep | diag
```

`power` settings work in every mode and are saved to `/settings.conf`; saving restarts an active mesh protocol. `wfi` stops idle core clocks, while `deep` also gates unused peripheral clocks (USB, timers, GPIO/SIO and PIO stay available; `deep` starts 10 s after USB configuration and falls back to `wfi` when USB is suspended). Direct-mode radio settings and `radio frontend` overrides are also saved automatically.

## MeshCore mode

- Runs the unmodified `meshcore-dev/MeshCore` companion firmware on core 1 (`firmware/lib/meshcore`), built on the shared RadioLib facade and the core 0 radio/filesystem IPC.
- `Mesh Console` (CDC 2) is the MeshCore companion serial console; protocol traffic is handled by the upstream companion application.
- App data lives under `/meshcore` in the shared littlefs partition.
- No BLE or other radio interface is exposed. The `MeshApp` object is created once and kept across protocol restarts because MeshCore's clock and packet pool are never freed.

## Meshtastic mode

- Runs headless Meshtastic firmware `v2.7.26.54e0d8d` (`firmware/lib/meshtastic`, with pinned `ArduinoThread`) on core 1, using the shared RadioLib facade instead of RadioLib.
- `Mesh Console` carries the framed protobuf PhoneAPI stream. Closing the port ends the PhoneAPI session; packets received without a client stay queued for the next one.
- App data lives under `/meshtastic` in the shared littlefs partition.
- Headless build: no screen, GPS, I2C, Bluetooth, Wi-Fi, MQTT or telemetry sensors. Admin, node info, routing, text messaging, PKI (`KeyVerificationModule`) and traceroute (`TraceRouteModule`) are enabled.
- No BLE, Wi-Fi or GPS is available in this build.

## Known limitations

- RSSI is not corrected for the receive LNA gain: with the LNA on, reported RSSI is about 20 dB high; SNR is not affected.
- `BOARD_RADIO_FE_GAIN_DB` is 0, so the transmit front-end gain is not subtracted: a protocol may request up to +22 dBm on the SX1262 and the power at the antenna is higher than the requested value.
- A debugger reset (`SYSRESETREQ`) does not clear the `deep` clock gating; clear `CLOCKS_SLEEP_EN0/1` before `reset run`. Firmware reboots use the watchdog and are unaffected.

## Building

Requires pico-sdk 2.2.0 with the ARM toolchain 14_2_Rel1 (`PICO_SDK_PATH` or the pico-vscode setup), CMake and Ninja. Protobuf bindings are checked in; regenerating them requires `protoc`, the nanopb generator and Python 3 with `protobuf`.

```sh
git submodule update --init --recursive
cd firmware
cmake -G Ninja -S . -B build
ninja -C build
```

Flash the resulting `.uf2` from `firmware/build/` through the RP2350 USB BOOTSEL drive (drag-and-drop or `picotool load -x`). To regenerate protobuf bindings after editing `protobuf/radio_modem.proto`, run `firmware/scripts/gen_proto.sh`; it updates `firmware/lib/protobuf/` and `flipper_apps/common/radiomodem/generated/`.

## Testing

Run the on-device unit tests from the main CLI:

```
unit_tests
```

They cover COBS, CRC-16, RPC framing, the SX1262 driver on a mock SPI bus, board/radio limits, front-end filters, noise-floor measurement, protobuf roundtrips, IPC, the Arduino shim, core 1 heap/FS execution and the Meshtastic service descriptor. The SX1262 tests use a mock bus, so `unit_tests` is safe on a live device.

Host-side Python tests use a fake device on a pty:

```sh
pip install protobuf pyserial pytest
python -m pytest firmware/tests/python
```

## Host applications

See [flipper_apps/README.md](flipper_apps/README.md).

- **Primary panel apps:** `flipper_apps/meshcore_companion/` (MeshCore companion) and `flipper_apps/meshtastic_companion/` (Meshtastic client), both for the Flipper One panel.
- **Raw-mode tools:** `flipper_apps/ptt_radio/` (Codec2/Opus PTT voice radio with TUI and Flipper One app) and `flipper_apps/radio_sniffer/` (packet sniffer).
- **Shared libraries:** `flipper_apps/common/radiomodem/` (Python RPC client), `common/radio_panel/` (panel rendering, serial ports and text), `common/radio_apps/` (app coordination and modem mode).

The mesh apps take turns using the module: each sets its mode through the CLI at startup, and when another app holds the module the app shows the conflict and Ok closes the other app.

## License

GPL-3.0, see [LICENSE.txt](LICENSE.txt).

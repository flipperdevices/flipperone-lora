/*
 * Meshtastic architecture definitions for the Flipper One LoRa radio module.
 *
 * ARCH_RP2040 selects the RP2xxx platform branches in the upstream code while
 * all optional hardware (screen, GPS, I2C, telemetry, Bluetooth, Wi-Fi)
 * stays disabled: the protocol runs on core 1 behind the Arduino shim and
 * uses only the SX1262 through the radio shim IPC.
 */
#pragma once

#define ARCH_RP2040 1

#define HW_VENDOR meshtastic_HardwareModel_PRIVATE_HW

#define xPortInIsrContext() (0)

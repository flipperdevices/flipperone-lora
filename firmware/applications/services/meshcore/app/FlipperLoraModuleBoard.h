#pragma once

#include <Arduino.h>
#include <MeshCore.h>
#include <helpers/KeyValueStore.h>

/*
 * Flipper LoRa Module
 *
 *   MCU   : RP2350A, Cortex-M33, 2 MB QSPI flash
 *   Radio : SX1262, 1.8 V TCXO fed from DIO3, DIO2 drives the TX enable
 *   Host  : USB CDC only (the module is a Flipper One accessory)
 *   Sense : none - no battery divider, no I2C devices, no button
 *
 *   The radio chip, its SPI/control lines and the receive front-end (FE
 *   power, LNA enable, filter select A/B, TX LED) are owned and driven by the
 *   core 0 radio service. Core 1 only sends high-level radio IPC operations;
 *   it has no pin mappings for them. See
 *   targets/f170/furi_hal/furi_hal_resources_pins.c and
 *   applications/services/radio/radio_frontend.c on core 0.
 *
 *   The receive front-end carries both directions: the transmit path goes
 *   through it too and DIO2 only keys the PA, so the FE power line is high
 *   while the chip transmits or receives. The LNA is a receive amplifier and
 *   is enabled only while receiving, with an ACTIVE LOW line (0 switches it
 *   on). The filter lines always carry a code - they select a path, not a
 *   power; A is the low bit of it, B the high one.
 *
 *   Band code: 00 isolate (nothing configured), 01 915 MHz, 10 868 MHz,
 *   11 bypass. The code follows the carrier - each filter covers a band, a
 *   carrier outside both bands takes the bypass.
 *
 *   GP4/GP5 are BUSY/DIO1, so this variant never calls Wire.begin(): the core
 *   would map I2C onto those pins by default. There is no I2C device on the
 *   module, so no RTC is discovered either.
 */

class FlipperLoraModuleBoard : public mesh::MainBoard {
protected:
  uint8_t startup_reason;

public:
  void begin();
  uint8_t getStartupReason() const override { return startup_reason; }

  void attachDynamicPrefs(KeyValueStore* prefs) { }  // no-op, nothing to tune at runtime

  // Powered from the host over USB, there is nothing to measure
  uint16_t getBattMilliVolts() override { return 0; }

  const char* getManufacturerName() const override { return "Flipper LoRa Module"; }

  void reboot() override { rp2040.reboot(); }
};

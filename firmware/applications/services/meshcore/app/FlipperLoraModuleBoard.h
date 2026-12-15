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
 *   SX1262        GPIO    RP2354A function
 *   -----------   -----   --------------------
 *   NRESET          2     free
 *   BUSY            4     free
 *   DIO1 / IRQ      5     free
 *   SCK            10     SPI1 SCK
 *   MOSI           11     SPI1 TX
 *   MISO           12     SPI1 RX
 *   NSS            13     SPI1 CSn
 *   TX LED         15     active high
 *
 *   Receive front-end. It carries both directions: the transmit path goes
 *   through it too and DIO2 only keys the PA, so the FE power line is high
 *   while the chip transmits or receives. The LNA is a receive amplifier and
 *   is enabled only while receiving, with an ACTIVE LOW line (0 switches it
 *   on). The filter lines always carry a code - they select a path, not a
 *   power; A is the low bit of it, B the high one.
 *
 *   FE power        6     active high, front-end supply, TX and RX
 *   LNA enable      7     active LOW, receive only
 *   Filter select A 9     bit 0 of the band code
 *   Filter select B 8     bit 1 of the band code
 *
 *   Band code: 00 isolate (nothing configured), 01 915 MHz, 10 868 MHz,
 *   11 bypass. The code follows the carrier - each filter covers a band, a
 *   carrier outside both bands takes the bypass.
 *
 *   GP4/GP5 are BUSY/DIO1, so this variant never calls Wire.begin(): the core
 *   would map I2C onto those pins by default. There is no I2C device on the
 *   module, so no RTC is discovered either.
 */

// Band edges of the two receive filters, MHz
#define RADIO_FILTER_868_MIN_MHZ    855.5f
#define RADIO_FILTER_868_MAX_MHZ    880.5f
#define RADIO_FILTER_915_MIN_MHZ    902.5f
#define RADIO_FILTER_915_MAX_MHZ    927.5f

class FlipperLoraModuleBoard : public mesh::MainBoard {
protected:
  uint8_t startup_reason;

  void setFilterCode(uint8_t code);
  void setFrontEndPowered(bool powered);
  void setLnaEnabled(bool enabled);

public:
  void begin();
  uint8_t getStartupReason() const override { return startup_reason; }

  void attachDynamicPrefs(KeyValueStore* prefs) { }  // no-op, nothing to tune at runtime

  // Carrier, MHz. Called by the wrapper whenever MeshCore (re)configures the
  // radio, which is what moves the receive filter.
  void setCarrierFrequency(float freq_mhz);

  void onBeforeTransmit() override;
  void onAfterTransmit() override;

  // Powered from the host over USB, there is nothing to measure
  uint16_t getBattMilliVolts() override { return 0; }

  const char* getManufacturerName() const override { return "Flipper LoRa Module"; }

  void reboot() override { rp2040.reboot(); }
};

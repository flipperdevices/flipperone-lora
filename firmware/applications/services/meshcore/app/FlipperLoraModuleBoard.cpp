#include "FlipperLoraModuleBoard.h"

#include <Arduino.h>

// Filter select codes: bit 0 is select line A, bit 1 is line B
#define FILTER_ISOLATE    0x00
#define FILTER_915        0x01
#define FILTER_868        0x02
#define FILTER_BYPASS     0x03

void FlipperLoraModuleBoard::setFilterCode(uint8_t code) {
  digitalWrite(P_LORA_FILTER_A, (code & 0x01) ? HIGH : LOW);
  digitalWrite(P_LORA_FILTER_B, (code & 0x02) ? HIGH : LOW);
}

// Front-end power, active high. The front-end carries both directions - the
// transmit path runs through it too and DIO2 only keys the PA - so this stays
// on while the chip transmits as well.
void FlipperLoraModuleBoard::setFrontEndPowered(bool powered) {
  digitalWrite(P_LORA_FE_EN, powered ? HIGH : LOW);
}

// LNA enable, active LOW: 0 switches the amplifier on. It is a receive part,
// so it is only on while the chip receives.
void FlipperLoraModuleBoard::setLnaEnabled(bool enabled) {
  digitalWrite(P_LORA_LNA_EN, enabled ? LOW : HIGH);
}

void FlipperLoraModuleBoard::begin() {
  startup_reason = BD_STARTUP_NORMAL;

  pinMode(P_LORA_FE_EN, OUTPUT);
  pinMode(P_LORA_LNA_EN, OUTPUT);
  pinMode(P_LORA_FILTER_A, OUTPUT);
  pinMode(P_LORA_FILTER_B, OUTPUT);

  // front-end off, LNA off, input isolated until a carrier is configured
  setLnaEnabled(false);
  setFrontEndPowered(false);
  setFilterCode(FILTER_ISOLATE);

  pinMode(P_LORA_TX_LED, OUTPUT);
  digitalWrite(P_LORA_TX_LED, LOW);

  delay(10);  // give the SX1262 some time to power up
}

void FlipperLoraModuleBoard::setCarrierFrequency(float freq_mhz) {
  if (freq_mhz >= RADIO_FILTER_868_MIN_MHZ && freq_mhz <= RADIO_FILTER_868_MAX_MHZ) {
    setFilterCode(FILTER_868);
  } else if (freq_mhz >= RADIO_FILTER_915_MIN_MHZ && freq_mhz <= RADIO_FILTER_915_MAX_MHZ) {
    setFilterCode(FILTER_915);
  } else {
    setFilterCode(FILTER_BYPASS);
  }

  // the radio is configured from here on, so the front-end may come up
  setFrontEndPowered(true);
  setLnaEnabled(true);
}

void FlipperLoraModuleBoard::onBeforeTransmit() {
  digitalWrite(P_LORA_TX_LED, HIGH);

  // the PA path needs the front-end rail, but nothing may feed the LNA
  setLnaEnabled(false);
  setFrontEndPowered(true);
}

void FlipperLoraModuleBoard::onAfterTransmit() {
  digitalWrite(P_LORA_TX_LED, LOW);

  setFrontEndPowered(true);
  setLnaEnabled(true);
}

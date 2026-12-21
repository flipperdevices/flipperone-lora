/*
 * Meshtastic board variant for the Flipper One LoRa radio module.
 *
 * The SX1262, SPI bus, DIO1 and the receive front-end / TX LED are owned and
 * driven by the core 0 radio service; core 1 only sends high-level radio IPC
 * operations and has no GPIO pin assignments.  Meshtastic's upstream board
 * glue still expects the LORA_* / SX126X_* names at compile time, so they are
 * mapped to the "not connected" sentinel.  RadioLib shim sets the DIO1
 * callback without a core 1 pin, and SX126X_RXEN/TXEN are intentionally left
 * undefined so upstream does not drive an RF switch from core 1.
 */
#pragma once

#define MESHTASTIC_PIN_NC 0xFFFFFFFFu

#define PRIVATE_HW 1
#define USE_SX1262 1
#define USERPREFS_TZ_STRING "GMT0"

#define LORA_SCK MESHTASTIC_PIN_NC
#define LORA_MISO MESHTASTIC_PIN_NC
#define LORA_MOSI MESHTASTIC_PIN_NC
#define LORA_CS MESHTASTIC_PIN_NC
#define LORA_RESET MESHTASTIC_PIN_NC
#define LORA_DIO1 MESHTASTIC_PIN_NC
#define LORA_DIO2 MESHTASTIC_PIN_NC
#define LORA_DIO0 MESHTASTIC_PIN_NC

#define SX126X_CS LORA_CS
#define SX126X_DIO1 LORA_DIO1
#define SX126X_BUSY MESHTASTIC_PIN_NC
#define SX126X_RESET LORA_RESET
#define SX126X_DIO2_AS_RF_SWITCH 1
#define SX126X_DIO3_TCXO_VOLTAGE 1.8f

#define HAS_BUTTON 0
#define HAS_TELEMETRY 0
#define HAS_SCREEN 0
#define HAS_WIRE 0
#define HAS_SENSOR 0
#define HAS_RADIO 1
#define HAS_GPS 0
#define HAS_WIFI 0
#define HAS_ETHERNET 0
#define HAS_BLUETOOTH 0
#define HAS_TFT 0

/**
 * @file target.h
 * @brief MeshCore target definitions for the FlipperOne Radio Modem
 *
 * This header is picked up by MeshCore's <target.h> include.  The SX1262 is
 * operated by our driver on core 0 through the MeshCore IPC API; no RadioLib
 * types or wrappers are involved.
 */
#pragma once

/* Radio pins: must be visible before any MeshCore / board header */
#ifndef P_LORA_NSS
#define P_LORA_NSS    13
#define P_LORA_SCLK   10
#define P_LORA_MOSI   11
#define P_LORA_MISO   12
#define P_LORA_DIO_1  5
#define P_LORA_BUSY   4
#define P_LORA_RESET  2
#define P_LORA_FE_EN  6
#define P_LORA_LNA_EN 7
#define P_LORA_FILTER_A 9
#define P_LORA_FILTER_B 8
#define P_LORA_TX_LED 15
#endif

/* SX1262 module configuration (matches the Flipper LoRa Module variant) */
#ifndef SX126X_DIO2_AS_RF_SWITCH
#define SX126X_DIO2_AS_RF_SWITCH true
#endif
#ifndef SX126X_DIO3_TCXO_VOLTAGE
#define SX126X_DIO3_TCXO_VOLTAGE 1.8f
#endif
#ifndef SX126X_CURRENT_LIMIT
#define SX126X_CURRENT_LIMIT     140
#endif
#ifndef SX126X_RX_BOOSTED_GAIN
#define SX126X_RX_BOOSTED_GAIN   1
#endif
#ifndef SX126X_REGISTER_PATCH
#define SX126X_REGISTER_PATCH    1
#endif

#ifndef USE_SX1262
#define USE_SX1262
#endif

#include <helpers/ArduinoHelpers.h>
#include <helpers/SensorManager.h>
#include "FlipperLoraModuleBoard.h"
#include "meshcore_radio_wrapper.h"

extern FlipperLoraModuleBoard board;
extern FlipperLoraModuleWrapper radio_driver;
extern VolatileRTCClock rtc_clock;
extern SensorManager sensors;

bool radio_init(void);
mesh::LocalIdentity radio_new_identity(void);

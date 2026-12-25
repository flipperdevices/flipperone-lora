/**
 * @file target.h
 * @brief MeshCore target definitions for the Flipper One LoRa Module
 *
 * This header is picked up by MeshCore's <target.h> include.  The SX1262 is
 * operated by our driver on core 0 through the shared RadioLib-compatible
 * facade (lib/radio_shim) and the MeshCore IPC API.
 */
#pragma once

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

#ifndef RADIOLIB_STATIC_ONLY
#define RADIOLIB_STATIC_ONLY 1
#endif
#include <RadioLib.h>
#include <helpers/radiolib/RadioLibWrappers.h>
#include <helpers/radiolib/CustomSX1262Wrapper.h>

#include "FlipperLoraModuleBoard.h"

extern FlipperLoraModuleBoard board;
extern CustomSX1262Wrapper radio_driver;
extern VolatileRTCClock rtc_clock;
extern SensorManager sensors;

bool radio_init(void);
mesh::LocalIdentity radio_new_identity(void);

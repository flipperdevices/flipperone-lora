/**
 * @file mesh_settings.h
 * @brief Device settings persisted in a binary protobuf file
 *
 * /settings.conf at the root of the shared littlefs partition holds a binary
 * flipperone.radio_modem.DeviceSettings protobuf message:
 *
 *   version  = 1
 *   mode     = raw | meshcore | meshtastic
 *   radio    = RadioConfig
 *   frontend = FrontendConfig (front-end/LNA modes and filter selection)
 *
 * The file is read at boot and written only from core 0 while the protocol
 * core is stopped.
 */
#pragma once

#include <stdbool.h>
#include <furi_hal_power.h>

#include <radio/radio_frontend.h>
#include <sx1262/sx1262.h>

#ifdef __cplusplus
extern "C" {
#endif

#define MESH_SETTINGS_PATH "/settings.conf"
#define MESH_SETTINGS_VERSION 1U

typedef enum {
    MeshModeRaw = 0,
    MeshModeMeshcore = 1,
    MeshModeMeshtastic = 2,
} MeshMode;

/** Allocate the settings lock. Called from the radio service before its first
 * read of /settings.conf. */
void mesh_settings_init(void);

/** Read the stored mode. Missing file or invalid value maps to MeshModeRaw. */
MeshMode mesh_settings_mode_load(void);

/** Persist a mode to the device settings file. No-op when unchanged. */
bool mesh_settings_mode_save(MeshMode mode);

/** Read the stored radio configuration. */
bool mesh_settings_radio_load(Sx1262Config* config);

/** Persist the radio configuration. */
bool mesh_settings_radio_save(const Sx1262Config* config);

/** Read the stored front-end modes and filter selection. */
bool mesh_settings_frontend_load(
    RadioFrontendMode* fe_mode,
    RadioFrontendMode* lna_mode,
    bool* filter_auto,
    RadioFrontendFilter* filter);

/** Persist the front-end modes and filter selection. */
/** Idle sleep mode and core clock (0 MHz = board default); false when nothing is stored */
bool mesh_settings_power_load(FuriHalPowerIdle* idle, uint32_t* clock_mhz);

bool mesh_settings_power_save(FuriHalPowerIdle idle, uint32_t clock_mhz);

bool mesh_settings_frontend_save(
    RadioFrontendMode fe_mode,
    RadioFrontendMode lna_mode,
    bool filter_auto,
    RadioFrontendFilter filter);

#ifdef __cplusplus
}
#endif

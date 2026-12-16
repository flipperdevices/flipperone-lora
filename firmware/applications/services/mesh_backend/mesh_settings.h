/**
 * @file mesh_settings.h
 * @brief Device settings persisted in a dedicated littlefs file
 *
 * Settings live in "/settings.conf" at the root of the shared littlefs
 * partition, outside every protocol app's fs_root. The file is plain
 * key=value text; currently it stores the selected modem mode:
 *
 *   mode=raw|meshcore|meshtastic
 *
 * Read at boot (never formatting the filesystem just to read), written only
 * from core 0 while the protocol core is stopped.
 */
#pragma once

#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

#define MESH_SETTINGS_PATH "/settings.conf"

typedef enum {
    MeshModeRaw = 0,
    MeshModeMeshcore = 1,
    MeshModeMeshtastic = 2,
} MeshMode;

/** Read the stored mode. Missing file or invalid value maps to MeshModeRaw. */
MeshMode mesh_settings_mode_load(void);

/** Persist a mode to the device settings file. No-op when unchanged. */
bool mesh_settings_mode_save(MeshMode mode);

#ifdef __cplusplus
}
#endif

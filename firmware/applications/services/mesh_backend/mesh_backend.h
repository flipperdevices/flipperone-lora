/**
 * @file mesh_backend.h
 * @brief Core 0 backend service shared by mesh protocol implementations
 *
 * The mesh backend owns the core 1 IPC transport, the SX1262 radio server,
 * the littlefs server, board GPIO IPC, flash safety, the core 1 Arduino
 * runtime runner and the third USB CDC console.  Protocol services (MeshCore
 * today, Meshtastic later) provide a MeshBackendApp descriptor with their
 * core 0 prepare/cleanup hooks, core 1 entry point and per-app filesystem root
 * inside the shared littlefs partition.
 */
#pragma once

#include <furi.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

#define RECORD_MESH_BACKEND "mesh_backend"

typedef struct MeshBackend MeshBackend;

typedef struct MeshBackendApp {
    const char* name;
    const char* fs_root; /**< Shared littlefs directory exposed as "/" to this app (NULL or "/" = partition root) */
    bool uses_radio; /**< backend hands the radio to this app on start */
    bool (*prepare)(void); /**< runs on core 0 before core 1 launch */
    void (*run)(void); /**< core 1 entry point (interrupts already masked) */
    void (*cleanup)(void); /**< runs on core 0 after core 1 is stopped */
} MeshBackendApp;

/** Service thread entry, spawned via FLIPPER_SERVICES */
int32_t mesh_backend_srv(void* context);

/** Start/stop the selected protocol app (blocks until applied) */
bool mesh_backend_service_start(MeshBackend* instance, const MeshBackendApp* app);
bool mesh_backend_service_stop(MeshBackend* instance);

/** Global fast check: any mesh protocol owns the hardware */
bool mesh_backend_is_active(void);

/** Per-instance state */
bool mesh_backend_service_is_active(MeshBackend* instance);
const MeshBackendApp* mesh_backend_service_active_app(MeshBackend* instance);
bool mesh_backend_service_is_ready(MeshBackend* instance);
bool mesh_backend_service_has_error(MeshBackend* instance);
const char* mesh_backend_service_get_error(MeshBackend* instance);

#ifdef __cplusplus
}
#endif

/**
 * @file meshcore_service.c
 * @brief MeshCore protocol service descriptor
 *
 * All MeshCore-specific code lives in this service directory and runs on
 * core 1 through the shared mesh_backend Arduino/IPC runtime.  Core 0 IPC,
 * radio/FS/GPIO servers and the core 1 launcher belong to mesh_backend.
 */
#include "meshcore.h"

extern bool meshcore_app_prepare(void);
extern void meshcore_app_run(void);
extern void meshcore_app_cleanup(void);

const MeshBackendApp meshcore_service_app = {
    .name = "MeshCore",
    .fs_root = "/meshcore",
    .uses_radio = true,
    .prepare = meshcore_app_prepare,
    .run = meshcore_app_run,
    .cleanup = meshcore_app_cleanup,
};

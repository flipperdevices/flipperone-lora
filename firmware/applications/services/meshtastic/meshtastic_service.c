/**
 * @file meshtastic_service.c
 * @brief Meshtastic protocol service descriptor
 *
 * The upstream Meshtastic firmware is built as a static library from the
 * official release submodule and runs on core 1 through the shared
 * mesh_backend Arduino/IPC runtime.  Its littlefs view is rooted at
 * /meshtastic inside the shared filesystem partition.
 */
#include "meshtastic.h"

extern bool meshtastic_app_prepare(void);
extern void meshtastic_app_run(void);
extern void meshtastic_app_cleanup(void);

const MeshBackendApp meshtastic_service_app = {
    .name = "Meshtastic",
    .fs_root = "/meshtastic",
    .uses_radio = true,
    .prepare = meshtastic_app_prepare,
    .run = meshtastic_app_run,
    .cleanup = meshtastic_app_cleanup,
};

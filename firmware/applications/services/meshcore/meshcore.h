/**
 * @file meshcore.h
 * @brief MeshCore companion service (core 1 Arduino/MeshCore runtime)
 */
#pragma once

#include <furi.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

#define RECORD_MESHCORE "meshcore"

typedef struct MeshcoreService MeshcoreService;

/** Service thread entry, spawned via FLIPPER_SERVICES */
int32_t meshcore_srv(void* context);

/** Enable or disable the companion (blocks until the service applied it) */
bool meshcore_service_enable(MeshcoreService* instance);
bool meshcore_service_disable(MeshcoreService* instance);

/** Runtime state.  is_enabled() is safe to call from any thread/ISR-free context. */
bool meshcore_service_is_enabled(MeshcoreService* instance);
bool meshcore_service_is_ready(MeshcoreService* instance);
bool meshcore_service_has_error(MeshcoreService* instance);
const char* meshcore_service_get_error(MeshcoreService* instance);

/** Global fast check used by the radio CLI/RPC to block direct modem access */
bool meshcore_is_enabled(void);

#ifdef __cplusplus
}
#endif

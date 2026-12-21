#pragma once

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Initialize OS helpers
 * Configure and start tick timer
 */
void furi_hal_os_init(void);

/* Advance OS tick counter
 */
void furi_hal_os_tick(void);

/* Corelibs supplies a weak default that returns true; multi-core targets
 * override it in their HAL implementation. */
/** Return true when called from the core running the FreeRTOS scheduler. */
bool furi_hal_os_is_scheduler_core(void);

#ifdef __cplusplus
}
#endif

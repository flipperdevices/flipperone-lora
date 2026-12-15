/**
 * @file meshcore_flash_safety.c
 * @brief Flash safety helper for the MeshCore core 1 runtime
 *
 * Core 0 owns flash access (littlefs via IPC) and executes from XIP
 * flash together with MeshCore on core 1.  While core 0 erases or programs
 * flash, XIP is disabled and any core 1 instruction fetch from flash would
 * fault.  This override of the pico_flash safety helper parks core 1 in a
 * RAM-resident wait loop (or relies on the RAM-only IPC wait when core 1 is
 * already blocked inside meshcore_ipc_call) before the flash operation.
 */
#include "meshcore_ipc.h"

#include <pico/flash.h>
#include <pico/platform.h>
#include <hardware/sync.h>

static uint32_t flash_saved_interrupts;
static bool flash_core1_paused;

static bool meshcore_flash_core_init_deinit(bool init) {
    (void)init;
    return true;
}

static int meshcore_flash_enter_safe_zone(uint32_t timeout_ms) {
    if(get_core_num() != 0u) {
        return PICO_ERROR_NOT_PERMITTED;
    }

    /* Stop core 0 scheduling first: if core 1 is inside an IPC call, core 0
     * must not complete it while flash is being written. */
    flash_saved_interrupts = save_and_disable_interrupts();

    if(!meshcore_flash_pause_core1(timeout_ms)) {
        restore_interrupts(flash_saved_interrupts);
        return PICO_ERROR_TIMEOUT;
    }

    flash_core1_paused = true;
    return PICO_OK;
}

static int meshcore_flash_exit_safe_zone(uint32_t timeout_ms) {
    (void)timeout_ms;
    if(flash_core1_paused) {
        flash_core1_paused = false;
        meshcore_flash_resume_core1();
    }
    restore_interrupts(flash_saved_interrupts);
    return PICO_OK;
}

static flash_safety_helper_t meshcore_flash_helper = {
    .core_init_deinit = meshcore_flash_core_init_deinit,
    .enter_safe_zone_timeout_ms = meshcore_flash_enter_safe_zone,
    .exit_safe_zone_timeout_ms = meshcore_flash_exit_safe_zone,
};

flash_safety_helper_t* get_flash_safety_helper(void) {
    return &meshcore_flash_helper;
}

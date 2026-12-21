#include "cli_command_power.h"

#include <cli/args.h>
#include <furi.h>
#include <furi_hal_clock.h>
#include <furi_hal_os.h>
#include <furi_hal_power.h>
#include <mesh_backend/mesh_backend.h>
#include <mesh_backend/mesh_ipc.h>
#include <mesh_backend/mesh_settings.h>
#include <pico/time.h>

#include <stdlib.h>
#include <string.h>

static const char* const cli_command_power_sleep_names[] = {
    [FuriHalPowerIdleOff] = "off",
    [FuriHalPowerIdleWfi] = "wfi",
    [FuriHalPowerIdleDeep] = "deep",
};

static void cli_command_power_usage(void) {
    printf("Usage:\r\n");
    printf("power                     - clock, idle sleep mode and time asleep since the last call\r\n");
    printf("power clock <48|150>      - core clock, MHz (saved)\r\n");
    printf("power sleep <off|wfi|deep> - idle sleep of both cores, USB stays up (saved)\r\n");
}

static void cli_command_power_status(void) {
    static uint64_t last_us;
    static uint64_t last_core0_us;
    static uint32_t last_core1_ms;

    const uint64_t now = time_us_64();
    const uint64_t core0_us = furi_hal_os_get_idle_us();
    const uint32_t core1_ms = mesh_ipc_shared.core1_idle_ms;
    const uint64_t span = now - last_us;

    printf("Clock: %lu MHz\r\n", (unsigned long)furi_hal_clock_get_sys_mhz());
    printf("Sleep: %s\r\n", cli_command_power_sleep_names[furi_hal_power_get_idle()]);
    if((last_us != 0) && (span > 0)) {
        printf(
            "Asleep in the last %lu s: core 0 %lu%%, core 1 %lu%%\r\n",
            (unsigned long)(span / 1000000ULL),
            (unsigned long)((core0_us - last_core0_us) * 100ULL / span),
            (unsigned long)((uint64_t)(core1_ms - last_core1_ms) * 100000ULL / span));
    }
    last_us = now;
    last_core0_us = core0_us;
    last_core1_ms = core1_ms;
}

/* The settings file may only be written while core 1 is stopped */
static void cli_command_power_save(void) {
    MeshBackend* backend = furi_record_open(RECORD_MESH_BACKEND);
    const MeshBackendApp* active = mesh_backend_service_active_app(backend);
    bool stopped = true;
    if(active != NULL) {
        stopped = mesh_backend_service_stop(backend);
    }
    if(!stopped || !mesh_settings_power_save(furi_hal_power_get_idle(), furi_hal_clock_get_sys_mhz())) {
        printf("Not saved\r\n");
    }
    if((active != NULL) && stopped && !mesh_backend_service_start(backend, active)) {
        printf("Failed to restart the mesh protocol\r\n");
    }
    furi_record_close(RECORD_MESH_BACKEND);
}

void cli_command_power(PipeSide* pipe, FuriString* args, void* context) {
    UNUSED(pipe);
    UNUSED(context);

    FuriString* word = furi_string_alloc();
    do {
        if(!args_read_string_and_trim(args, word)) {
            cli_command_power_status();
            break;
        }
        const bool is_clock = furi_string_cmp_str(word, "clock") == 0;
        const bool is_sleep = furi_string_cmp_str(word, "sleep") == 0;
        if((!is_clock && !is_sleep) || !args_read_string_and_trim(args, word)) {
            cli_command_power_usage();
            break;
        }
        const char* value = furi_string_get_cstr(word);

        if(is_clock) {
            const uint32_t mhz = (uint32_t)strtoul(value, NULL, 10);
            if(!furi_hal_clock_set_sys_mhz(mhz)) {
                cli_command_power_usage();
                break;
            }
        } else {
            FuriHalPowerIdle mode;
            if(strcmp(value, "off") == 0) {
                mode = FuriHalPowerIdleOff;
            } else if(strcmp(value, "wfi") == 0) {
                mode = FuriHalPowerIdleWfi;
            } else if(strcmp(value, "deep") == 0) {
                mode = FuriHalPowerIdleDeep;
            } else {
                cli_command_power_usage();
                break;
            }
            furi_hal_power_set_idle(mode);
        }
        cli_command_power_save();
        cli_command_power_status();
    } while(false);
    furi_string_free(word);
}

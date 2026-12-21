#include "cli_command_mode.h"

#include <cli/args.h>
#include <furi.h>
#include <mesh_backend/mesh_backend.h>
#include <mesh_backend/mesh_settings.h>
#include <meshcore/meshcore.h>
#include <meshtastic/meshtastic.h>
#include <radio/radio.h>

#include <string.h>

static const char* cli_command_mode_name(const MeshBackendApp* app) {
    if(app == &meshcore_service_app) {
        return "meshcore";
    }
    if(app == &meshtastic_service_app) {
        return "meshtastic";
    }
    return (app != NULL && app->name != NULL) ? app->name : "raw";
}

static MeshMode cli_command_mode_of_app(const MeshBackendApp* app) {
    if(app == &meshcore_service_app) {
        return MeshModeMeshcore;
    }
    if(app == &meshtastic_service_app) {
        return MeshModeMeshtastic;
    }
    return MeshModeRaw;
}

static const MeshBackendApp* cli_command_mode_app(const char* target) {
    if(strcmp(target, "meshcore") == 0) {
        return &meshcore_service_app;
    }
    if(strcmp(target, "meshtastic") == 0) {
        return &meshtastic_service_app;
    }
    return NULL;
}

static const MeshBackendApp* cli_command_mode_app_for(MeshMode mode) {
    if(mode == MeshModeMeshcore) {
        return &meshcore_service_app;
    }
    if(mode == MeshModeMeshtastic) {
        return &meshtastic_service_app;
    }
    return NULL;
}

static void cli_command_mode_usage(void) {
    printf("Usage:\r\n");
    printf("mode                    - print the current modem mode and backend state\r\n");
    printf("mode raw                - stop the mesh protocol and return to direct modem mode\r\n");
    printf("mode meshcore           - run the MeshCore protocol on core 1\r\n");
    printf("mode meshtastic         - run the Meshtastic protocol on core 1\r\n");
}

static void cli_command_mode_error(const char* action, MeshBackend* backend) {
    const char* error = mesh_backend_service_get_error(backend);
    if(error != NULL && error[0] != '\0') {
        printf("Mode %s failed: %s\r\n", action, error);
    } else {
        printf("Mode %s failed\r\n", action);
    }
}

static void cli_command_mode_persist(MeshMode mode) {
    if(!mesh_settings_mode_save(mode)) {
        FURI_LOG_E("CliMode", "Failed to persist modem mode %d", (int)mode);
    }
}

static void cli_command_mode_status(MeshBackend* backend) {
    const MeshBackendApp* active = mesh_backend_service_active_app(backend);
    if(active == NULL) {
        if(mesh_backend_service_has_error(backend)) {
            const char* error = mesh_backend_service_get_error(backend);
            printf(
                "Mode: raw (error: %s)\r\n",
                (error != NULL && error[0] != '\0') ? error : "unknown");
        } else {
            printf("Mode: raw\r\n");
        }
    } else if(mesh_backend_service_has_error(backend)) {
        const char* error = mesh_backend_service_get_error(backend);
        printf(
            "Mode: %s (error: %s)\r\n",
            cli_command_mode_name(active),
            (error != NULL && error[0] != '\0') ? error : "unknown");
    } else if(mesh_backend_service_is_ready(backend)) {
        printf("Mode: %s (core 1 running)\r\n", cli_command_mode_name(active));
    } else {
        printf("Mode: %s (core 1 starting)\r\n", cli_command_mode_name(active));
    }
    printf("Console: USB CDC interface 3 (Mesh Console)\r\n");
    printf("Direct modem operations: %s\r\n", mesh_backend_is_active() ? "unavailable" : "available");
}

static bool cli_command_mode_stop(MeshBackend* backend) {
    if(!mesh_backend_service_is_active(backend)) {
        return true;
    }
    if(mesh_backend_service_stop(backend)) {
        return true;
    }
    cli_command_mode_error("switch", backend);
    return false;
}

static void cli_command_mode_switch(MeshBackend* backend, const char* target) {
    const MeshBackendApp* active = mesh_backend_service_active_app(backend);

    if(strcmp(target, "raw") == 0) {
        if(!cli_command_mode_stop(backend)) {
            return;
        }
        cli_command_mode_persist(MeshModeRaw);
        printf("Mode: raw\r\n");
        return;
    }

    const MeshBackendApp* wanted = cli_command_mode_app(target);
    if(wanted == NULL) {
        cli_command_mode_usage();
        return;
    }

    const MeshMode wanted_mode = cli_command_mode_of_app(wanted);
    if(active == wanted) {
        printf("Mode: %s\r\n", cli_command_mode_name(wanted));
        return;
    }

    if(!cli_command_mode_stop(backend)) {
        return;
    }
    /* Persist before launching core 1: the flash must not be written while
     * the protocol is running on core 1. */
    cli_command_mode_persist(wanted_mode);
    if(mesh_backend_service_start(backend, wanted)) {
        printf("Mode: %s\r\n", cli_command_mode_name(wanted));
    } else {
        cli_command_mode_persist(MeshModeRaw);
        cli_command_mode_error("switch", backend);
    }
}

void cli_command_mode_restore(void) {
    /* Wait for the radio service to finish loading /settings.conf (it creates
     * RECORD_RADIO only after applying the stored radio/front-end settings),
     * then restore the stored mode before the CLI shell accepts commands. */
    RadioService* radio = furi_record_open(RECORD_RADIO);
    UNUSED(radio);
    furi_record_close(RECORD_RADIO);

    const MeshMode mode = mesh_settings_mode_load();
    const MeshBackendApp* app = cli_command_mode_app_for(mode);
    if(app == NULL) {
        return;
    }

    MeshBackend* backend = furi_record_open(RECORD_MESH_BACKEND);
    if(!mesh_backend_service_is_active(backend)) {
        if(!mesh_backend_service_start(backend, app)) {
            const char* error = mesh_backend_service_get_error(backend);
            FURI_LOG_E(
                "CliMode",
                "Failed to restore mode %d: %s",
                (int)mode,
                (error != NULL && error[0] != '\0') ? error : "unknown");
        }
    }
    furi_record_close(RECORD_MESH_BACKEND);
}

void cli_command_mode(PipeSide* pipe, FuriString* args, void* context) {
    UNUSED(pipe);
    UNUSED(context);

    FuriString* target = furi_string_alloc();
    bool has_target = args_read_string_and_trim(args, target);

    MeshBackend* backend = furi_record_open(RECORD_MESH_BACKEND);

    if(!has_target) {
        cli_command_mode_status(backend);
    } else if(
        furi_string_equal_str(target, "raw") || furi_string_equal_str(target, "meshcore") ||
        furi_string_equal_str(target, "meshtastic")) {
        cli_command_mode_switch(backend, furi_string_get_cstr(target));
    } else {
        cli_command_mode_usage();
    }

    furi_record_close(RECORD_MESH_BACKEND);
    furi_string_free(target);
}

#include "cli_command_meshcore.h"

#include <cli/args.h>
#include <furi.h>
#include <mesh_backend/mesh_backend.h>
#include <meshcore/meshcore.h>

#include <string.h>

static void cli_command_meshcore_usage(void) {
    printf("Usage:\r\n");
    printf("meshcore on|enable    - start the MeshCore protocol on core 1\r\n");
    printf("meshcore off|disable  - stop MeshCore and return the modem to direct mode\r\n");
    printf("meshcore status       - print companion and console state\r\n");
}

static void cli_command_meshcore_status(MeshBackend* backend) {
    const MeshBackendApp* active = mesh_backend_service_active_app(backend);
    if(active == &meshcore_service_app) {
        if(mesh_backend_service_has_error(backend)) {
            printf(
                "MeshCore: enabled (error: %s)\r\n",
                mesh_backend_service_get_error(backend)[0] ? mesh_backend_service_get_error(backend) :
                                                             "unknown");
        } else if(mesh_backend_service_is_ready(backend)) {
            printf("MeshCore: enabled (core 1 running)\r\n");
        } else {
            printf("MeshCore: enabled (core 1 starting)\r\n");
        }
    } else if(active != NULL) {
        printf("MeshCore: disabled (mesh backend active: %s)\r\n", active->name);
    } else {
        printf("MeshCore: disabled\r\n");
    }
    printf("Console: USB CDC interface 3 (Mesh Console)\r\n");
    printf("Direct modem operations: %s\r\n", mesh_backend_is_active() ? "unavailable" : "available");
}

void cli_command_meshcore(PipeSide* pipe, FuriString* args, void* context) {
    UNUSED(pipe);
    UNUSED(context);

    FuriString* action = furi_string_alloc();
    bool has_action = args_read_string_and_trim(args, action);

    MeshBackend* backend = furi_record_open(RECORD_MESH_BACKEND);

    if(!has_action || furi_string_equal_str(action, "status")) {
        cli_command_meshcore_status(backend);
    } else if(furi_string_equal_str(action, "on") || furi_string_equal_str(action, "enable")) {
        const MeshBackendApp* active = mesh_backend_service_active_app(backend);
        if(active == &meshcore_service_app) {
            printf("MeshCore is already enabled\r\n");
        } else if(active != NULL) {
            printf("Mesh backend is busy with %s; stop it first\r\n", active->name);
        } else if(mesh_backend_service_start(backend, &meshcore_service_app)) {
            printf("MeshCore enabled\r\n");
        } else {
            printf(
                "MeshCore enable failed%s%s\r\n",
                mesh_backend_service_get_error(backend)[0] ? ": " : "",
                mesh_backend_service_get_error(backend)[0] ? mesh_backend_service_get_error(backend) : "");
        }
    } else if(furi_string_equal_str(action, "off") || furi_string_equal_str(action, "disable")) {
        const MeshBackendApp* active = mesh_backend_service_active_app(backend);
        if(!mesh_backend_service_is_active(backend)) {
            printf("MeshCore is already disabled\r\n");
        } else if(active != &meshcore_service_app) {
            printf("Mesh backend is running %s, not MeshCore\r\n", active ? active->name : "another protocol");
        } else if(mesh_backend_service_stop(backend)) {
            printf("MeshCore disabled\r\n");
        } else {
            printf(
                "MeshCore disable failed%s%s\r\n",
                mesh_backend_service_get_error(backend)[0] ? ": " : "",
                mesh_backend_service_get_error(backend)[0] ? mesh_backend_service_get_error(backend) : "");
        }
    } else {
        cli_command_meshcore_usage();
    }

    furi_record_close(RECORD_MESH_BACKEND);
    furi_string_free(action);
}

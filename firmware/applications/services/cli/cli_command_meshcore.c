#include "cli_command_meshcore.h"

#include <cli/args.h>
#include <furi.h>
#include <meshcore/meshcore.h>

#include <string.h>

static void cli_command_meshcore_usage(void) {
    printf("Usage:\r\n");
    printf("meshcore on|enable    - start the MeshCore companion on core 1\r\n");
    printf("meshcore off|disable  - stop meshcore and return the modem to direct mode\r\n");
    printf("meshcore status       - print companion and console state\r\n");
}

static void cli_command_meshcore_status(MeshcoreService* service) {
    if(meshcore_service_is_enabled(service)) {
        if(meshcore_service_has_error(service)) {
            printf(
                "MeshCore: enabled (error: %s)\r\n",
                meshcore_service_get_error(service)[0] ? meshcore_service_get_error(service) :
                                                          "unknown");
        } else if(meshcore_service_is_ready(service)) {
            printf("MeshCore: enabled (core 1 running)\r\n");
        } else {
            printf("MeshCore: enabled (core 1 starting)\r\n");
        }
    } else {
        printf("MeshCore: disabled\r\n");
    }
    printf("Console: USB CDC interface 3 (MeshCore Console)\r\n");
    printf("Direct modem operations: %s\r\n", meshcore_is_enabled() ? "unavailable" : "available");
}

void cli_command_meshcore(PipeSide* pipe, FuriString* args, void* context) {
    UNUSED(pipe);
    UNUSED(context);

    FuriString* action = furi_string_alloc();
    bool has_action = args_read_string_and_trim(args, action);

    MeshcoreService* service = furi_record_open(RECORD_MESHCORE);

    if(!has_action || furi_string_equal_str(action, "status")) {
        cli_command_meshcore_status(service);
    } else if(furi_string_equal_str(action, "on") || furi_string_equal_str(action, "enable")) {
        if(meshcore_service_is_enabled(service)) {
            printf("MeshCore is already enabled\r\n");
        } else if(meshcore_service_enable(service)) {
            printf("MeshCore enabled\r\n");
        } else {
            printf(
                "MeshCore enable failed%s%s\r\n",
                meshcore_service_get_error(service)[0] ? ": " : "",
                meshcore_service_get_error(service)[0] ? meshcore_service_get_error(service) : "");
        }
    } else if(furi_string_equal_str(action, "off") || furi_string_equal_str(action, "disable")) {
        if(!meshcore_service_is_enabled(service)) {
            printf("MeshCore is already disabled\r\n");
        } else if(meshcore_service_disable(service)) {
            printf("MeshCore disabled\r\n");
        } else {
            printf(
                "MeshCore disable failed%s%s\r\n",
                meshcore_service_get_error(service)[0] ? ": " : "",
                meshcore_service_get_error(service)[0] ? meshcore_service_get_error(service) : "");
        }
    } else {
        cli_command_meshcore_usage();
    }

    furi_record_close(RECORD_MESHCORE);
    furi_string_free(action);
}

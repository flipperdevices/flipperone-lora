#include "furi.h"
#include "applications.h"

const char* FLIPPER_AUTORUN_APP_NAME = "";

// services
extern int32_t usb_srv(void* p);
extern int32_t cli_vcp_srv(void* p);
extern int32_t rpc_srv(void* p);
extern int32_t radio_srv(void* p);
extern int32_t notification_srv(void* p);
extern int32_t mesh_backend_srv(void* p);

// applications
extern int32_t cli_on_system_start(void* p);

// CLI commands
#include <radio/radio_cli.h>
#include <debug/unit_test_app/unit_tests.h>

const FlipperInternalApplication FLIPPER_SERVICES[] = {
    {
        .app = usb_srv,
        .name = "UsbSrv",
        .appid = "usb_srv",
        .stack_size = 1024,
        .flags = FlipperInternalApplicationFlagDefault,
    },
    {
        .app = radio_srv,
        .name = "RadioSrv",
        .appid = "radio_srv",
        .stack_size = 1024 * 2,
        .flags = FlipperInternalApplicationFlagDefault,
    },
    {
        .app = rpc_srv,
        .name = "RpcSrv",
        .appid = "rpc_srv",
        .stack_size = 1024 * 8,
        .flags = FlipperInternalApplicationFlagDefault,
    },
    {
        .app = cli_vcp_srv,
        .name = "CliVcpSrv",
        .appid = "cli_vcp_srv",
        .stack_size = 1024 * 2,
        .flags = FlipperInternalApplicationFlagDefault,
    },
    {
        .app = notification_srv,
        .name = "NotificationSrv",
        .appid = "notification_srv",
        .stack_size = 1024,
        .flags = FlipperInternalApplicationFlagDefault,
    },
    {
        .app = mesh_backend_srv,
        .name = "MeshBackendSrv",
        .appid = "mesh_backend_srv",
        .stack_size = 1024 * 24,
        .flags = FlipperInternalApplicationFlagDefault,
    },
};
const size_t FLIPPER_SERVICES_COUNT = COUNT_OF(FLIPPER_SERVICES);

const FlipperInternalApplication FLIPPER_APPS[] = {};

const size_t FLIPPER_APPS_COUNT = COUNT_OF(FLIPPER_APPS);

const FlipperInternalApplication FLIPPER_AUTORUN_APPS[] = {
    {
        .app = cli_on_system_start,
        .name = "CliOnSystemStart",
        .appid = "cli_on_system_start",
        .stack_size = 1024 * 2,
        .flags = FlipperInternalApplicationFlagDefault,
    },
};
const size_t FLIPPER_AUTORUN_APPS_COUNT = COUNT_OF(FLIPPER_AUTORUN_APPS);

const FlipperInternalCommandApplication FLIPPER_CLI_COMMANDS[] = {
    {
        .callback = radio_cli,
        .name = "radio",
        .stack_size = 1024 * 4,
        .flags = CliCommandFlagDefault,
    },
    {
        .callback = unit_tests_cli_command,
        .name = "unit_tests",
        .stack_size = 1024 * 16,
        .flags = CliCommandFlagDefault,
    },
};
const size_t FLIPPER_CLI_COMMANDS_COUNT = COUNT_OF(FLIPPER_CLI_COMMANDS);

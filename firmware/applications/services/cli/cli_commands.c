#include <furi_hal.h>
#include <cli/args.h>
#include <cli/cli_registry.h>
#include <cli/cli_commands.h>
#include <applications.h>

#include "cli_command_gpio.h"
#include "cli_command_system.h"
#include "cli_command_mode.h"
#include "cli_command_power.h"
#include "cli_commands_common.h"
#include "cli_vcp.h"

static void cli_commands_init(CliRegistry* registry) {
    cli_registry_add_command(registry, "uptime", CliCommandFlagParallelSafe, cli_command_uptime, NULL);
    cli_registry_add_command(registry, "log", CliCommandFlagParallelSafe, cli_command_log, NULL);
    cli_registry_add_command(registry, "top", CliCommandFlagParallelSafe, cli_command_top, NULL);
    cli_registry_add_command(registry, "free", CliCommandFlagParallelSafe, cli_command_free, NULL);
    cli_registry_add_command(registry, "free_blocks", CliCommandFlagParallelSafe, cli_command_free_blocks, NULL);
    cli_registry_add_command(registry, "gpio", CliCommandFlagParallelSafe, cli_command_gpio, NULL);
    cli_registry_add_command(registry, "bootloader", CliCommandFlagDefault, cli_command_bootloader, NULL);
    cli_registry_add_command(registry, "mode", CliCommandFlagDefault, cli_command_mode, NULL);
    cli_registry_add_command(registry, "power", CliCommandFlagDefault, cli_command_power, NULL);

    for(size_t i = 0; i < FLIPPER_CLI_COMMANDS_COUNT; i++) {
        const FlipperInternalCommandApplication* command = &FLIPPER_CLI_COMMANDS[i];
        cli_registry_add_command_ex(registry, command->name, command->flags, command->callback, NULL, command->stack_size);
    }
}

int32_t cli_on_system_start(void* p) {
    UNUSED(p);
    CliRegistry* registry = cli_registry_alloc();
    cli_commands_init(registry);
    furi_record_create(RECORD_CLI, registry);
    /* Restore the stored device mode before the CLI console starts accepting
     * commands, so the settings file is only read by this thread at boot. */
    cli_command_mode_restore();
    CliVcp* cli_vcp = furi_record_open(RECORD_CLI_VCP);
    cli_vcp_enable(cli_vcp);
    furi_record_close(RECORD_CLI_VCP);
    return 0;
}

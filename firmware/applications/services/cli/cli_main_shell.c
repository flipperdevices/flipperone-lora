#include <cli/cli_main_shell.h>
#include <cli/cli_ansi.h>
#include <version/version.h>

void cli_main_motd(void* context) {
    UNUSED(context);
    printf(
        "\r\n"
        "FlipperOne Radio Modem\r\n"
        "   Port 1: RPC (protobuf)\r\n"
        "   Port 2: CLI (this interface)\r\n"
        "   Port 3: Mesh companion console (after enabling a mesh protocol)\r\n"
        "Run `help` or `?` to list available commands\r\n"
        "\r\n");

    const Version* firmware_version = version_get();
    if(firmware_version) {
        printf(
            "Firmware version: %s %s (%s%s built on %s)\r\n",
            version_get_gitbranch(firmware_version),
            version_get_version(firmware_version),
            version_get_githash(firmware_version),
            version_get_dirty_flag(firmware_version) ? "-dirty" : "",
            version_get_builddate(firmware_version));
    }
}

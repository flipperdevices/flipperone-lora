#include "cli_command_system.h"

#include <furi.h>
#include <pico/bootrom.h>

void cli_command_bootloader(PipeSide* pipe, FuriString* args, void* context) {
    UNUSED(pipe);
    UNUSED(args);
    UNUSED(context);

    printf("Rebooting to USB bootloader (BOOTSEL)...\r\n");
    furi_delay_ms(100);
    reset_usb_boot(0, 0);
}

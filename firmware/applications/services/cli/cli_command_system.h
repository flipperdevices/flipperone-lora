/**
 * @file cli_command_system.h
 * @brief System level CLI commands
 */
#pragma once

#include <cli/cli_command_min.h>

#ifdef __cplusplus
extern "C" {
#endif

void cli_command_bootloader(PipeSide* pipe, FuriString* args, void* context);

#ifdef __cplusplus
}
#endif

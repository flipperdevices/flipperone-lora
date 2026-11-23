/**
 * @file radio_cli.h
 * @brief `radio` CLI command
 */
#pragma once

#include <cli/cli_command_min.h>

#ifdef __cplusplus
extern "C" {
#endif

void radio_cli(PipeSide* pipe, FuriString* args, void* context);

#ifdef __cplusplus
}
#endif

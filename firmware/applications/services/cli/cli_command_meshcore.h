#pragma once

#include <cli/cli_command_min.h>

#ifdef __cplusplus
extern "C" {
#endif

void cli_command_meshcore(PipeSide* pipe, FuriString* args, void* context);

#ifdef __cplusplus
}
#endif

#pragma once

#include <cli/cli_command_min.h>

#ifdef __cplusplus
extern "C" {
#endif

void cli_command_mode(PipeSide* pipe, FuriString* args, void* context);

/** Restore the persisted modem mode at boot (no-op for raw/erased storage). */
void cli_command_mode_restore(void);

#ifdef __cplusplus
}
#endif

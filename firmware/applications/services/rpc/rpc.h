/**
 * @file rpc.h
 * @brief Protobuf RPC service, USB CDC interface 0
 */
#pragma once

#include <furi.h>

#ifdef __cplusplus
extern "C" {
#endif

#define RECORD_RPC "rpc"

typedef struct RpcService RpcService;

/** Service thread entry, spawned via FLIPPER_SERVICES */
int32_t rpc_srv(void* context);

#ifdef __cplusplus
}
#endif

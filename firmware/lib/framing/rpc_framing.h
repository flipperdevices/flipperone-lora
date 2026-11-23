/**
 * @file rpc_framing.h
 * @brief RPC stream framing: COBS(payload || crc16_le) + 0x00 delimiter
 */
#pragma once

#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

#include "cobs.h"

#ifdef __cplusplus
extern "C" {
#endif

#define RPC_FRAMING_DELIMITER (0x00U)

/** Maximum payload size of a single frame (before CRC and encoding) */
#define RPC_FRAMING_MAX_PAYLOAD (512U)

/** Maximum encoded frame size, including the delimiter byte */
#define RPC_FRAMING_ENCODED_MAX (COBS_ENCODED_MAX(RPC_FRAMING_MAX_PAYLOAD + 2) + 1)

/**
 * Encode one frame.
 * @param payload  frame payload
 * @param len      payload length, 1..RPC_FRAMING_MAX_PAYLOAD
 * @param out      output buffer, RPC_FRAMING_ENCODED_MAX bytes available
 * @param out_max  output buffer size
 * @return         number of bytes written (including delimiter), 0 on error
 */
size_t rpc_framing_encode(const uint8_t* payload, size_t len, uint8_t* out, size_t out_max);

/** Called for every valid decoded frame */
typedef void (*RpcFramingFrameCallback)(const uint8_t* payload, size_t len, void* context);

/** Streaming frame parser, feeds on arbitrary byte chunks */
typedef struct {
    uint8_t buf[RPC_FRAMING_ENCODED_MAX];
    size_t len;
    uint32_t frames; /**< successfully decoded frames */
    uint32_t errors; /**< framing/CRC/decode errors */
} RpcFramingParser;

void rpc_framing_parser_init(RpcFramingParser* parser);

/**
 * Feed received bytes into the parser.
 * Complete frames are passed to the callback without their CRC trailer.
 */
void rpc_framing_parser_feed(
    RpcFramingParser* parser,
    const uint8_t* data,
    size_t len,
    RpcFramingFrameCallback callback,
    void* context);

#ifdef __cplusplus
}
#endif

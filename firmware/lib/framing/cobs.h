/**
 * @file cobs.h
 * @brief Consistent Overhead Byte Stuffing (COBS) codec
 */
#pragma once

#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Maximum encoded size for a given payload size (excluding delimiter) */
#define COBS_ENCODED_MAX(payload_size) ((payload_size) + ((payload_size) / 254) + 2)

/**
 * Encode data with COBS.
 * @param data  input buffer
 * @param len   input length
 * @param out   output buffer, at least COBS_ENCODED_MAX(len) bytes
 * @return      encoded length, 0 if len is 0
 */
size_t cobs_encode(const uint8_t* data, size_t len, uint8_t* out);

/**
 * Decode COBS-encoded data (without trailing delimiter).
 * @param data    encoded buffer
 * @param len     encoded length
 * @param out     output buffer, at least `len` bytes
 * @param out_len decoded length is stored here
 * @return        true on success, false on malformed input
 */
bool cobs_decode(const uint8_t* data, size_t len, uint8_t* out, size_t* out_len);

#ifdef __cplusplus
}
#endif

/**
 * @file crc16.h
 * @brief CRC-16/CCITT-FALSE helpers
 */
#pragma once

#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

#define CRC16_CCITT_FALSE_INIT (0xFFFFU)
#define CRC16_CCITT_FALSE_POLY (0x1021U)

/** Update CRC-16/CCITT-FALSE with additional data */
uint16_t crc16_ccitt_false_update(uint16_t crc, const uint8_t* data, size_t len);

/** Calculate CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF, no reflection) */
uint16_t crc16_ccitt_false(const uint8_t* data, size_t len);

#ifdef __cplusplus
}
#endif

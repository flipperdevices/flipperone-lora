/*
 * Minimal ErriezCRC32 compatibility header for Meshtastic preference CRC
 * checks.  Provides the standard CRC-32 (IEEE 802.3) used by the original
 * library's crc32Buffer().
 */
#pragma once

#include <stddef.h>
#include <stdint.h>

static inline uint32_t crc32Buffer(const void* buffer, size_t length) {
    const uint8_t* data = (const uint8_t*)buffer;
    uint32_t crc = 0xFFFFFFFFu;
    for(size_t i = 0; i < length; i++) {
        crc ^= data[i];
        for(unsigned int bit = 0; bit < 8; bit++) {
            crc = (crc >> 1) ^ (0xEDB88320u & (uint32_t)(-(int32_t)(crc & 1u)));
        }
    }
    return ~crc;
}

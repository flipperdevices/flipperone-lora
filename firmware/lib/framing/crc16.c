#include "crc16.h"

uint16_t crc16_ccitt_false_update(uint16_t crc, const uint8_t* data, size_t len) {
    for(size_t i = 0; i < len; i++) {
        crc ^= (uint16_t)data[i] << 8;
        for(uint8_t bit = 0; bit < 8; bit++) {
            if(crc & 0x8000U) {
                crc = (uint16_t)((crc << 1) ^ CRC16_CCITT_FALSE_POLY);
            } else {
                crc = (uint16_t)(crc << 1);
            }
        }
    }
    return crc;
}

uint16_t crc16_ccitt_false(const uint8_t* data, size_t len) {
    return crc16_ccitt_false_update(CRC16_CCITT_FALSE_INIT, data, len);
}

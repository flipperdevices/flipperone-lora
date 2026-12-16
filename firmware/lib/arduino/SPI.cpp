#include "SPI.h"

/*
 * Minimal Arduino SPI facade for mesh protocol sources.
 *
 * Remains part of the minimal Arduino surface; the radio itself uses the
 * IPC SX1262 driver rather than SPI from core 1. The methods only track the
 * pins and settings so the facade links and cannot touch radio hardware
 * from core 1 directly.
 */

void SPIClass::begin(bool hwCS) {
    if(hwCS) {
        _hw_cs = true;
    }
    _begun = true;
}

void SPIClass::end(void) {
    _begun = false;
}

void SPIClass::beginTransaction(SPISettings settings) {
    (void)settings;
}

void SPIClass::endTransaction(void) {
}

unsigned char SPIClass::transfer(unsigned char data) {
    (void)data;
    return 0;
}

unsigned short SPIClass::transfer16(unsigned short data) {
    (void)data;
    return 0;
}

void SPIClass::transfer(void* buf, size_t count) {
    (void)buf;
    (void)count;
}

SPIClass SPI(spi0);
SPIClassRP2040 SPI1(spi1);

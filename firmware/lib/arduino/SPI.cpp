#include "SPI.h"

#include <string.h>

void SPIClass::begin(bool hwCS) {
    if(hwCS) {
        _hw_cs = true;
    }
    _begun = true;
}

void SPIClass::begin(unsigned sck, unsigned mosi, unsigned miso, unsigned cs) {
    _sck = sck;
    _tx = mosi;
    _rx = miso;
    if(cs != 0xFFFFFFFFu) {
        _cs = cs;
        _hw_cs = true;
    }
    _begun = true;
}

void SPIClass::end(void) {
    _begun = false;
}

void SPIClass::beginTransaction(SPISettings settings) {
    _settings = settings;
}

void SPIClass::endTransaction(void) {
}

/* The SX1262 is owned by core 0 and protocol code reaches it through the
 * high-level MeshIpcOpRadio operations.  This facade only satisfies the
 * Arduino/RadioLib compatibility signatures compiled into the adapter. */
unsigned char SPIClass::transfer(unsigned char data) {
    (void)data;
    return 0;
}

unsigned short SPIClass::transfer16(unsigned short data) {
    if(_settings.bitOrder == LSBFIRST) {
        unsigned char lo = transfer((unsigned char)(data >> 8));
        unsigned char hi = transfer((unsigned char)(data & 0xFFu));
        return (unsigned short)(((unsigned short)hi << 8) | lo);
    }
    unsigned char hi = transfer((unsigned char)(data >> 8));
    unsigned char lo = transfer((unsigned char)(data & 0xFFu));
    return (unsigned short)(((unsigned short)hi << 8) | lo);
}

void SPIClass::transfer(void* buf, size_t count) {
    transfer(buf, buf, count);
}

void SPIClass::transfer(const void* out, void* in, size_t count) {
    (void)out;
    if(count == 0) {
        return;
    }
    memset(in, 0, count);
}

SPIClass SPI(spi0);
SPIClassRP2040 SPI1(spi1);

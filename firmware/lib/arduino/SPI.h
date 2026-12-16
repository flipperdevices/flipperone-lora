/*
 * Minimal Arduino SPI compatibility facade for protocol sources.
 *
 * The radio hardware is owned by core 0 and reached through the high-level
 * mesh radio IPC operations; this facade only satisfies the Arduino/RadioLib
 * compatibility signatures compiled into the Meshtastic adapter.
 */

#pragma once

#include <stddef.h>
#include <stdint.h>

#include "hardware/spi.h"

/* CMSIS device headers define SPI/SPI1/USB as peripheral base macros; the
 * Arduino compatibility layer uses those names for its bus objects. */
#ifdef SPI
#undef SPI
#endif
#ifdef SPI1
#undef SPI1
#endif
#ifdef USB
#undef USB
#endif

#define LSBFIRST 0
#define MSBFIRST 1

#define SPI_MODE0 0
#define SPI_MODE1 1
#define SPI_MODE2 2
#define SPI_MODE3 3

class SPISettings {
public:
    uint32_t clock;
    uint8_t bitOrder;
    uint8_t dataMode;

    SPISettings()
        : clock(4000000)
        , bitOrder(MSBFIRST)
        , dataMode(SPI_MODE0) {
    }
    SPISettings(uint32_t freq, uint8_t order, uint8_t mode)
        : clock(freq)
        , bitOrder(order)
        , dataMode(mode) {
    }
    SPISettings(uint32_t freq, uint8_t mode)
        : clock(freq)
        , bitOrder(MSBFIRST)
        , dataMode(mode) {
    }
};

class SPIClass {
public:
    explicit SPIClass(spi_inst_t* inst)
        : _spi(inst) {
    }

    void setSCK(unsigned pin) {
        _sck = pin;
    }
    void setTX(unsigned pin) {
        _tx = pin;
    }
    void setRX(unsigned pin) {
        _rx = pin;
    }
    /** earlephilhower core aliases */
    void setMOSI(unsigned pin) {
        setTX(pin);
    }
    void setMISO(unsigned pin) {
        setRX(pin);
    }
    void setCS(unsigned pin) {
        _cs = pin;
        _hw_cs = true;
    }
    void setPins(unsigned miso, unsigned sck, unsigned mosi, unsigned ss = 0xFFFFFFFFu) {
        _rx = miso;
        _sck = sck;
        _tx = mosi;
        if(ss != 0xFFFFFFFFu) {
            _cs = ss;
        }
    }

    void begin(bool hwCS = false);
    void begin(unsigned sck, unsigned mosi, unsigned miso, unsigned cs = 0xFFFFFFFFu);
    void end(void);

    void beginTransaction(SPISettings settings);
    void endTransaction(void);

    void setFrequency(uint32_t freq) {
        _settings.clock = freq;
    }
    void setBitOrder(uint8_t order) {
        _settings.bitOrder = order;
    }
    void setDataMode(uint8_t mode) {
        _settings.dataMode = mode;
    }

    unsigned char transfer(unsigned char data);
    unsigned short transfer16(unsigned short data);
    void transfer(void* buf, size_t count);
    void transfer(const void* out, void* in, size_t count);

private:
    spi_inst_t* _spi;
    unsigned _sck = 2;
    unsigned _tx = 3;
    unsigned _rx = 4;
    unsigned _cs = 5;
    bool _hw_cs = false;
    bool _begun = false;
    SPISettings _settings;
};

class SPIClassRP2040 : public SPIClass {
public:
    explicit SPIClassRP2040(spi_inst_t* inst)
        : SPIClass(inst) {
    }
};

extern SPIClass SPI; /* spi0 */
extern SPIClassRP2040 SPI1; /* spi1 */

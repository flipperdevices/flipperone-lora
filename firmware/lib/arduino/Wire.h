/*
 * Minimal Arduino Wire (I2C) stub for the mesh protocol compatibility layer.
 * The device has no I2C peripherals wired up yet; RTC auto-discovery is not
 * compiled (the wrapper uses VolatileRTCClock), so an empty bus that reports
 * 'no device' is all that is needed to satisfy any leftover references.
 */

#pragma once

#include <stddef.h>
#include <stdint.h>

class TwoWire {
public:
    void begin(void) {
    }
    void setSDA(int pin) {
        (void)pin;
    }
    void setSCL(int pin) {
        (void)pin;
    }

    void beginTransmission(uint8_t address) {
        (void)address;
    }
    uint8_t endTransmission(void) {
        return 4; /* I2C error: other than timeout/NACK/addr: no device */
    }
    uint8_t requestFrom(uint8_t address, uint8_t quantity) {
        (void)address;
        (void)quantity;
        return 0;
    }

    size_t write(uint8_t data) {
        (void)data;
        return 1;
    }
    size_t write(const uint8_t* data, size_t quantity) {
        (void)data;
        return quantity;
    }

    int read(void) {
        return -1;
    }
    int available(void) {
        return 0;
    }
};

extern TwoWire Wire;

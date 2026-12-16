/*
 * Minimal Arduino compatibility layer for running mesh protocol on the bare
 * picoSDK (core 1 of the radio_module firmware).
 *
 * Only the API surface actually used by the compiled mesh protocol file set
 * (core, helpers, companion example) is provided.  Hardware-touching calls
 * are implemented on top of picoSDK primitives and the core 0 IPC API.
 */

#pragma once

#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <string>

#include "Print.h"
#include "Stream.h"
#include "SPI.h"
#include "Wire.h"
#include "FS.h"

#ifdef USB
#undef USB
#endif

/** ------------------------------------------------------------------------- *
 * Arduino base types and macros
 * ------------------------------------------------------------------------- */

typedef bool boolean;
typedef uint8_t byte;
typedef unsigned int word;

#ifndef HIGH
#define HIGH 1
#endif
#ifndef LOW
#define LOW 0
#endif

#define INPUT          0u
#define OUTPUT         1u
#define INPUT_PULLUP   2u
#define INPUT_PULLDOWN 3u

/** interrupt trigger modes (see attachInterrupt) */
#define CHANGE  1u
#define FALLING 2u
#define RISING  3u

/** RP2040 Arduino core compatibility object (protocol board reboot hook) */
class RP2040Class {
public:
    void reboot(void);
};
extern RP2040Class rp2040;

#define PROGMEM
#define PSTR(s) (s)

/** __FlashStringHelper: opaque type used by Arduino-style print(F("..."))
 * calls; the shim Print class treats it as a plain C string. */
class __FlashStringHelper;
#define F(s) (reinterpret_cast<const __FlashStringHelper*>(s))

typedef const char* PGM_P;
#define pgm_read_byte(addr)  (*(const unsigned char*)(addr))
#define pgm_read_dword(addr) (*(const unsigned int*)(addr))

/* AVR core number-base constants */
#ifndef DEC
#define DEC 10
#define HEX 16
#define OCT 8
#define BIN 2
#endif

/** earlephilhower core pin types */
typedef uint32_t PinMode;
typedef int PinStatus;

#ifndef min
#define min(a, b) (((a) < (b)) ? (a) : (b))
#endif
#ifndef max
#define max(a, b) (((a) > (b)) ? (a) : (b))
#endif
#ifndef abs
#define abs(x) (((x) > 0) ? (x) : -(x))
#endif
#define constrain(amt, low, high) (((amt) < (low)) ? (low) : (((amt) > (high)) ? (high) : (amt)))

#define PI 3.1415926535897932384626433832795

/* ------------------------------------------------------------------------- *
 * Time
 * ------------------------------------------------------------------------- */

unsigned long millis(void);
unsigned long micros(void);
void delay(unsigned long ms);
void delayMicroseconds(unsigned int us);
void yield(void);

/* ------------------------------------------------------------------------- *
 * Pseudo random numbers
 * ------------------------------------------------------------------------- */

long random(long max_val);
long random(long min_val, long max_val);
void randomSeed(unsigned long seed);

/** ------------------------------------------------------------------------- *
 * GPIO
 * ------------------------------------------------------------------------- */

typedef void (*voidFuncPtr)(void);

void pinMode(uint32_t pin, uint32_t mode);
void digitalWrite(uint32_t pin, uint32_t val);
int digitalRead(uint32_t pin);

void attachInterrupt(uint32_t pin, voidFuncPtr handler, uint32_t mode);
void detachInterrupt(uint32_t pin);
#define digitalPinToInterrupt(pin) (pin)

/* unimplemented Arduino peripherals */
unsigned long pulseIn(uint32_t pin, uint32_t state, unsigned long timeout = 1000000UL);
void tone(uint32_t pin, unsigned int frequency, unsigned long duration = 0);
void noTone(uint32_t pin);

/* ------------------------------------------------------------------------- *
 * Misc helpers
 * ------------------------------------------------------------------------- */

long map(long x, long in_min, long in_max, long out_min, long out_max);

/* AVR-style itoa family (used by mesh protocol TxtDataHelpers) */
char* ltoa(long v, char* buf, int base);
char* ultoa(unsigned long v, char* buf, int base);

/** ------------------------------------------------------------------------- *
 * String: minimal value type (only what the compiled mesh protocol file set and
 * the CayenneLPP decode stubs need)
 * ------------------------------------------------------------------------- */

class String {
public:
    String() {
    }
    String(const char* s)
        : _s(s ? s : "") {
    }
    String(const String& other) = default;
    String(String&& other) = default;

    String& operator=(const String& other) = default;
    String& operator=(String&& other) = default;
    String& operator=(const char* s) {
        _s = s ? s : "";
        return *this;
    }

    const char* c_str() const {
        return _s.c_str();
    }
    size_t length() const {
        return _s.length();
    }
    bool isEmpty() const {
        return _s.empty();
    }
    void reserve(size_t n) {
        _s.reserve(n);
    }

    bool operator==(const String& o) const {
        return _s == o._s;
    }
    bool operator==(const char* o) const {
        return _s == (o ? o : "");
    }
    bool operator!=(const String& o) const {
        return !(*this == o);
    }
    bool operator!=(const char* o) const {
        return !(*this == o);
    }

    String operator+(const String& o) const {
        String r;
        r._s = _s + o._s;
        return r;
    }
    String operator+(const char* o) const {
        String r;
        r._s = _s + (o ? o : "");
        return r;
    }

    /* String + numeric (AVR String sum helper semantics) */
    template <typename T>
    String operator+(T v) const {
        char buf[24];
        snprintf(buf, sizeof(buf), "%ld", (long)v);
        String r;
        r._s = _s + buf;
        return r;
    }

    String& operator+=(const String& o) {
        _s += o._s;
        return *this;
    }
    String& operator+=(const char* o) {
        _s += (o ? o : "");
        return *this;
    }
    String& operator+=(char c) {
        _s += c;
        return *this;
    }

private:
    std::string _s;
};

inline String operator+(const char* a, const String& b) {
    return String(a) + b;
}

/** ------------------------------------------------------------------------- *
 * Serial: the mesh protocol CDC port (USB CDC #1 on the host side, bridged
 * through the IPC rings, see mesh/ipc.h)
 * ------------------------------------------------------------------------- */

class MeshUsbSerial : public Stream {
public:
    size_t write(uint8_t b) override;
    size_t write(const uint8_t* buffer, size_t size) override;

    int available(void) override;
    int read(void) override;
    int peek(void) override;

    void flush(void) override;

    using Print::write;
};

extern MeshUsbSerial Serial;

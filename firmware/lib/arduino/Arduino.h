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
#include <type_traits>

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

/** Arduino interrupt trigger mode constants (kept for upstream headers) */
#define CHANGE  1u
#define FALLING 2u
#define RISING  3u

/** RP2040 Arduino core compatibility object (protocol board reboot hook) */
class RP2040Class {
public:
    void reboot(void);
    uint32_t getFreeHeap(void);
    uint32_t getTotalHeap(void);
    uint32_t hwrand32(void);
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

/* BSD-style integer aliases used by some Meshtastic sources. */
typedef uint8_t u_int8_t;
typedef uint16_t u_int16_t;
typedef uint32_t u_int32_t;
typedef uint64_t u_int64_t;

/* Arduino-style min/max/abs helpers.  Kept as overloads rather than macros
 * because the Meshtastic/RadioLib sources include the C++ standard library
 * headers after Arduino.h. */
template <typename T, typename U>
constexpr auto min(T a, U b) {
    return (a < b) ? a : b;
}
template <typename T, typename U>
constexpr auto max(T a, U b) {
    return (a > b) ? a : b;
}
inline int abs(int v) {
    return (v < 0) ? -v : v;
}
#define constrain(amt, low, high) (((amt) < (low)) ? (low) : (((amt) > (high)) ? (high) : (amt)))

#define PI                             3.1415926535897932384626433832795
#define DEG_TO_RAD                     0.017453292519943295769236907684886
#define RAD_TO_DEG                     57.295779513082320876798154814105
#define radians(deg)                   ((deg) * DEG_TO_RAD)
#define degrees(rad)                   ((rad) * RAD_TO_DEG)
#define sq(x)                          ((x) * (x))
#define bitRead(value, bit)            (((value) >> (bit)) & 0x01)
#define bitSet(value, bit)             ((value) |= (1UL << (bit)))
#define bitClear(value, bit)           ((value) &= ~(1UL << (bit)))
#define bitWrite(value, bit, bitvalue) ((bitvalue) ? bitSet(value, bit) : bitClear(value, bit))
#define lowByte(w)                     ((uint8_t)((w) & 0xff))
#define highByte(w)                    ((uint8_t)((w) >> 8))
#define snprintf_P                     snprintf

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

void attachRadioInterrupt(voidFuncPtr handler);
void detachRadioInterrupt(void);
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
    String(const std::string& s)
        : _s(s) {
    }
    String(char c)
        : _s(1, c) {
    }
    template <typename T, typename = std::enable_if_t<std::is_arithmetic_v<T> && !std::is_same_v<T, char>>>
    String(T v) {
        char buf[40];
        if constexpr(std::is_floating_point_v<T>) {
            snprintf(buf, sizeof(buf), "%f", (double)v);
        } else if constexpr(std::is_signed_v<T>) {
            snprintf(buf, sizeof(buf), "%lld", (long long)v);
        } else {
            snprintf(buf, sizeof(buf), "%llu", (unsigned long long)v);
        }
        _s = buf;
    }
    String(double v, int decimals) {
        char buf[40];
        snprintf(buf, sizeof(buf), "%.*f", decimals, v);
        _s = buf;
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
    char charAt(size_t i) const {
        return (i < _s.size()) ? _s[i] : '\0';
    }
    char operator[](size_t i) const {
        return charAt(i);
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
    bool operator<(const String& o) const {
        return _s < o._s;
    }
    bool equals(const String& o) const {
        return _s == o._s;
    }
    bool equals(const char* o) const {
        return _s == (o ? o : "");
    }
    bool equalsIgnoreCase(const String& o) const {
        if(_s.size() != o._s.size()) {
            return false;
        }
        for(size_t i = 0; i < _s.size(); i++) {
            if(tolower((unsigned char)_s[i]) != tolower((unsigned char)o._s[i])) {
                return false;
            }
        }
        return true;
    }
    int compareTo(const String& o) const {
        return _s.compare(o._s);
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
    String operator+(char c) const {
        String r = *this;
        r._s += c;
        return r;
    }

    /* String + numeric (AVR String sum helper semantics) */
    template <typename T, typename = std::enable_if_t<std::is_arithmetic_v<T> && !std::is_same_v<T, char>>>
    String operator+(T v) const {
        String r = *this;
        r += String(v);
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
    template <typename T, typename = std::enable_if_t<std::is_arithmetic_v<T> && !std::is_same_v<T, char>>>
    String& operator+=(T v) {
        _s += String(v)._s;
        return *this;
    }

    bool startsWith(const String& prefix) const {
        return _s.rfind(prefix._s, 0) == 0;
    }
    bool startsWith(const char* prefix) const {
        return startsWith(String(prefix));
    }
    bool endsWith(const String& suffix) const {
        if(suffix._s.size() > _s.size()) {
            return false;
        }
        return _s.compare(_s.size() - suffix._s.size(), suffix._s.size(), suffix._s) == 0;
    }
    bool endsWith(const char* suffix) const {
        return endsWith(String(suffix));
    }
    int indexOf(char ch, size_t from = 0) const {
        size_t p = _s.find(ch, from);
        return (p == std::string::npos) ? -1 : (int)p;
    }
    int indexOf(const char* needle, size_t from = 0) const {
        if(needle == NULL) {
            return -1;
        }
        size_t p = _s.find(needle, from);
        return (p == std::string::npos) ? -1 : (int)p;
    }
    int indexOf(const String& needle, size_t from = 0) const {
        return indexOf(needle._s.c_str(), from);
    }
    int lastIndexOf(char ch) const {
        size_t p = _s.rfind(ch);
        return (p == std::string::npos) ? -1 : (int)p;
    }
    String substring(size_t beginIndex) const {
        if(beginIndex >= _s.size()) {
            return String();
        }
        return String(_s.substr(beginIndex));
    }
    String substring(size_t beginIndex, size_t endIndex) const {
        if(beginIndex >= _s.size() || endIndex <= beginIndex) {
            return String();
        }
        if(endIndex > _s.size()) {
            endIndex = _s.size();
        }
        return String(_s.substr(beginIndex, endIndex - beginIndex));
    }
    void trim() {
        size_t a = 0;
        while((a < _s.size()) && isspace((unsigned char)_s[a])) {
            a++;
        }
        size_t b = _s.size();
        while((b > a) && isspace((unsigned char)_s[b - 1])) {
            b--;
        }
        _s = _s.substr(a, b - a);
    }
    void toLowerCase() {
        for(char& c : _s) {
            c = (char)tolower((unsigned char)c);
        }
    }
    void toUpperCase() {
        for(char& c : _s) {
            c = (char)toupper((unsigned char)c);
        }
    }
    long toInt() const {
        return strtol(_s.c_str(), NULL, 10);
    }
    float toFloat() const {
        return (float)atof(_s.c_str());
    }
    double toDouble() const {
        return atof(_s.c_str());
    }
    void remove(size_t index) {
        if(index < _s.size()) {
            _s.erase(index);
        }
    }
    void remove(size_t index, size_t count) {
        if(index < _s.size()) {
            _s.erase(index, count);
        }
    }
    void replace(const String& find, const String& replace) {
        if(find._s.empty()) {
            return;
        }
        size_t pos = 0;
        while((pos = _s.find(find._s, pos)) != std::string::npos) {
            _s.replace(pos, find._s.size(), replace._s);
            pos += replace._s.size();
        }
    }
    void replace(const char* find, const char* repl) {
        replace(String(find), String(repl));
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
    void begin(unsigned long baud = 115200) {
        (void)baud;
    }
    explicit operator bool() const {
        return true;
    }
    int availableForWrite(void) {
        return 512;
    }

    using Print::write;
};

extern MeshUsbSerial Serial;

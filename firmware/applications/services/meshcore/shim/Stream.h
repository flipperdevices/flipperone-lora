/*
 * Minimal Arduino Stream class for the MeshCore compatibility layer.
 * Stream is the base of every IO MeshCore persists identities/prefs through
 * (File derives from it) and of the CDC bridge (Serial derives from it).
 */

#pragma once

#include "Print.h"

class Stream : public Print {
public:
    virtual int available() = 0;
    virtual int read() = 0;
    virtual int peek() = 0;

    /* No MeshCore call site sets a timeout: fixed default (Arduino semantics) */
    static constexpr unsigned long timeout_ms = 1000;

    size_t readBytes(uint8_t* buffer, size_t length);
    size_t readBytes(char* buffer, size_t length) {
        return readBytes((uint8_t*)buffer, length);
    }
};

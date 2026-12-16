/*
 * Minimal ArduinoJson API stub.
 *
 * CayenneLPP (third-party, unmodified) pulls in ArduinoJson for its JSON
 * decode helpers.  The mesh protocol companion node only ever *encodes* telemetry
 * (CayenneLPP::add*), never decodes it, so this stub only has to satisfy the
 * compiler: every setter is a no-op, objects own nothing.
 */

#pragma once

#include <stddef.h>
#include <stdint.h>

#include "Arduino.h" /* String */

class JsonObject;

/** Assignment target inside a JsonObject / JsonArray element */
class JsonVariant {
public:
    template <typename T>
    JsonVariant& operator=(const T&) {
        return *this;
    }

    JsonVariant& operator=(const String&) {
        return *this;
    }

    template <typename T>
    T to() {
        return T();
    }

    JsonObject operator[](const char*);
    JsonObject operator[](const String&);
};

class JsonObject {
public:
    JsonVariant operator[](const char*) {
        return JsonVariant();
    }

    JsonVariant operator[](const String&) {
        return JsonVariant();
    }
};

class JsonArray {
public:
    template <typename T>
    T add() {
        return T();
    }

    JsonVariant operator[](const char*) {
        return JsonVariant();
    }
};

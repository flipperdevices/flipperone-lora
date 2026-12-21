/*
 * Minimal Arduino Print class for the mesh protocol compatibility layer.
 *
 * Implements exactly the surface used by mesh protocol (ConfigSerializer,
 * Identity, Utils::printHex, MyMesh CLI rescue) plus what CayenneLPP references.
 */

#pragma once

#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

class String;

class Print {
public:
    virtual ~Print() {
    }

    virtual size_t write(uint8_t) = 0;
    virtual size_t write(const uint8_t* buffer, size_t size);
    size_t write(const char* str) {
        if(str == NULL) {
            return 0;
        }
        return write((const uint8_t*)str, strlen(str));
    }
    size_t write(const char* str, size_t size) {
        return write((const uint8_t*)str, size);
    }

    virtual void flush() {
    }

    size_t print(const char* s);
    size_t print(const String& s);
    size_t print(char c);
    size_t print(unsigned char v, int base = 10);
    size_t print(int v, int base = 10);
    size_t print(unsigned int v, int base = 10);
    size_t print(long v, int base = 10);
    size_t print(unsigned long v, int base = 10);
    size_t print(double v, int digits = 2);

    size_t println(void);
    size_t println(const char* s);
    size_t println(const String& s);
    size_t println(char c);
    size_t println(unsigned char v, int base = 10);
    size_t println(int v, int base = 10);
    size_t println(unsigned int v, int base = 10);
    size_t println(long v, int base = 10);
    size_t println(unsigned long v, int base = 10);
    size_t println(double v, int digits = 2);

    size_t printf(const char* fmt, ...) __attribute__((format(printf, 2, 3)));

protected:
    size_t printNumber(unsigned long v, uint8_t base);
};

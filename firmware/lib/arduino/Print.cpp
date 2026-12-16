#include "Arduino.h"

#include <cstdarg>
#include <cstdio>

size_t Print::write(const uint8_t* buffer, size_t size) {
    size_t n = 0;
    while(size--) {
        if(write(*buffer++)) {
            n++;
        } else {
            break;
        }
    }
    return n;
}

size_t Print::printNumber(unsigned long v, uint8_t base) {
    char buf[8 * sizeof(long) + 1];
    char* str = &buf[sizeof(buf) - 1];

    *str = '\0';

    if(base < 2) {
        base = 10;
    }

    do {
        unsigned long c = v % base;
        v /= base;
        *--str = (c < 10) ? ('0' + c) : ('A' + c - 10);
    } while(v);

    return write(str);
}

size_t Print::print(const char* s) {
    return (s != NULL) ? write(s) : 0;
}

size_t Print::print(const String& s) {
    return write((const uint8_t*)s.c_str(), s.length());
}

size_t Print::print(char c) {
    return write((uint8_t)c);
}

size_t Print::print(unsigned char v, int base) {
    return printNumber(v, base);
}

size_t Print::print(int v, int base) {
    if((base == 10) && (v < 0)) {
        size_t n = write('-');
        return n + printNumber((unsigned long)(-v), 10);
    }
    return printNumber((unsigned long)v, base);
}

size_t Print::print(unsigned int v, int base) {
    return printNumber(v, base);
}

size_t Print::print(long v, int base) {
    if((base == 10) && (v < 0)) {
        size_t n = write('-');
        return n + printNumber((unsigned long)(-v), 10);
    }
    return printNumber((unsigned long)v, base);
}

size_t Print::print(unsigned long v, int base) {
    return printNumber(v, base);
}

size_t Print::print(double v, int digits) {
    char buf[40];
    int n = snprintf(buf, sizeof(buf), "%.*f", digits, v);
    if(n <= 0) {
        return 0;
    }
    return write(buf);
}

size_t Print::println(void) {
    return write("\r\n");
}

size_t Print::println(const char* s) {
    size_t n = print(s);
    return n + println();
}

size_t Print::println(const String& s) {
    size_t n = print(s);
    return n + println();
}

size_t Print::println(char c) {
    size_t n = print(c);
    return n + println();
}

size_t Print::println(unsigned char v, int base) {
    size_t n = print(v, base);
    return n + println();
}

size_t Print::println(int v, int base) {
    size_t n = print(v, base);
    return n + println();
}

size_t Print::println(unsigned int v, int base) {
    size_t n = print(v, base);
    return n + println();
}

size_t Print::println(long v, int base) {
    size_t n = print(v, base);
    return n + println();
}

size_t Print::println(unsigned long v, int base) {
    size_t n = print(v, base);
    return n + println();
}

size_t Print::println(double v, int digits) {
    size_t n = print(v, digits);
    return n + println();
}

size_t Print::printf(const char* fmt, ...) {
    char buf[192];
    va_list args;
    va_start(args, fmt);
    int n = vsnprintf(buf, sizeof(buf), fmt, args);
    va_end(args);

    if(n <= 0) {
        return 0;
    }
    if((size_t)n >= sizeof(buf)) {
        n = sizeof(buf) - 1; /* truncated */
    }
    return write((const uint8_t*)buf, (size_t)n);
}

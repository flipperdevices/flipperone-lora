#include "Arduino.h"
#include <mesh_backend/mesh_ipc.h>

#include "hardware/sync.h"
#include "pico/stdlib.h"
#include "pico/time.h"

namespace {

unsigned long shim_millis(void) {
    return time_us_32() / 1000UL;
}

uint32_t rng_state = 0x9E3779B9u;

uint32_t rng_next(void) {
    uint32_t x = rng_state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    return rng_state = x;
}

} // namespace

/* ------------------------------------------------------------------------- *
 * Time
 * ------------------------------------------------------------------------- */

unsigned long millis(void) {
    return shim_millis();
}

unsigned long micros(void) {
    return time_us_32();
}

void delay(unsigned long ms) {
    uint32_t start = time_us_32();
    uint32_t duration_us = (uint32_t)ms * 1000UL;
    while((uint32_t)(time_us_32() - start) < duration_us) {
        mesh_ipc_poll();
        tight_loop_contents();
    }
}

void delayMicroseconds(unsigned int us) {
    busy_wait_us_32(us);
}

void yield(void) {
    mesh_ipc_poll();
}

/* ------------------------------------------------------------------------- *
 * Pseudo random numbers (seed initialisation comes from the radio RNG)
 * ------------------------------------------------------------------------- */

long random(long max_val) {
    if(max_val <= 0) {
        return 0;
    }
    return (long)(rng_next() % (uint32_t)max_val);
}

long random(long min_val, long max_val) {
    if(max_val <= min_val) {
        return min_val;
    }
    return min_val + random(max_val - min_val);
}

void randomSeed(unsigned long seed) {
    if(seed != 0) {
        rng_state = (uint32_t)seed;
    }
}

/* ------------------------------------------------------------------------- *
 * GPIO: every pin operation is forwarded to core 0 through the IPC mailbox
 * ------------------------------------------------------------------------- */

void pinMode(uint32_t pin, uint32_t mode) {
    mesh_ipc_call(MeshIpcOpGpioMode, (int32_t)pin, (int32_t)mode, 0, NULL, NULL, 0, NULL, 0, NULL);
}

void digitalWrite(uint32_t pin, uint32_t val) {
    mesh_ipc_call(MeshIpcOpGpioWrite, (int32_t)pin, (int32_t)val, 0, NULL, NULL, 0, NULL, 0, NULL);
}

int digitalRead(uint32_t pin) {
    int32_t result = mesh_ipc_call(MeshIpcOpGpioRead, (int32_t)pin, 0, 0, NULL, NULL, 0, NULL, 0, NULL);
    return (result != 0) ? 1 : 0;
}

/* Radio interrupts are consumed by the IPC radio wrapper through the shared
 * DIO1 sequence counter; the Arduino API entry points are no-ops. */
void attachInterrupt(uint32_t pin, voidFuncPtr handler, uint32_t mode) {
    (void)pin;
    (void)handler;
    (void)mode;
}

void detachInterrupt(uint32_t pin) {
    (void)pin;
}

/* ------------------------------------------------------------------------- *
 * Misc
 * ------------------------------------------------------------------------- */

long map(long x, long in_min, long in_max, long out_min, long out_max) {
    return (x - in_min) * (out_max - out_min) / (in_max - in_min) + out_min;
}

/* ------------------------------------------------------------------------- *
 * Serial: mesh protocol CDC interface bridged through the IPC rings
 * ------------------------------------------------------------------------- */

static int serial_peek_byte = -1;

size_t MeshUsbSerial::write(uint8_t b) {
    mesh_ipc_serial_write(&b, 1);
    return 1;
}

size_t MeshUsbSerial::write(const uint8_t* buffer, size_t size) {
    mesh_ipc_serial_write(buffer, size);
    return size;
}

int MeshUsbSerial::available(void) {
    return (int)(mesh_ipc_serial_available() + ((serial_peek_byte >= 0) ? 1U : 0U));
}

int MeshUsbSerial::read(void) {
    if(serial_peek_byte >= 0) {
        int b = serial_peek_byte;
        serial_peek_byte = -1;
        return b;
    }
    return mesh_ipc_serial_read_byte();
}

int MeshUsbSerial::peek(void) {
    if(serial_peek_byte < 0) {
        serial_peek_byte = mesh_ipc_serial_read_byte();
    }
    return serial_peek_byte;
}

void MeshUsbSerial::flush(void) {
}

MeshUsbSerial Serial;

/* ------------------------------------------------------------------------- *
 * AVR-style itoa family
 * ------------------------------------------------------------------------- */

static char* utoa_base(unsigned long v, char* buf, int base) {
    char tmp[34];
    int i = 0;

    if((base < 2) || (base > 36)) {
        base = 10;
    }

    do {
        unsigned long q = v / (unsigned)base;
        unsigned long r = v % (unsigned)base;
        tmp[i++] = (char)((r < 10) ? ('0' + r) : ('a' + r - 10));
        v = q;
    } while(v != 0);

    int j = 0;
    while(i > 0) {
        buf[j++] = tmp[--i];
    }
    buf[j] = '\0';
    return buf;
}

char* ltoa(long v, char* buf, int base) {
    if((v < 0) && (base == 10)) {
        buf[0] = '-';
        /* unsigned magnitude avoids overflow on LONG_MIN */
        utoa_base(0UL - (unsigned long)v, buf + 1, base);
        return buf;
    }
    return utoa_base((unsigned long)v, buf, base);
}

char* ultoa(unsigned long v, char* buf, int base) {
    return utoa_base(v, buf, base);
}

/* ------------------------------------------------------------------------- *
 * Unimplemented Arduino peripherals
 * ------------------------------------------------------------------------- */

unsigned long pulseIn(uint32_t pin, uint32_t state, unsigned long timeout) {
    (void)pin;
    (void)state;
    (void)timeout;
    return 0;
}

void tone(uint32_t pin, unsigned int frequency, unsigned long duration) {
    (void)pin;
    (void)frequency;
    (void)duration;
}

void noTone(uint32_t pin) {
    (void)pin;
}

void RP2040Class::reboot(void) {
    mesh_ipc_call(MeshIpcOpSystemReboot, 0, 0, 0, NULL, NULL, 0, NULL, 0, NULL);
    while(1) {
        __wfi();
    }
}

RP2040Class rp2040;

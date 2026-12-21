#include "Arduino.h"
#include <mesh_backend/mesh_ipc.h>

#include "hardware/sync.h"
#include "pico.h"
#include "pico/platform.h"
#include "pico/stdlib.h"
#include "pico/time.h"

namespace {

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
    return (unsigned long)(time_us_64() / 1000ULL);
}

unsigned long micros(void) {
    return (unsigned long)time_us_64();
}

/* Interrupt dispatch: the core 0 radio service handles the SX1262 DIO1
 * interrupt and pushes a radio event token through the core 0 -> core 1 SIO
 * FIFO. The core 1 SIO FIFO ISR calls mesh_arduino_radio_irq_dispatch()
 * directly, which runs the registered radio callback in interrupt context.
 * Core 1 masks interrupts inside mesh_ipc_call() and while parked for core 0
 * flash writes, so the callback never runs while XIP is disabled. */
namespace {

voidFuncPtr shim_radio_irq_handler = NULL;

} // namespace

extern "C" void __not_in_flash_func(mesh_arduino_radio_irq_dispatch)(void) {
    if(get_core_num() == 0u) {
        return;
    }
    voidFuncPtr radio_cb = shim_radio_irq_handler;
    if(radio_cb != NULL) {
        radio_cb();
    }
}

void delay(unsigned long ms) {
    uint32_t start = time_us_32();
    uint32_t duration_us = (uint32_t)ms * 1000UL;
    for(;;) {
        const uint32_t elapsed = time_us_32() - start;
        if(elapsed >= duration_us) {
            break;
        }
        if(duration_us - elapsed > 2000UL) {
            mesh_ipc_idle();
        } else {
            mesh_ipc_poll();
            tight_loop_contents();
        }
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
 * GPIO: core 1 has no board GPIO. The SX1262, SPI bus, receive front-end and
 * TX LED are owned by core 0; protocol code compiles against the Arduino GPIO
 * API but those calls are no-ops here.
 * ------------------------------------------------------------------------- */

void pinMode(uint32_t pin, uint32_t mode) {
    (void)pin;
    (void)mode;
}

void digitalWrite(uint32_t pin, uint32_t val) {
    (void)pin;
    (void)val;
}

int digitalRead(uint32_t pin) {
    (void)pin;
    return 0;
}

void attachRadioInterrupt(voidFuncPtr handler) {
    uint32_t irq_state = 0u;
    const bool is_core1 = get_core_num() != 0u;
    if(is_core1) {
        irq_state = save_and_disable_interrupts();
    }
    shim_radio_irq_handler = handler;
    if(is_core1) {
        restore_interrupts(irq_state);
    }
}

void detachRadioInterrupt(void) {
    uint32_t irq_state = 0u;
    const bool is_core1 = get_core_num() != 0u;
    if(is_core1) {
        irq_state = save_and_disable_interrupts();
    }
    shim_radio_irq_handler = NULL;
    if(is_core1) {
        restore_interrupts(irq_state);
    }
}

extern "C" __attribute__((weak)) size_t strlcpy(char* dst, const char* src, size_t size) {
    size_t srclen = strlen(src);
    if(size != 0) {
        size_t copy = (srclen >= size) ? (size - 1) : srclen;
        memcpy(dst, src, copy);
        dst[copy] = '\0';
    }
    return srclen;
}

extern "C" __attribute__((weak)) size_t strlcat(char* dst, const char* src, size_t size) {
    size_t dstlen = strnlen(dst, size);
    size_t srclen = strlen(src);
    if(dstlen == size) {
        return size + srclen;
    }
    size_t space = size - dstlen - 1;
    size_t copy = (srclen < space) ? srclen : space;
    memcpy(dst + dstlen, src, copy);
    dst[dstlen + copy] = '\0';
    return dstlen + srclen;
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

extern "C" void mesh_arduino_reset_state(void) {
    serial_peek_byte = -1;
    shim_radio_irq_handler = NULL;
    __dmb();
}

uint32_t RP2040Class::getFreeHeap(void) {
    /* Report an estimate; the shared Furi heap is managed on core 0. */
    return 128U * 1024U;
}

uint32_t RP2040Class::getTotalHeap(void) {
    return 256U * 1024U;
}

uint32_t RP2040Class::hwrand32(void) {
    return rng_next();
}

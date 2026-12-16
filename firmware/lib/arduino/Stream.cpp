#include "Stream.h"

#include "Arduino.h"
#include "pico/stdlib.h"

size_t Stream::readBytes(uint8_t* buffer, size_t length) {
    size_t count = 0;

    unsigned long deadline = millis() + timeout_ms;
    while(count < length) {
        int avail = available();
        if(avail > 0) {
            int c = read();
            if(c < 0) {
                break;
            }
            buffer[count++] = (uint8_t)c;
        } else if((long)(millis() - deadline) >= 0) {
            break; /* timeout */
        } else {
            yield();
            tight_loop_contents();
        }
    }

    return count;
}

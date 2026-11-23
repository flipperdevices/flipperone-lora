#include "cobs.h"

size_t cobs_encode(const uint8_t* data, size_t len, uint8_t* out) {
    if(len == 0) {
        return 0;
    }

    size_t read_index = 0;
    size_t write_index = 1;
    size_t code_index = 0;
    uint8_t code = 1;

    while(read_index < len) {
        if(data[read_index] == 0) {
            out[code_index] = code;
            code_index = write_index++;
            code = 1;
            read_index++;
        } else {
            out[write_index++] = data[read_index++];
            code++;
            if(code == 0xFF) {
                out[code_index] = code;
                code_index = write_index++;
                code = 1;
            }
        }
    }

    out[code_index] = code;
    return write_index;
}

bool cobs_decode(const uint8_t* data, size_t len, uint8_t* out, size_t* out_len) {
    size_t read_index = 0;
    size_t write_index = 0;

    while(read_index < len) {
        uint8_t code = data[read_index++];

        if(code == 0) {
            return false;
        }
        if((size_t)(code - 1) > (len - read_index)) {
            return false;
        }

        for(uint8_t i = 1; i < code; i++) {
            out[write_index++] = data[read_index++];
        }

        if(code != 0xFF && read_index < len) {
            out[write_index++] = 0;
        }
    }

    *out_len = write_index;
    return true;
}

/**
 * @file radio_cli_parse.c
 * @brief Number, hex and enum parsing plus the FSK enum tables for the CLI
 */
#include "radio_cli_i.h"

#include <cli/args.h>
#include <toolbox/strint.h>

#include <string.h>

bool radio_cli_parse_enum(FuriString* args, const RadioCliEnumPair* table, size_t count, int* value) {
    FuriString* word = furi_string_alloc();
    bool result = false;

    if(args_read_string_and_trim(args, word)) {
        for(size_t i = 0; i < count; i++) {
            if(furi_string_equal_str(word, table[i].name)) {
                *value = table[i].value;
                result = true;
                break;
            }
        }
    }

    furi_string_free(word);
    return result;
}

/** Infer the base of a number from its prefix: 0x/0X hex, 0b/0B binary, decimal otherwise */
static uint8_t radio_cli_number_base(const char* str) {
    if(str[0] == '0' && (str[1] == 'x' || str[1] == 'X')) {
        return 16;
    }
    if(str[0] == '0' && (str[1] == 'b' || str[1] == 'B')) {
        return 2;
    }
    return 10;
}

bool radio_cli_parse_u32(FuriString* args, uint32_t* value) {
    FuriString* word = furi_string_alloc();
    bool result = false;

    if(args_read_string_and_trim(args, word)) {
        const char* str = furi_string_get_cstr(word);
        uint32_t parsed;
        char* end = NULL;
        if(strint_to_uint32(str, &end, &parsed, radio_cli_number_base(str)) == StrintParseNoError) {
            *value = parsed;
            result = true;
        }
    }

    furi_string_free(word);
    return result;
}

bool radio_cli_parse_i32(FuriString* args, int32_t* value) {
    FuriString* word = furi_string_alloc();
    bool result = false;

    if(args_read_string_and_trim(args, word)) {
        const char* str = furi_string_get_cstr(word);
        int32_t parsed;
        char* end = NULL;
        const char* digits = str + ((str[0] == '-' || str[0] == '+') ? 1 : 0);
        if(strint_to_int32(str, &end, &parsed, radio_cli_number_base(digits)) == StrintParseNoError) {
            *value = parsed;
            result = true;
        }
    }

    furi_string_free(word);
    return result;
}

bool radio_cli_parse_hex(FuriString* args, uint8_t* bytes, size_t max, size_t* len) {
    const char* cstr = furi_string_get_cstr(args);

    /* count hex digit pairs */
    size_t digits = 0;
    for(size_t i = 0; i < furi_string_size(args); i++) {
        char c = cstr[i];
        if((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F')) {
            digits++;
        } else if(c == ' ' || c == ':') {
            continue;
        } else {
            return false;
        }
    }

    size_t count = (digits + 1) / 2;
    if(count == 0 || count > max) {
        return false;
    }

    /* args_read_hex_bytes expects exactly 2 chars per byte */
    FuriString* compact = furi_string_alloc();
    for(size_t i = 0; i < furi_string_size(args); i++) {
        char c = cstr[i];
        if((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F')) {
            furi_string_push_back(compact, c);
        }
    }
    if((furi_string_size(compact) % 2) != 0) {
        furi_string_push_back(compact, '0');
    }

    bool result = args_read_hex_bytes(compact, bytes, count);
    furi_string_free(compact);

    if(result) {
        *len = count;
    }
    return result;
}

void radio_cli_print_hex(const uint8_t* data, size_t len) {
    for(size_t i = 0; i < len; i++) {
        printf("%02x", data[i]);
    }
}

const RadioCliEnumPair radio_cli_shaping_table[] = {
    {"none", Sx1262FskShapingNone},
    {"0.3", Sx1262FskShapingBt0_3},
    {"0.5", Sx1262FskShapingBt0_5},
    {"0.7", Sx1262FskShapingBt0_7},
    {"1.0", Sx1262FskShapingBt1_0},
};

const RadioCliEnumPair radio_cli_preamble_detect_table[] = {
    {"off", Sx1262FskPreambleDetectOff},
    {"8", Sx1262FskPreambleDetect8},
    {"16", Sx1262FskPreambleDetect16},
    {"24", Sx1262FskPreambleDetect24},
    {"32", Sx1262FskPreambleDetect32},
};

const RadioCliEnumPair radio_cli_crc_table[] = {
    {"off", Sx1262FskCrcOff},
    {"1", Sx1262FskCrc1Byte},
    {"2", Sx1262FskCrc2Byte},
    {"1i", Sx1262FskCrc1ByteInverted},
    {"2i", Sx1262FskCrc2ByteInverted},
};

#include "rpc_framing.h"
#include "cobs.h"
#include "crc16.h"

#include <string.h>

size_t rpc_framing_encode(const uint8_t* payload, size_t len, uint8_t* out, size_t out_max) {
    if(payload == NULL || len == 0 || len > RPC_FRAMING_MAX_PAYLOAD) {
        return 0;
    }

    uint8_t body[RPC_FRAMING_MAX_PAYLOAD + 2];
    memcpy(body, payload, len);
    uint16_t crc = crc16_ccitt_false(payload, len);
    body[len] = (uint8_t)(crc & 0xFFU);
    body[len + 1] = (uint8_t)(crc >> 8);

    size_t encoded_len = cobs_encode(body, len + 2, out);
    if(encoded_len == 0 || (encoded_len + 1) > out_max) {
        return 0;
    }

    out[encoded_len] = RPC_FRAMING_DELIMITER;
    return encoded_len + 1;
}

void rpc_framing_parser_init(RpcFramingParser* parser) {
    parser->len = 0;
    parser->frames = 0;
    parser->errors = 0;
}

static void rpc_framing_parser_process(RpcFramingParser* parser, RpcFramingFrameCallback callback, void* context) {
    if(parser->len == 0) {
        // empty frame between delimiters, ignore
        return;
    }

    uint8_t decoded[RPC_FRAMING_MAX_PAYLOAD + 2];
    size_t decoded_len = 0;

    do {
        if(!cobs_decode(parser->buf, parser->len, decoded, &decoded_len)) {
            parser->errors++;
            break;
        }
        if(decoded_len < 2) {
            parser->errors++;
            break;
        }

        size_t payload_len = decoded_len - 2;
        uint16_t crc_rx = (uint16_t)decoded[payload_len] | ((uint16_t)decoded[payload_len + 1] << 8);
        if(crc16_ccitt_false(decoded, payload_len) != crc_rx) {
            parser->errors++;
            break;
        }

        parser->frames++;
        if(callback != NULL) {
            callback(decoded, payload_len, context);
        }
    } while(false);

    parser->len = 0;
}

void rpc_framing_parser_feed(
    RpcFramingParser* parser,
    const uint8_t* data,
    size_t len,
    RpcFramingFrameCallback callback,
    void* context) {
    for(size_t i = 0; i < len; i++) {
        uint8_t byte = data[i];

        if(byte == RPC_FRAMING_DELIMITER) {
            rpc_framing_parser_process(parser, callback, context);
            continue;
        }

        if(parser->len >= sizeof(parser->buf)) {
            // oversized frame, drop it and resync on the next delimiter
            parser->errors++;
            parser->len = 0;
            continue;
        }

        parser->buf[parser->len++] = byte;
    }
}

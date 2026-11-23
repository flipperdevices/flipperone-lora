#include "../test_assert.h"

#include <rpc_framing.h>

#include <stdlib.h>

#define MAX_FRAMES (16U)

typedef struct {
    uint8_t payload[RPC_FRAMING_MAX_PAYLOAD];
    size_t len;
    uint32_t count;
} FrameSink;

static void frame_received(const uint8_t* payload, size_t len, void* context) {
    FrameSink* sink = context;
    if(sink->count < MAX_FRAMES) {
        memcpy(sink->payload, payload, len > sizeof(sink->payload) ? sizeof(sink->payload) : len);
        sink->len = len;
    }
    sink->count++;
}

static void test_roundtrip_split_feeds(const uint8_t* payload, size_t len) {
    uint8_t encoded[RPC_FRAMING_ENCODED_MAX];
    size_t encoded_len = rpc_framing_encode(payload, len, encoded, sizeof(encoded));
    ASSERT_TRUE(encoded_len > 0);
    ASSERT_EQ_INT(encoded[encoded_len - 1], RPC_FRAMING_DELIMITER);

    /* feed the frame one byte at a time */
    RpcFramingParser parser;
    rpc_framing_parser_init(&parser);
    FrameSink sink = {0};

    for(size_t i = 0; i < encoded_len; i++) {
        rpc_framing_parser_feed(&parser, &encoded[i], 1, frame_received, &sink);
    }

    ASSERT_EQ_INT(sink.count, 1);
    ASSERT_EQ_INT(sink.len, len);
    ASSERT_EQ_MEM(sink.payload, payload, len);
    ASSERT_EQ_INT(parser.errors, 0);
    ASSERT_EQ_INT(parser.frames, 1);
}

MU_TEST(framing_roundtrip) {
    /* roundtrip of various payloads */
    uint8_t small[] = {0x01};
    test_roundtrip_split_feeds(small, 1);

    uint8_t text[] = "hello radio modem";
    test_roundtrip_split_feeds(text, sizeof(text) - 1);

    uint8_t binary[300];
    for(size_t i = 0; i < sizeof(binary); i++) binary[i] = (uint8_t)(i * 7);
    test_roundtrip_split_feeds(binary, 255);
    test_roundtrip_split_feeds(binary, 300);

    /* multiple frames in one chunk */
    {
        uint8_t frame1[16], frame2[16];
        uint8_t chunk[64];
        size_t len1 = rpc_framing_encode((const uint8_t*)"aaa", 3, frame1, sizeof(frame1));
        size_t len2 = rpc_framing_encode((const uint8_t*)"bbb", 3, frame2, sizeof(frame2));
        memcpy(chunk, frame1, len1);
        memcpy(chunk + len1, frame2, len2);

        RpcFramingParser parser;
        rpc_framing_parser_init(&parser);
        FrameSink sink = {0};
        rpc_framing_parser_feed(&parser, chunk, len1 + len2, frame_received, &sink);
        ASSERT_EQ_INT(sink.count, 2);
        ASSERT_EQ_INT(parser.frames, 2);
    }

    /* corrupted byte is detected by CRC, parser recovers */
    {
        uint8_t encoded[RPC_FRAMING_ENCODED_MAX];
        uint8_t corrupted[RPC_FRAMING_ENCODED_MAX];
        size_t len = rpc_framing_encode(binary, 32, encoded, sizeof(encoded));
        memcpy(corrupted, encoded, len);
        corrupted[1] ^= 0xFF; /* flip bits in the middle of the frame */

        RpcFramingParser parser;
        rpc_framing_parser_init(&parser);
        FrameSink sink = {0};
        rpc_framing_parser_feed(&parser, corrupted, len, frame_received, &sink);
        ASSERT_EQ_INT(sink.count, 0);
        ASSERT_EQ_INT(parser.errors, 1);

        /* the next good frame is still parsed */
        rpc_framing_parser_feed(&parser, encoded, len, frame_received, &sink);
        ASSERT_EQ_INT(sink.count, 1);
        ASSERT_EQ_INT(parser.frames, 1);
    }

    /* oversized garbage between delimiters is dropped */
    {
        uint8_t garbage[RPC_FRAMING_ENCODED_MAX + 32];
        memset(garbage, 0xAA, sizeof(garbage));
        garbage[sizeof(garbage) - 1] = RPC_FRAMING_DELIMITER;

        RpcFramingParser parser;
        rpc_framing_parser_init(&parser);
        FrameSink sink = {0};
        rpc_framing_parser_feed(&parser, garbage, sizeof(garbage), frame_received, &sink);
        ASSERT_EQ_INT(sink.count, 0);
        ASSERT_TRUE(parser.errors > 0);
    }

    /* encoder rejects oversize payloads */
    {
        uint8_t encoded[RPC_FRAMING_ENCODED_MAX];
        ASSERT_EQ_INT(rpc_framing_encode(binary, RPC_FRAMING_MAX_PAYLOAD + 1, encoded, sizeof(encoded)), 0);
        ASSERT_EQ_INT(rpc_framing_encode(binary, 0, encoded, sizeof(encoded)), 0);
    }
}

MU_TEST_SUITE(framing_suite) {
    MU_RUN_TEST(framing_roundtrip);
}

int run_framing_test(void) {
    MU_RUN_SUITE(framing_suite);
    return MU_EXIT_CODE;
}

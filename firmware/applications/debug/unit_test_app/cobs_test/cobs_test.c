#include "../test_assert.h"

#include <cobs.h>

static void test_cobs_roundtrip(const uint8_t* data, size_t len) {
    uint8_t encoded[COBS_ENCODED_MAX(300)];
    uint8_t decoded[300];
    size_t decoded_len = 0;

    size_t encoded_len = cobs_encode(data, len, encoded);
    if(len == 0) {
        ASSERT_EQ_INT(encoded_len, 0);
        return;
    }

    ASSERT_TRUE(encoded_len > 0);
    ASSERT_TRUE(cobs_decode(encoded, encoded_len, decoded, &decoded_len));
    ASSERT_EQ_INT(decoded_len, len);
    ASSERT_EQ_MEM(decoded, data, len);

    /* no zero bytes in the encoded stream */
    for(size_t i = 0; i < encoded_len; i++) {
        ASSERT_TRUE(encoded[i] != 0);
    }
}

MU_TEST(cobs_roundtrip_short) {
    /* empty input */
    test_cobs_roundtrip(NULL, 0);

    /* single bytes */
    uint8_t zero[] = {0x00};
    uint8_t nonzero[] = {0x42};
    test_cobs_roundtrip(zero, 1);
    test_cobs_roundtrip(nonzero, 1);

    /* zeros and data mix */
    uint8_t mixed[] = {0x00, 0x11, 0x00, 0x22, 0x00, 0x00, 0x33};
    test_cobs_roundtrip(mixed, sizeof(mixed));

    /* all zeros */
    uint8_t zeros[64] = {0};
    test_cobs_roundtrip(zeros, sizeof(zeros));
}

MU_TEST(cobs_roundtrip_long) {
    uint8_t seq[255];
    for(size_t i = 0; i < sizeof(seq); i++) seq[i] = (uint8_t)(i + 1);

    test_cobs_roundtrip(seq, sizeof(seq));
    test_cobs_roundtrip(seq, 254);
    test_cobs_roundtrip(seq, 253);
}

MU_TEST(cobs_known_vectors) {
    uint8_t in1[] = {0x00};
    uint8_t enc[8];
    ASSERT_EQ_INT(cobs_encode(in1, 1, enc), 2);
    ASSERT_EQ_INT(enc[0], 0x01);
    ASSERT_EQ_INT(enc[1], 0x01);

    uint8_t in2[] = {0x11, 0x22, 0x00, 0x33};
    ASSERT_EQ_INT(cobs_encode(in2, 4, enc), 5);
    ASSERT_EQ_INT(enc[0], 0x03);
    ASSERT_EQ_INT(enc[1], 0x11);
    ASSERT_EQ_INT(enc[2], 0x22);
    ASSERT_EQ_INT(enc[3], 0x02);
    ASSERT_EQ_INT(enc[4], 0x33);
}

MU_TEST(cobs_decode_errors) {
    size_t decoded_len = 0;
    uint8_t decoded[16];

    uint8_t bad_code_too_long[] = {0x05, 0x11, 0x22};
    ASSERT_TRUE(!cobs_decode(bad_code_too_long, 3, decoded, &decoded_len));

    uint8_t zero_in_stream[] = {0x02, 0x11, 0x00};
    ASSERT_TRUE(!cobs_decode(zero_in_stream, 3, decoded, &decoded_len));
}

MU_TEST_SUITE(cobs_suite) {
    MU_RUN_TEST(cobs_roundtrip_short);
    MU_RUN_TEST(cobs_roundtrip_long);
    MU_RUN_TEST(cobs_known_vectors);
    MU_RUN_TEST(cobs_decode_errors);
}

int run_cobs_test(void) {
    MU_RUN_SUITE(cobs_suite);
    return MU_EXIT_CODE;
}

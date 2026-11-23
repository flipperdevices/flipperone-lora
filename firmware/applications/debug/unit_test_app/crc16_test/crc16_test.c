#include "../test_assert.h"

#include <crc16.h>

MU_TEST(crc16_values) {
    /* standard check value for CRC-16/CCITT-FALSE */
    const uint8_t check[] = "123456789";
    ASSERT_EQ_INT(crc16_ccitt_false(check, 9), 0x29B1);

    /* empty input returns the initial value */
    ASSERT_EQ_INT(crc16_ccitt_false(NULL, 0), 0xFFFF);

    /* incremental update matches the one shot call */
    uint16_t crc = crc16_ccitt_false_update(CRC16_CCITT_FALSE_INIT, check, 4);
    crc = crc16_ccitt_false_update(crc, &check[4], 5);
    ASSERT_EQ_INT(crc, 0x29B1);

    /* a single flipped bit changes the result */
    uint8_t corrupted[] = "123456788";
    ASSERT_TRUE(crc16_ccitt_false(corrupted, 9) != 0x29B1);
}

MU_TEST_SUITE(crc16_suite) {
    MU_RUN_TEST(crc16_values);
}

int run_crc16_test(void) {
    MU_RUN_SUITE(crc16_suite);
    return MU_EXIT_CODE;
}

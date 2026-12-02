/**
 * @file frontend_test.c
 * @brief Which band filter a carrier picks, and the codes the select lines take
 *
 * The pins themselves are not exercised here: the choice is a pure function of
 * the frequency and the band edges in board_config.h, and that is what these
 * tests pin down.
 */
#include "../test_assert.h"

#include <board_config.h>
#include <radio/radio_frontend.h>

MU_TEST(test_a_carrier_inside_a_band_picks_its_filter) {
    ASSERT_EQ_INT(
        radio_frontend_filter_for_frequency(BOARD_RADIO_FILTER_868_MIN_HZ),
        RadioFrontendFilter868);
    ASSERT_EQ_INT(radio_frontend_filter_for_frequency(868600000UL), RadioFrontendFilter868);
    ASSERT_EQ_INT(
        radio_frontend_filter_for_frequency(BOARD_RADIO_FILTER_868_MAX_HZ),
        RadioFrontendFilter868);

    ASSERT_EQ_INT(
        radio_frontend_filter_for_frequency(BOARD_RADIO_FILTER_915_MIN_HZ),
        RadioFrontendFilter915);
    ASSERT_EQ_INT(radio_frontend_filter_for_frequency(915000000UL), RadioFrontendFilter915);
    ASSERT_EQ_INT(
        radio_frontend_filter_for_frequency(BOARD_RADIO_FILTER_915_MAX_HZ),
        RadioFrontendFilter915);
}

MU_TEST(test_a_carrier_outside_the_bands_takes_the_bypass) {
    ASSERT_EQ_INT(
        radio_frontend_filter_for_frequency(BOARD_RADIO_FILTER_868_MIN_HZ - 1UL),
        RadioFrontendFilterBypass);
    ASSERT_EQ_INT(
        radio_frontend_filter_for_frequency(BOARD_RADIO_FILTER_868_MAX_HZ + 1UL),
        RadioFrontendFilterBypass);
    /* between the two bands, and well outside both */
    ASSERT_EQ_INT(radio_frontend_filter_for_frequency(900000000UL), RadioFrontendFilterBypass);
    ASSERT_EQ_INT(radio_frontend_filter_for_frequency(433920000UL), RadioFrontendFilterBypass);
    ASSERT_EQ_INT(radio_frontend_filter_for_frequency(150000000UL), RadioFrontendFilterBypass);
    ASSERT_EQ_INT(radio_frontend_filter_for_frequency(960000000UL), RadioFrontendFilterBypass);
}

MU_TEST(test_nothing_configured_isolates_the_input) {
    /* 0 Hz is "no carrier yet": the safe code, not the bypass */
    ASSERT_EQ_INT(radio_frontend_filter_for_frequency(0), RadioFrontendFilterIsolate);
}

MU_TEST(test_the_codes_are_the_pin_pattern) {
    /* the enum values are what the two select lines take: 00, 01, 10, 11 */
    ASSERT_EQ_INT(RadioFrontendFilterIsolate, 0x00);
    ASSERT_EQ_INT(RadioFrontendFilter915, 0x01);
    ASSERT_EQ_INT(RadioFrontendFilter868, 0x02);
    ASSERT_EQ_INT(RadioFrontendFilterBypass, 0x03);

    /* and the bands are ordered and apart, or one would shadow the other */
    ASSERT_TRUE(BOARD_RADIO_FILTER_868_MIN_HZ < BOARD_RADIO_FILTER_868_MAX_HZ);
    ASSERT_TRUE(BOARD_RADIO_FILTER_915_MIN_HZ < BOARD_RADIO_FILTER_915_MAX_HZ);
    ASSERT_TRUE(BOARD_RADIO_FILTER_868_MAX_HZ < BOARD_RADIO_FILTER_915_MIN_HZ);
}

MU_TEST_SUITE(frontend_suite) {
    MU_RUN_TEST(test_a_carrier_inside_a_band_picks_its_filter);
    MU_RUN_TEST(test_a_carrier_outside_the_bands_takes_the_bypass);
    MU_RUN_TEST(test_nothing_configured_isolates_the_input);
    MU_RUN_TEST(test_the_codes_are_the_pin_pattern);
}

int run_frontend_test(void) {
    MU_RUN_SUITE(frontend_suite);
    return MU_EXIT_CODE;
}

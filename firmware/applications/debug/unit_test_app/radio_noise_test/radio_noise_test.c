/**
 * @file radio_noise_test.c
 * @brief The background noise floor: which samples count, and what they average to
 */
#include "../test_assert.h"

#include <radio/radio_i.h>

/** One sample per call, the way the timer feeds them in. */
MU_TEST(test_a_window_of_quiet_samples_averages_to_itself) {
    RadioNoise noise = {0};
    for(uint16_t i = 0; i < RADIO_NOISE_SAMPLES; i++) {
        bool done = radio_noise_add(&noise, -110);
        ASSERT_EQ_INT(done, (i + 1) == RADIO_NOISE_SAMPLES);
    }
    ASSERT_EQ_INT(noise.floor_dbm, -110);
    ASSERT_EQ_INT(noise.count, RADIO_NOISE_SAMPLES);
}

MU_TEST(test_the_floor_is_the_mean_of_the_window) {
    RadioNoise noise = {0};
    for(uint16_t i = 0; i < RADIO_NOISE_SAMPLES; i++) {
        /* -101 and -103 alternate: the mean is -102 */
        radio_noise_add(&noise, (i % 2) ? -101 : -103);
    }
    ASSERT_EQ_INT(noise.floor_dbm, -102);
}

MU_TEST(test_a_carrier_is_what_the_floor_reports) {
    /* A generator on the channel makes every sample its level: the window must
     * still fill and say so, rather than wait for a quiet moment that never
     * comes. */
    RadioNoise noise = {0};
    for(uint16_t i = 0; i < RADIO_NOISE_SAMPLES; i++) {
        bool done = radio_noise_add(&noise, -40);
        ASSERT_EQ_INT(done, (i + 1) == RADIO_NOISE_SAMPLES);
    }
    ASSERT_EQ_INT(noise.floor_dbm, -40);
}

MU_TEST(test_a_mixed_window_averages_both) {
    RadioNoise noise = {0};
    for(uint16_t i = 0; i < RADIO_NOISE_SAMPLES; i++) {
        /* half a quiet channel, half a carrier: the mean of -100 and -60 */
        radio_noise_add(&noise, (i % 2) ? -60 : -100);
    }
    ASSERT_EQ_INT(noise.floor_dbm, -80);
}

MU_TEST(test_a_full_window_waits_for_a_restart) {
    RadioNoise noise = {0};
    for(uint16_t i = 0; i < RADIO_NOISE_SAMPLES; i++) {
        radio_noise_add(&noise, -105);
    }

    ASSERT_TRUE(!radio_noise_add(&noise, -106));
    ASSERT_EQ_INT(noise.count, RADIO_NOISE_SAMPLES);
    ASSERT_EQ_INT(noise.floor_dbm, -105);

    /* A restart empties the window and counts again, the floor stays visible
     * until the new window replaces it */
    radio_noise_restart(&noise);
    ASSERT_EQ_INT(noise.count, 0);
    ASSERT_EQ_INT(noise.floor_dbm, -105);
    ASSERT_TRUE(!radio_noise_add(&noise, -106));
    ASSERT_EQ_INT(noise.count, 1);
}

MU_TEST(test_the_floor_has_a_lower_bound) {
    RadioNoise noise = {0};
    for(uint16_t i = 0; i < RADIO_NOISE_SAMPLES; i++) {
        radio_noise_add(&noise, (int16_t)(RADIO_NOISE_MIN_DBM - 20));
    }
    ASSERT_EQ_INT(noise.floor_dbm, RADIO_NOISE_MIN_DBM);
}

MU_TEST(test_the_first_window_counts_every_sample) {
    /* The first window has nothing to compare against: every sample counts. */
    RadioNoise noise = {0};
    for(uint16_t i = 0; i < RADIO_NOISE_SAMPLES; i++) {
        radio_noise_add(&noise, -40);
    }
    ASSERT_EQ_INT(noise.floor_dbm, -40);
}

MU_TEST_SUITE(radio_noise_suite) {
    MU_RUN_TEST(test_a_window_of_quiet_samples_averages_to_itself);
    MU_RUN_TEST(test_the_floor_is_the_mean_of_the_window);
    MU_RUN_TEST(test_a_carrier_is_what_the_floor_reports);
    MU_RUN_TEST(test_a_mixed_window_averages_both);
    MU_RUN_TEST(test_a_full_window_waits_for_a_restart);
    MU_RUN_TEST(test_the_floor_has_a_lower_bound);
    MU_RUN_TEST(test_the_first_window_counts_every_sample);
}

int run_radio_noise_test(void) {
    MU_RUN_SUITE(radio_noise_suite);
    return MU_EXIT_CODE;
}

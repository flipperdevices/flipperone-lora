/**
 * @file radio_limits_test.c
 * @brief The board transmit window: what the radio service accepts and refuses
 */
#include "../test_assert.h"

#include <board_config.h>

#include <radio/radio_i.h>

static Sx1262Config make_config(uint32_t frequency, int8_t power) {
    Sx1262Config config;
    sx1262_config_defaults(&config, Sx1262ModulationLora);
    config.frequency = frequency;
    config.tx_power = power;
    return config;
}

MU_TEST(test_the_window_ends_are_accepted) {
    const Sx1262Config low = make_config(BOARD_RADIO_FREQ_MIN_HZ, BOARD_RADIO_POWER_MIN_DBM);
    ASSERT_TRUE(radio_service_config_within_board_limits(&low));

    const Sx1262Config high = make_config(BOARD_RADIO_FREQ_MAX_HZ, BOARD_RADIO_POWER_MAX_DBM);
    ASSERT_TRUE(radio_service_config_within_board_limits(&high));
}

MU_TEST(test_a_frequency_outside_the_window_is_refused) {
    const Sx1262Config below = make_config(BOARD_RADIO_FREQ_MIN_HZ - 1UL, 14);
    ASSERT_TRUE(!radio_service_config_within_board_limits(&below));

    const Sx1262Config above = make_config(BOARD_RADIO_FREQ_MAX_HZ + 1UL, 14);
    ASSERT_TRUE(!radio_service_config_within_board_limits(&above));
}

MU_TEST(test_a_power_outside_the_window_is_refused) {
    const Sx1262Config below = make_config(868000000UL, BOARD_RADIO_POWER_MIN_DBM - 1);
    ASSERT_TRUE(!radio_service_config_within_board_limits(&below));

    const Sx1262Config above = make_config(868000000UL, BOARD_RADIO_POWER_MAX_DBM + 1);
    ASSERT_TRUE(!radio_service_config_within_board_limits(&above));
}

MU_TEST(test_the_board_window_is_inside_the_chip_window) {
    /* the driver validates 150..960 MHz and -9..22 dBm; a board range outside
     * those could never be applied */
    ASSERT_TRUE(BOARD_RADIO_FREQ_MIN_HZ >= 150000000UL);
    ASSERT_TRUE(BOARD_RADIO_FREQ_MAX_HZ <= 960000000UL);
    ASSERT_TRUE(BOARD_RADIO_POWER_MIN_DBM >= -9);
    ASSERT_TRUE(BOARD_RADIO_POWER_MAX_DBM <= 22);
    ASSERT_TRUE(BOARD_RADIO_FREQ_MIN_HZ < BOARD_RADIO_FREQ_MAX_HZ);
    ASSERT_TRUE(BOARD_RADIO_POWER_MIN_DBM < BOARD_RADIO_POWER_MAX_DBM);
}

MU_TEST(test_the_chip_power_is_the_front_end_gain_less) {
    const Sx1262Config requested = make_config(868000000UL, 14);
    Sx1262Config chip;
    radio_service_config_to_chip(&requested, &chip);

    ASSERT_EQ_INT(chip.tx_power, 14 - BOARD_RADIO_FE_GAIN_DB);
    /* the request itself is not rewritten: the host reads back its own number */
    ASSERT_EQ_INT(requested.tx_power, 14);
    /* and the board options are stamped on the copy */
    ASSERT_EQ_INT(chip.pa_duty_cycle, BOARD_SX1262_PA_DUTY_CYCLE);
    ASSERT_EQ_INT(chip.hp_max, BOARD_SX1262_HP_MAX);
    ASSERT_EQ_INT(chip.tcxo_voltage, BOARD_SX1262_TCXO_VOLTAGE);
    ASSERT_EQ_INT(chip.frequency, requested.frequency);
}

MU_TEST(test_the_gain_moves_the_power_and_nothing_else) {
    const Sx1262Config requested = make_config(915000000UL, 0);
    Sx1262Config chip;
    radio_service_config_to_chip(&requested, &chip);

    ASSERT_EQ_INT(chip.frequency, 915000000UL);
    ASSERT_EQ_INT(chip.tx_power, 0 - BOARD_RADIO_FE_GAIN_DB);
    ASSERT_EQ_INT(chip.modulation, requested.modulation);
}

MU_TEST_SUITE(radio_limits_suite) {
    MU_RUN_TEST(test_the_window_ends_are_accepted);
    MU_RUN_TEST(test_a_frequency_outside_the_window_is_refused);
    MU_RUN_TEST(test_a_power_outside_the_window_is_refused);
    MU_RUN_TEST(test_the_board_window_is_inside_the_chip_window);
    MU_RUN_TEST(test_the_chip_power_is_the_front_end_gain_less);
    MU_RUN_TEST(test_the_gain_moves_the_power_and_nothing_else);
}

int run_radio_limits_test(void) {
    MU_RUN_SUITE(radio_limits_suite);
    return MU_EXIT_CODE;
}

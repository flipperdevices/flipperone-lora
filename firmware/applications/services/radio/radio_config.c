/**
 * @file radio_config.c
 * @brief Board level radio configuration helpers
 */
#include "radio_i.h"

#include <board_config.h>

void radio_service_apply_board_config(Sx1262Config* config) {
    config->tcxo_voltage = BOARD_SX1262_TCXO_VOLTAGE;
    config->tcxo_delay_us = BOARD_SX1262_TCXO_DELAY_US;
    config->use_ldo = BOARD_SX1262_USE_LDO;
    config->dio2_rf_switch = BOARD_SX1262_DIO2_RF_SWITCH;
    config->pa_duty_cycle = BOARD_SX1262_PA_DUTY_CYCLE;
    config->hp_max = BOARD_SX1262_HP_MAX;
    config->fallback_mode = BOARD_SX1262_FALLBACK_MODE;
    config->rx_sensitivity_patch = BOARD_SX1262_RX_SENSITIVITY_PATCH;
}

bool radio_service_config_within_board_limits(const Sx1262Config* config) {
    furi_check(config);

    if(config->frequency < BOARD_RADIO_FREQ_MIN_HZ ||
       config->frequency > BOARD_RADIO_FREQ_MAX_HZ) {
        return false;
    }
    if(config->tx_power < BOARD_RADIO_POWER_MIN_DBM ||
       config->tx_power > BOARD_RADIO_POWER_MAX_DBM) {
        return false;
    }
    return true;
}

void radio_service_config_to_chip(const Sx1262Config* requested, Sx1262Config* chip) {
    furi_check(requested);
    furi_check(chip);

    *chip = *requested;
    radio_service_apply_board_config(chip);
    /* the host asks at the antenna, the chip gets requested - gain */
    chip->tx_power = (int8_t)((int)requested->tx_power - BOARD_RADIO_FE_GAIN_DB);
}

void radio_service_get_default_config(Sx1262Config* config, Sx1262Modulation modulation) {
    furi_check(config);

    sx1262_config_defaults(config, modulation);
    radio_service_apply_board_config(config);
}

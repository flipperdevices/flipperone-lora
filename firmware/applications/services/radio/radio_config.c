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
}

void radio_service_get_default_config(Sx1262Config* config, Sx1262Modulation modulation) {
    furi_check(config);

    sx1262_config_defaults(config, modulation);
    radio_service_apply_board_config(config);
}

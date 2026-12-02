/**
 * @file board_config.h
 * @brief Board level hardware configuration
 *
 * Hardware options that are fixed by the board design (radio wiring and
 * power supply). They are intentionally not part of the host protocol.
 */
#pragma once

#include <stdbool.h>

#include <sx1262/sx1262.h>

/* ---------------------------------------------------------------- */
/* SX1262 wiring and power                                          */
/* ---------------------------------------------------------------- */

/** TCXO supply voltage driven from DIO3, Sx1262TcxoNone if no TCXO */
#define BOARD_SX1262_TCXO_VOLTAGE (Sx1262Tcxo1V8)

/** TCXO startup time in us */
#define BOARD_SX1262_TCXO_DELAY_US (5000U)

/** Regulator mode: true = LDO, false = DC-DC (requires the DC-DC inductor) */
#define BOARD_SX1262_USE_LDO (false)

/** DIO2 drives the TX enable of the RF switch */
#define BOARD_SX1262_DIO2_RF_SWITCH (true)

/* ---------------------------------------------------------------- */
/* SX1262 PA                                                        */
/* ---------------------------------------------------------------- */

/**
 * PA configuration (SetPaConfig duty cycle / HP max). 0x04/0x07 is the
 * Semtech setting for the internal PA of the SX1262: it gives the full
 * -9..+22 dBm range with the PA table, everything lower is done by
 * SetTxParams. Not exposed to the host on purpose, a wrong value here
 * either limits the range or overdrives the PA.
 */
#define BOARD_SX1262_PA_DUTY_CYCLE (0x04U)
#define BOARD_SX1262_HP_MAX        (0x07U)

/** Mode entered after each Tx/Rx operation, STDBY_RC keeps the TCXO off */
#define BOARD_SX1262_FALLBACK_MODE (Sx1262FallbackStbRc)

/* ---------------------------------------------------------------- */
/* Transmit capabilities                                            */
/* ---------------------------------------------------------------- */

/**
 * Carrier frequency range the board is built for, in Hz: the antenna, the RF
 * switch and the matching network, not the chip's own 150..960 MHz.
 *
 * The radio service refuses a configuration outside this range, and a host
 * reads it from DeviceInfo instead of choosing a range of its own.
 */
#define BOARD_RADIO_FREQ_MIN_HZ (150000000UL)
#define BOARD_RADIO_FREQ_MAX_HZ (960000000UL)

/**
 * Transmit power range in dBm: what the PA of this board is configured for
 * (BOARD_SX1262_PA_DUTY_CYCLE / HP_MAX above). Same rule as the frequency:
 * outside it the firmware answers STATUS_INVALID_PARAMETER.
 */
#define BOARD_RADIO_POWER_MIN_DBM (-9)
#define BOARD_RADIO_POWER_MAX_DBM (22)

/* ---------------------------------------------------------------- */
/* Receive front-end                                                */
/* ---------------------------------------------------------------- */

/**
 * The two band filters the board carries, in Hz.
 *
 * Each covers 25 MHz for now, centred on its band; a frequency outside both
 * goes to the bypass. The select lines take the filter code as two bits
 * (BOARD_RADIO_FILTER_* below): 00 isolate, 01 915 MHz, 10 868 MHz, 11 bypass.
 * Replace the edges with the measured passbands when they are known.
 */
#define BOARD_RADIO_FILTER_868_MIN_HZ (855500000UL)
#define BOARD_RADIO_FILTER_868_MAX_HZ (880500000UL)
#define BOARD_RADIO_FILTER_915_MIN_HZ (902500000UL)
#define BOARD_RADIO_FILTER_915_MAX_HZ (927500000UL)

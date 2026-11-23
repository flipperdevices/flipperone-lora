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

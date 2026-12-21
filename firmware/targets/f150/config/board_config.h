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

/** DIO2 drives the TX enable */
#define BOARD_SX1262_DIO2_RF_SWITCH (true)

/** Apply the undocumented SX1262 RX sensitivity patch (register 0x8B5 bit 0);
 * set false to leave the chip's default value alone. */
#define BOARD_SX1262_RX_SENSITIVITY_PATCH (true)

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
 * Carrier range the board is built for, Hz - the antenna and matching, not the
 * chip's own 150..960 MHz. Outside it a configuration is refused.
 */
#define BOARD_RADIO_FREQ_MIN_HZ (150000000UL)
#define BOARD_RADIO_FREQ_MAX_HZ (960000000UL)

/** Transmit power the PA above is configured for, dBm; outside it a configuration is refused */
#define BOARD_RADIO_POWER_MIN_DBM (-9)
#define BOARD_RADIO_POWER_MAX_DBM (22)

/**
 * Front-end gain between the chip and the antenna, dB. The host asks for the
 * power at the antenna, the chip is set to `requested - gain`: a positive gain
 * means the chip transmits less.
 */
#define BOARD_RADIO_FE_GAIN_DB (0)

/* ---------------------------------------------------------------- */
/* Receive front-end                                                */
/* ---------------------------------------------------------------- */

/**
 * Band filter edges, Hz: 25 MHz each for now, centred on the band. Anything
 * outside both takes the bypass. Select bits: 00 isolate, 01 915, 10 868,
 * 11 bypass.
 */
#define BOARD_RADIO_FILTER_868_MIN_HZ (855500000UL)
#define BOARD_RADIO_FILTER_868_MAX_HZ (880500000UL)
#define BOARD_RADIO_FILTER_915_MIN_HZ (902500000UL)
#define BOARD_RADIO_FILTER_915_MAX_HZ (927500000UL)

/* ---------------------------------------------------------------- */
/* Mesh backend filesystem flash window                              */
/* ---------------------------------------------------------------- */

/**
 * Internal flash window reserved for the mesh companion littlefs.
 * Fills the upper 1 MB of the 2 MB flash, above the firmware image.
 */
#define MESH_FS_FLASH_OFFSET (0x100000UL)
#define MESH_FS_FLASH_SIZE   (0x100000UL)

/** Core clock when /settings.conf stores none, MHz (`power clock` overrides it) */
#define BOARD_SYS_CLOCK_DEFAULT_MHZ (48U)

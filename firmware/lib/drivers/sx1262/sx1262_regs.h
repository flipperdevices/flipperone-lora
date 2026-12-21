/**
 * @file sx1262_regs.h
 * @brief SX1262 command opcodes, register addresses and bitfield values
 *
 * Values follow the SX1262 datasheet (DS.SX1262 v1.2) and the SX1268
 * datasheet (DS.SX1268 v1.1) known limitations sections.
 */
#pragma once

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ---------------------------------------------------------------- */
/* SPI command opcodes                                              */
/* ---------------------------------------------------------------- */

#define SX1262_CMD_NOP (0x00U)
#define SX1262_CMD_SET_SLEEP (0x84U)
#define SX1262_CMD_SET_STANDBY (0x80U)
#define SX1262_CMD_SET_FS (0xC1U)
#define SX1262_CMD_SET_TX (0x83U)
#define SX1262_CMD_SET_RX (0x82U)
#define SX1262_CMD_STOP_TIMER_ON_PREAMBLE (0x9FU)
#define SX1262_CMD_SET_RX_DUTY_CYCLE (0x94U)
#define SX1262_CMD_SET_CAD (0xC5U)
#define SX1262_CMD_SET_TX_CONTINUOUS_WAVE (0xD1U)
#define SX1262_CMD_SET_TX_INFINITE_PREAMBLE (0xD2U)
#define SX1262_CMD_SET_REGULATOR_MODE (0x96U)
#define SX1262_CMD_CALIBRATE (0x89U)
#define SX1262_CMD_CALIBRATE_IMAGE (0x98U)
#define SX1262_CMD_SET_PA_CONFIG (0x95U)
#define SX1262_CMD_SET_RX_TX_FALLBACK_MODE (0x93U)
#define SX1262_CMD_SET_DIO3_AS_TCXO_CTRL (0x97U)
#define SX1262_CMD_SET_DIO2_AS_RF_SWITCH_CTRL (0x9DU)

#define SX1262_CMD_WRITE_REGISTER (0x0DU)
#define SX1262_CMD_READ_REGISTER (0x1DU)
#define SX1262_CMD_WRITE_BUFFER (0x0EU)
#define SX1262_CMD_READ_BUFFER (0x1EU)

#define SX1262_CMD_SET_DIO_IRQ_PARAMS (0x08U)
#define SX1262_CMD_GET_IRQ_STATUS (0x12U)
#define SX1262_CMD_CLEAR_IRQ_STATUS (0x02U)

#define SX1262_CMD_SET_RF_FREQUENCY (0x86U)
#define SX1262_CMD_SET_PACKET_TYPE (0x8AU)
#define SX1262_CMD_GET_PACKET_TYPE (0x11U)
#define SX1262_CMD_SET_TX_PARAMS (0x8EU)
#define SX1262_CMD_SET_MODULATION_PARAMS (0x8BU)
#define SX1262_CMD_SET_PACKET_PARAMS (0x8CU)
#define SX1262_CMD_SET_CAD_PARAMS (0x88U)
#define SX1262_CMD_SET_BUFFER_BASE_ADDRESS (0x8FU)
#define SX1262_CMD_SET_LORA_SYMB_NUM_TIMEOUT (0xA0U)

#define SX1262_CMD_GET_STATUS (0xC0U)
#define SX1262_CMD_GET_RX_BUFFER_STATUS (0x13U)
#define SX1262_CMD_GET_PACKET_STATUS (0x14U)
#define SX1262_CMD_GET_RSSI_INST (0x15U)
#define SX1262_CMD_GET_DEVICE_ERRORS (0x17U)
#define SX1262_CMD_CLEAR_DEVICE_ERRORS (0x07U)
#define SX1262_CMD_GET_STATS (0x10U)
#define SX1262_CMD_RESET_STATS (0x00U)
#define SX1262_CMD_SET_GET_RANDOM_NUMBER (0x1FU)

/* ---------------------------------------------------------------- */
/* Register addresses                                               */
/* ---------------------------------------------------------------- */

#define SX1262_REG_RX_GAIN (0x08ACU)
#define SX1262_REG_SENSITIVITY_CONFIG (0x0889U)
#define SX1262_REG_TX_CLAMP_CONFIG (0x08D8U)
#define SX1262_REG_OCP_CONFIGURATION (0x08E7U)
#define SX1262_REG_RTC_CTRL (0x0902U)
#define SX1262_REG_EVENT_MASK (0x0944U)
#define SX1262_REG_IQ_CONFIG (0x0736U)
#define SX1262_REG_RX_SENSITIVITY_PATCH (0x08B5U)
#define SX1262_REG_LORA_SYNC_WORD_MSB (0x0740U)
#define SX1262_REG_LORA_SYNC_WORD_LSB (0x0741U)
#define SX1262_REG_FREQ_ERROR (0x076BU)
#define SX1262_REG_RX_ADDR_PTR (0x0803U)
#define SX1262_REG_WHITENING_INITIAL_MSB (0x06B8U)
#define SX1262_REG_WHITENING_INITIAL_LSB (0x06B9U)
#define SX1262_REG_CRC_INITIAL_MSB (0x06BCU)
#define SX1262_REG_CRC_INITIAL_LSB (0x06BDU)
#define SX1262_REG_CRC_POLYNOMIAL_MSB (0x06BEU)
#define SX1262_REG_CRC_POLYNOMIAL_LSB (0x06BFU)
#define SX1262_REG_SYNC_WORD_0 (0x06C0U)
#define SX1262_REG_NODE_ADDRESS (0x06CDU)
#define SX1262_REG_BROADCAST_ADDRESS (0x06CEU)

/* Rx gain (REG_RX_GAIN) */
#define SX1262_RX_GAIN_BOOSTED (0x96U)
#define SX1262_RX_GAIN_POWER_SAVING (0x94U)

/* Undocumented Heltec/Semtech RX sensitivity patch, register 0x8B5 bit 0 */
#define SX1262_RX_SENSITIVITY_PATCH_BIT (0x01U)

/* ---------------------------------------------------------------- */
/* Command parameters                                               */
/* ---------------------------------------------------------------- */

/* SetSleep */
#define SX1262_SLEEP_START_COLD (0x00U)
#define SX1262_SLEEP_START_WARM (0x04U)
#define SX1262_SLEEP_RTC_OFF (0x00U)

/* SetStandby */
#define SX1262_STANDBY_RC (0x00U)
#define SX1262_STANDBY_XOSC (0x01U)

/* SetRx / SetTx timeout */
#define SX1262_RX_TIMEOUT_NONE (0x000000UL) /* Rx single mode */
#define SX1262_RX_TIMEOUT_INF (0xFFFFFFUL) /* Rx continuous mode */

/* SetRegulatorMode */
#define SX1262_REGULATOR_LDO (0x00U)
#define SX1262_REGULATOR_DC_DC (0x01U)

/* Calibrate */
#define SX1262_CALIBRATE_ALL (0x7FU)

/* CalibrateImage frequency band coefficients */
#define SX1262_CAL_IMG_430_MHZ_1 (0x6BU)
#define SX1262_CAL_IMG_430_MHZ_2 (0x6FU)
#define SX1262_CAL_IMG_470_MHZ_1 (0x75U)
#define SX1262_CAL_IMG_470_MHZ_2 (0x81U)
#define SX1262_CAL_IMG_779_MHZ_1 (0xC1U)
#define SX1262_CAL_IMG_779_MHZ_2 (0xC5U)
#define SX1262_CAL_IMG_863_MHZ_1 (0xD7U)
#define SX1262_CAL_IMG_863_MHZ_2 (0xDBU)
#define SX1262_CAL_IMG_902_MHZ_1 (0xE1U)
#define SX1262_CAL_IMG_902_MHZ_2 (0xE9U)

/* SetPaConfig */
#define SX1262_PA_CONFIG_HP_MAX (0x07U)
#define SX1262_PA_CONFIG_PA_LUT (0x01U)
#define SX1262_PA_CONFIG_DEVICE_SEL (0x00U) /* SX1262/68 */

/* SetRxTxFallbackMode */
#define SX1262_FALLBACK_FS (0x40U)
#define SX1262_FALLBACK_STDBY_XOSC (0x30U)
#define SX1262_FALLBACK_STDBY_RC (0x20U)

/* SetDio3AsTcxoCtrl */
#define SX1262_DIO3_OUTPUT_1_6 (0x00U)
#define SX1262_DIO3_OUTPUT_1_7 (0x01U)
#define SX1262_DIO3_OUTPUT_1_8 (0x02U)
#define SX1262_DIO3_OUTPUT_2_2 (0x03U)
#define SX1262_DIO3_OUTPUT_2_4 (0x04U)
#define SX1262_DIO3_OUTPUT_2_7 (0x05U)
#define SX1262_DIO3_OUTPUT_3_0 (0x06U)
#define SX1262_DIO3_OUTPUT_3_3 (0x07U)

/* SetDio2AsRfSwitchCtrl */
#define SX1262_DIO2_AS_IRQ (0x00U)
#define SX1262_DIO2_AS_RF_SWITCH (0x01U)

/* SetPacketType */
#define SX1262_PACKET_TYPE_GFSK (0x00U)
#define SX1262_PACKET_TYPE_LORA (0x01U)

/* SetTxParams ramp times */
#define SX1262_PA_RAMP_10U (0x00U)
#define SX1262_PA_RAMP_20U (0x01U)
#define SX1262_PA_RAMP_40U (0x02U)
#define SX1262_PA_RAMP_80U (0x03U)
#define SX1262_PA_RAMP_200U (0x04U)
#define SX1262_PA_RAMP_800U (0x05U)
#define SX1262_PA_RAMP_1700U (0x06U)
#define SX1262_PA_RAMP_3400U (0x07U)

/* GFSK modulation parameters */
#define SX1262_GFSK_SHAPING_NONE (0x00U)
#define SX1262_GFSK_SHAPING_BT_0_3 (0x08U)
#define SX1262_GFSK_SHAPING_BT_0_5 (0x09U)
#define SX1262_GFSK_SHAPING_BT_0_7 (0x0AU)
#define SX1262_GFSK_SHAPING_BT_1_0 (0x0BU)

/* GFSK Rx bandwidth codes */
#define SX1262_GFSK_RX_BW_4_8 (0x1FU)
#define SX1262_GFSK_RX_BW_5_8 (0x17U)
#define SX1262_GFSK_RX_BW_7_3 (0x0FU)
#define SX1262_GFSK_RX_BW_9_7 (0x1EU)
#define SX1262_GFSK_RX_BW_11_7 (0x16U)
#define SX1262_GFSK_RX_BW_14_6 (0x0EU)
#define SX1262_GFSK_RX_BW_19_5 (0x1DU)
#define SX1262_GFSK_RX_BW_23_4 (0x15U)
#define SX1262_GFSK_RX_BW_29_3 (0x0DU)
#define SX1262_GFSK_RX_BW_39_0 (0x1CU)
#define SX1262_GFSK_RX_BW_46_9 (0x14U)
#define SX1262_GFSK_RX_BW_58_6 (0x0CU)
#define SX1262_GFSK_RX_BW_78_2 (0x1BU)
#define SX1262_GFSK_RX_BW_93_8 (0x13U)
#define SX1262_GFSK_RX_BW_117_3 (0x0BU)
#define SX1262_GFSK_RX_BW_156_2 (0x1AU)
#define SX1262_GFSK_RX_BW_187_2 (0x12U)
#define SX1262_GFSK_RX_BW_234_3 (0x0AU)
#define SX1262_GFSK_RX_BW_312_0 (0x19U)
#define SX1262_GFSK_RX_BW_373_6 (0x11U)
#define SX1262_GFSK_RX_BW_467_0 (0x09U)

/* LoRa modulation parameters */
#define SX1262_LORA_BW_7_8 (0x00U)
#define SX1262_LORA_BW_10_4 (0x08U)
#define SX1262_LORA_BW_15_6 (0x01U)
#define SX1262_LORA_BW_20_8 (0x09U)
#define SX1262_LORA_BW_31_25 (0x02U)
#define SX1262_LORA_BW_41_7 (0x0AU)
#define SX1262_LORA_BW_62_5 (0x03U)
#define SX1262_LORA_BW_125_0 (0x04U)
#define SX1262_LORA_BW_250_0 (0x05U)
#define SX1262_LORA_BW_500_0 (0x06U)

#define SX1262_LORA_CR_4_5 (0x01U)
#define SX1262_LORA_CR_4_6 (0x02U)
#define SX1262_LORA_CR_4_7 (0x03U)
#define SX1262_LORA_CR_4_8 (0x04U)
#define SX1262_LORA_LOW_DATA_RATE_OPTIMIZE_OFF (0x00U)
#define SX1262_LORA_LOW_DATA_RATE_OPTIMIZE_ON (0x01U)

/* SetPacketParams */
#define SX1262_GFSK_PREAMBLE_DETECT_OFF (0x00U)
#define SX1262_GFSK_PREAMBLE_DETECT_8 (0x04U)
#define SX1262_GFSK_PREAMBLE_DETECT_16 (0x05U)
#define SX1262_GFSK_PREAMBLE_DETECT_24 (0x06U)
#define SX1262_GFSK_PREAMBLE_DETECT_32 (0x07U)

#define SX1262_GFSK_ADDRESS_FILT_OFF (0x00U)
#define SX1262_GFSK_ADDRESS_FILT_NODE (0x01U)
#define SX1262_GFSK_ADDRESS_FILT_NODE_BROADCAST (0x02U)

#define SX1262_GFSK_PACKET_FIXED (0x00U)
#define SX1262_GFSK_PACKET_VARIABLE (0x01U)

#define SX1262_GFSK_CRC_OFF (0x01U)
#define SX1262_GFSK_CRC_1_BYTE (0x00U)
#define SX1262_GFSK_CRC_2_BYTE (0x02U)
#define SX1262_GFSK_CRC_1_BYTE_INV (0x04U)
#define SX1262_GFSK_CRC_2_BYTE_INV (0x06U)

#define SX1262_GFSK_WHITENING_OFF (0x00U)
#define SX1262_GFSK_WHITENING_ON (0x01U)

#define SX1262_LORA_HEADER_EXPLICIT (0x00U)
#define SX1262_LORA_HEADER_IMPLICIT (0x01U)
#define SX1262_LORA_CRC_OFF (0x00U)
#define SX1262_LORA_CRC_ON (0x01U)
#define SX1262_LORA_IQ_STANDARD (0x00U)
#define SX1262_LORA_IQ_INVERTED (0x01U)

/* ---------------------------------------------------------------- */
/* IRQ flags (SetDioIrqParams / GetIrqStatus)                       */
/* ---------------------------------------------------------------- */

#define SX1262_IRQ_TX_DONE (1U << 0)
#define SX1262_IRQ_RX_DONE (1U << 1)
#define SX1262_IRQ_PREAMBLE_DETECTED (1U << 2)
#define SX1262_IRQ_SYNC_WORD_VALID (1U << 3)
#define SX1262_IRQ_HEADER_VALID (1U << 4)
#define SX1262_IRQ_HEADER_ERROR (1U << 5)
#define SX1262_IRQ_CRC_ERROR (1U << 6)
#define SX1262_IRQ_CAD_DONE (1U << 7)
#define SX1262_IRQ_CAD_DETECTED (1U << 8)
#define SX1262_IRQ_TIMEOUT (1U << 9)
#define SX1262_IRQ_ALL (0x43FFU)
#define SX1262_IRQ_NONE (0x0000U)

/* ---------------------------------------------------------------- */
/* Timing                                                           */
/* ---------------------------------------------------------------- */

/* RX/TX timeout unit: 15.625 us per LSB */
#define SX1262_TIMEOUT_MS_TO_TICKS(ms) ((uint32_t)(ms) * 64U)

/* ---------------------------------------------------------------- */
/* Status byte                                                      */
/* ---------------------------------------------------------------- */

#define SX1262_STATUS_MODE_MASK (0x70U)
#define SX1262_STATUS_CMD_MASK (0x0EU)
#define SX1262_STATUS_DATA_AVAILABLE (0x04U) /* packet received, data can be retrieved */
#define SX1262_STATUS_CMD_TIMEOUT (0x06U) /* SPI command timed out */
#define SX1262_STATUS_CMD_INVALID (0x08U) /* invalid SPI command */
#define SX1262_STATUS_CMD_FAILED (0x0AU) /* SPI command failed to execute */
#define SX1262_STATUS_TX_DONE (0x0CU) /* packet transmission done */
#define SX1262_STATUS_SPI_FAILED (0xFFU) /* SPI transaction failed */

#ifdef __cplusplus
}
#endif

/**
 * @file furi_hal_resources.h
 * @brief Hardware resources API
 */
#pragma once

#include <furi.h>
#include <furi_hal_gpio.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    const GpioPin* pin;
    const char* name;
    const uint8_t number;
    const bool debug;
} GpioPinRecord;

/* UART0: reserved for a future application, not the console */
extern const GpioPin gpio_uart0_tx;
extern const GpioPin gpio_uart0_rx;

/* Debug console (PIO UART, transmit only) */
extern const GpioPin gpio_debug_tx;

/* SX1262 control lines */
extern const GpioPin gpio_sx1262_nrst;
extern const GpioPin gpio_sx1262_busy;
extern const GpioPin gpio_sx1262_dio1;

/* Receive front-end: power, LNA and the two filter select bits (A is the low
 * bit of the code, B the high one) */
extern const GpioPin gpio_radio_fe;
extern const GpioPin gpio_radio_lna;
extern const GpioPin gpio_radio_filter_a;
extern const GpioPin gpio_radio_filter_b;

/* SX1262 SPI bus */
extern const GpioPin gpio_sx1262_sck;
extern const GpioPin gpio_sx1262_mosi;
extern const GpioPin gpio_sx1262_miso;
extern const GpioPin gpio_sx1262_nss;

/* Status LEDs */
extern const GpioPin gpio_led_tx;

void furi_hal_resources_init_early(void);

void furi_hal_resources_deinit_early(void);

void furi_hal_resources_init(void);

#ifdef __cplusplus
}
#endif

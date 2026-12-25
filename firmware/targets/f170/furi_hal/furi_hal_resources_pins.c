#include "furi_hal_gpio.h"
#include <furi_hal_resources.h>

/* UART0: reserved for a future application, not the console */
const GpioPin gpio_uart0_tx = {.pin = 0};
const GpioPin gpio_uart0_rx = {.pin = 1};

/* Debug console (PIO UART): transmit only, so it can sit on any pin */
const GpioPin gpio_debug_tx = {.pin = 17};

/* SX1262 control lines */
const GpioPin gpio_sx1262_nrst = {.pin = 2};
const GpioPin gpio_sx1262_busy = {.pin = 4};
const GpioPin gpio_sx1262_dio1 = {.pin = 5};

/* Receive front-end: power, LNA, and the two filter select bits.
 * A is the low bit of the code, B the high one. */
const GpioPin gpio_radio_fe = {.pin = 6};
const GpioPin gpio_radio_lna = {.pin = 7};
const GpioPin gpio_radio_filter_a = {.pin = 9};
const GpioPin gpio_radio_filter_b = {.pin = 8};

/* SX1262 SPI bus (SPI1) */
const GpioPin gpio_sx1262_sck = {.pin = 10};
const GpioPin gpio_sx1262_mosi = {.pin = 11};
const GpioPin gpio_sx1262_miso = {.pin = 12};
const GpioPin gpio_sx1262_nss = {.pin = 13};

/* Status LEDs */
const GpioPin gpio_led_tx = {.pin = 15};

const GpioPinRecord gpio_pins[] = {};
const size_t gpio_pins_count = COUNT_OF(gpio_pins);

#include "furi_hal_gpio.h"
#include <furi_hal_resources.h>

/* Debug UART (UART0) */
const GpioPin gpio_uart0_tx = {.pin = 0};
const GpioPin gpio_uart0_rx = {.pin = 1};

/* SX1262 control lines */
const GpioPin gpio_sx1262_nrst = {.pin = 2};
const GpioPin gpio_sx1262_rxen = {.pin = 3};
const GpioPin gpio_sx1262_busy = {.pin = 4};
const GpioPin gpio_sx1262_dio1 = {.pin = 5};

/* SX1262 SPI bus (SPI1) */
const GpioPin gpio_sx1262_sck = {.pin = 10};
const GpioPin gpio_sx1262_mosi = {.pin = 11};
const GpioPin gpio_sx1262_miso = {.pin = 12};
const GpioPin gpio_sx1262_nss = {.pin = 13};

/* Status LEDs */
const GpioPin gpio_led_tx = {.pin = 20};

const GpioPinRecord gpio_pins[] = {};
const size_t gpio_pins_count = COUNT_OF(gpio_pins);

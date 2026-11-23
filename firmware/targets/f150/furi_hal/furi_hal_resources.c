#include <furi_hal_resources.h>

void furi_hal_resources_init(void) {
    /* SX1262 control lines: reset released, RX path off until radio is configured */
    furi_hal_gpio_init_simple(&gpio_sx1262_nrst, GpioModeOutputPushPull);
    furi_hal_gpio_write(&gpio_sx1262_nrst, true);

    furi_hal_gpio_init_simple(&gpio_sx1262_rxen, GpioModeOutputPushPull);
    furi_hal_gpio_write(&gpio_sx1262_rxen, false);

    furi_hal_gpio_init_simple(&gpio_sx1262_busy, GpioModeInput);

    furi_hal_gpio_init_simple(&gpio_sx1262_dio1, GpioModeInput);

    furi_hal_gpio_init_simple(&gpio_sx1262_nss, GpioModeOutputPushPull);
    furi_hal_gpio_write(&gpio_sx1262_nss, true);

    /* TX LED off */
    furi_hal_gpio_init_simple(&gpio_led_tx, GpioModeOutputPushPull);
    furi_hal_gpio_write(&gpio_led_tx, false);
}

void furi_hal_resources_init_early(void) {
}

void furi_hal_resources_deinit_early(void) {
    // Set all pins to input (as far as SIO is concerned)
    gpio_set_dir_all_bits(0);
    for(int i = 2; i < NUM_BANK0_GPIOS; ++i) {
        gpio_set_function(i, (gpio_function_t)GpioAltFnUnused);
        if(i > NUM_BANK0_GPIOS - NUM_ADC_CHANNELS) {
            gpio_disable_pulls(i);
            gpio_set_input_enabled(i, false);
        }
    }
}

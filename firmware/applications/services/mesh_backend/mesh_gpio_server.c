/**
 * @file mesh_gpio_server.c
 * @brief Core 0 GPIO operation server for the mesh core 1 apps
 */
#include "mesh_ipc.h"

#include <hardware/gpio.h>

void mesh_gpio_server_mode(int32_t pin, int32_t mode) {
    if(pin < 0 || (uint32_t)pin >= NUM_BANK0_GPIOS) {
        return;
    }

    gpio_init((uint)pin);
    gpio_set_function((uint)pin, GPIO_FUNC_SIO);

    switch(mode) {
    case 0: /* INPUT */
        gpio_set_dir((uint)pin, GPIO_IN);
        gpio_disable_pulls((uint)pin);
        break;
    case 2: /* INPUT_PULLUP */
        gpio_set_dir((uint)pin, GPIO_IN);
        gpio_set_pulls((uint)pin, true, false);
        break;
    case 3: /* INPUT_PULLDOWN */
        gpio_set_dir((uint)pin, GPIO_IN);
        gpio_set_pulls((uint)pin, false, true);
        break;
    case 1: /* OUTPUT */
    default:
        gpio_set_dir((uint)pin, GPIO_OUT);
        gpio_disable_pulls((uint)pin);
        break;
    }
}

void mesh_gpio_server_write(int32_t pin, int32_t value) {
    if(pin < 0 || (uint32_t)pin >= NUM_BANK0_GPIOS) {
        return;
    }
    gpio_put((uint)pin, value != 0);
}

int32_t mesh_gpio_server_read(int32_t pin) {
    if(pin < 0 || (uint32_t)pin >= NUM_BANK0_GPIOS) {
        return 0;
    }
    return gpio_get((uint)pin) ? 1 : 0;
}

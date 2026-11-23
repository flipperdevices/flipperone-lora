/**
 * @file radio_bus.h
 * @brief Sx1262Bus implementation on top of furi_hal_spi and furi_hal_gpio
 */
#pragma once

#include <sx1262/sx1262.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Get the board SX1262 bus interface */
const Sx1262Bus* radio_bus_get(void);

/**
 * Bring-up diagnostics: log GPIO levels and do a raw SPI status exchange
 * without the BUSY handshake. Not serialized with the radio service, use
 * for debugging only.
 */
void radio_bus_diag(void);

#ifdef __cplusplus
}
#endif

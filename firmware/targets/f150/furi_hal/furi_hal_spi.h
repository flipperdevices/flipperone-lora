/**
 * @file furi_hal_spi.h
 * @brief SPI HAL API
 */
#pragma once

#include <furi.h>
#include <furi_hal_gpio.h>

#ifdef __cplusplus
extern "C" {
#endif

/** SPI mode (CPOL/CPHA) */
typedef enum {
    FuriHalSpiMode0, /**< CPOL=0, CPHA=0 */
    FuriHalSpiMode1, /**< CPOL=0, CPHA=1 */
    FuriHalSpiMode2, /**< CPOL=1, CPHA=0 */
    FuriHalSpiMode3, /**< CPOL=1, CPHA=1 */
} FuriHalSpiMode;

/** SPI bus instance, wraps a hardware SPI peripheral */
typedef struct FuriHalSpiBus FuriHalSpiBus;

/** SPI device on a bus, owns the chip select line */
typedef struct FuriHalSpiDevice FuriHalSpiDevice;

struct FuriHalSpiBus {
    void* spi; /**< spi_inst_t* */
    FuriMutex* mutex;
    uint32_t baudrate;
    const GpioPin* sck;
    const GpioPin* mosi;
    const GpioPin* miso;
};

struct FuriHalSpiDevice {
    FuriHalSpiBus* bus;
    const GpioPin* cs;
    uint32_t speed;
    FuriHalSpiMode mode;
};

#define FURI_HAL_SPI_TIMEOUT_MS (1000U)

/** SX1262 radio on SPI1 */
extern FuriHalSpiDevice furi_hal_spi_device_sx1262;

/** Initialize SPI buses and devices, called from furi_hal_init */
void furi_hal_spi_init(void);

/** Acquire device: lock the bus and assert chip select */
FuriStatus furi_hal_spi_acquire(const FuriHalSpiDevice* device);

/** Release device: deassert chip select and unlock the bus */
FuriStatus furi_hal_spi_release(const FuriHalSpiDevice* device);

/** Transmit data, no receive (MISO data discarded) */
FuriStatus furi_hal_spi_tx(const FuriHalSpiDevice* device, const uint8_t* data, size_t size, uint32_t timeout);

/** Receive data, MOSI filled with 0x00 */
FuriStatus furi_hal_spi_rx(const FuriHalSpiDevice* device, uint8_t* data, size_t size, uint32_t timeout);

/** Full duplex transfer */
FuriStatus furi_hal_spi_trx(const FuriHalSpiDevice* device, const uint8_t* tx, uint8_t* rx, size_t size, uint32_t timeout);

#ifdef __cplusplus
}
#endif

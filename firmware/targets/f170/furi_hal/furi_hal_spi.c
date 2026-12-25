#include "furi_hal_spi.h"

#include <furi_hal_resources.h>
#include <hardware/spi.h>
#include <pico/time.h>

#define TAG "FuriHalSpi"

static FuriHalSpiBus furi_hal_spi_bus_spi1 = {
    .spi = spi1,
    .mutex = NULL,
    .baudrate = 8 * 1000 * 1000,
    .sck = &gpio_sx1262_sck,
    .mosi = &gpio_sx1262_mosi,
    .miso = &gpio_sx1262_miso,
};

FuriHalSpiDevice furi_hal_spi_device_sx1262 = {
    .bus = &furi_hal_spi_bus_spi1,
    .cs = &gpio_sx1262_nss,
    .speed = 8 * 1000 * 1000,
    .mode = FuriHalSpiMode0,
};

static void furi_hal_spi_bus_configure(FuriHalSpiBus* bus, uint32_t speed, FuriHalSpiMode mode) {
    spi_cpol_t cpol = (mode == FuriHalSpiMode2 || mode == FuriHalSpiMode3) ? SPI_CPOL_1 : SPI_CPOL_0;
    spi_cpha_t cpha = (mode == FuriHalSpiMode1 || mode == FuriHalSpiMode3) ? SPI_CPHA_1 : SPI_CPHA_0;

    spi_init((spi_inst_t*)bus->spi, speed);
    spi_set_format((spi_inst_t*)bus->spi, 8, cpol, cpha, SPI_MSB_FIRST);

    gpio_set_function(bus->sck->pin, GPIO_FUNC_SPI);
    gpio_set_function(bus->mosi->pin, GPIO_FUNC_SPI);
    gpio_set_function(bus->miso->pin, GPIO_FUNC_SPI);
    gpio_set_input_enabled(bus->miso->pin, true);
}

void furi_hal_spi_init(void) {
    furi_hal_spi_bus_spi1.mutex = furi_mutex_alloc(FuriMutexTypeNormal);
    furi_check(furi_hal_spi_bus_spi1.mutex);

    furi_hal_gpio_init_simple(furi_hal_spi_device_sx1262.cs, GpioModeOutputPushPull);
    furi_hal_gpio_write(furi_hal_spi_device_sx1262.cs, true);

    furi_hal_spi_bus_configure(&furi_hal_spi_bus_spi1, furi_hal_spi_device_sx1262.speed, furi_hal_spi_device_sx1262.mode);
}

FuriStatus furi_hal_spi_acquire(const FuriHalSpiDevice* device) {
    furi_check(device);
    furi_check(device->bus);

    FuriStatus status = furi_mutex_acquire(device->bus->mutex, FURI_HAL_SPI_TIMEOUT_MS);
    if(status != FuriStatusOk) return status;

    furi_hal_spi_bus_configure(device->bus, device->speed, device->mode);
    furi_hal_gpio_write(device->cs, false);
    return FuriStatusOk;
}

FuriStatus furi_hal_spi_release(const FuriHalSpiDevice* device) {
    furi_check(device);
    furi_check(device->bus);

    furi_hal_gpio_write(device->cs, true);
    return furi_mutex_release(device->bus->mutex);
}

FuriStatus furi_hal_spi_tx(const FuriHalSpiDevice* device, const uint8_t* data, size_t size, uint32_t timeout) {
    UNUSED(device);
    UNUSED(timeout);
    furi_check(data);

    spi_write_blocking((spi_inst_t*)device->bus->spi, data, size);
    return FuriStatusOk;
}

FuriStatus furi_hal_spi_rx(const FuriHalSpiDevice* device, uint8_t* data, size_t size, uint32_t timeout) {
    UNUSED(device);
    UNUSED(timeout);
    furi_check(data);

    spi_read_blocking((spi_inst_t*)device->bus->spi, 0x00, data, size);
    return FuriStatusOk;
}

FuriStatus furi_hal_spi_trx(const FuriHalSpiDevice* device, const uint8_t* tx, uint8_t* rx, size_t size, uint32_t timeout) {
    UNUSED(device);
    UNUSED(timeout);
    furi_check(tx);
    furi_check(rx);

    spi_write_read_blocking((spi_inst_t*)device->bus->spi, tx, rx, size);
    return FuriStatusOk;
}

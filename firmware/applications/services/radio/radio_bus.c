#include "radio_bus.h"
#include "radio_frontend.h"

#include <furi.h>
#include <furi_hal.h>

#define TAG "RadioBus"

#define RADIO_BUS_BUSY_TIMEOUT_MS (100U)
#define RADIO_BUS_TRACE_DEPTH (16U)
#define RADIO_BUS_TRACE_BYTES (8U)

/** Last SPI transactions, dumped by radio_bus_diag() */
typedef struct {
    uint8_t tx[RADIO_BUS_TRACE_BYTES];
    uint8_t rx[RADIO_BUS_TRACE_BYTES];
    uint8_t len;
    uint32_t tick;
} RadioBusTraceEntry;

static RadioBusTraceEntry radio_bus_trace[RADIO_BUS_TRACE_DEPTH];
static size_t radio_bus_trace_head;
static size_t radio_bus_trace_count;

static void radio_bus_trace_record(const uint8_t* tx, const uint8_t* rx, size_t len) {
    RadioBusTraceEntry* entry = &radio_bus_trace[radio_bus_trace_head];
    memset(entry, 0, sizeof(RadioBusTraceEntry));

    entry->len = (uint8_t)MIN(len, RADIO_BUS_TRACE_BYTES);
    memcpy(entry->tx, tx, entry->len);
    if(rx != NULL) {
        memcpy(entry->rx, rx, entry->len);
    }
    entry->tick = furi_get_tick();

    radio_bus_trace_head = (radio_bus_trace_head + 1) % RADIO_BUS_TRACE_DEPTH;
    if(radio_bus_trace_count < RADIO_BUS_TRACE_DEPTH) {
        radio_bus_trace_count++;
    }
}

static void radio_bus_set_reset(bool state) {
    furi_hal_gpio_write(&gpio_sx1262_nrst, state);
}

static bool radio_bus_wait_busy(void* context, uint32_t timeout_ms) {
    UNUSED(context);

    uint32_t start = furi_get_tick();
    while(furi_hal_gpio_read(&gpio_sx1262_busy)) {
        if((furi_get_tick() - start) > timeout_ms) {
            return false;
        }
    }
    return true;
}

static bool radio_bus_transfer(void* context, const uint8_t* tx, uint8_t* rx, size_t len) {
    UNUSED(context);

    FuriStatus status = furi_hal_spi_acquire(&furi_hal_spi_device_sx1262);
    if(status != FuriStatusOk) {
        return false;
    }
    status = furi_hal_spi_trx(&furi_hal_spi_device_sx1262, tx, rx, len, FURI_HAL_SPI_TIMEOUT_MS);
    furi_hal_spi_release(&furi_hal_spi_device_sx1262);
    radio_bus_trace_record(tx, rx, len);
    return status == FuriStatusOk;
}

static void radio_bus_reset(void* context) {
    UNUSED(context);

    /* active low reset pulse */
    radio_bus_set_reset(false);
    furi_delay_ms(2);
    radio_bus_set_reset(true);
    furi_delay_ms(10);
}

static void radio_bus_delay_ms(void* context, uint32_t ms) {
    UNUSED(context);
    furi_delay_ms(ms);
}

static void radio_bus_set_rx_enable(void* context, bool enable) {
    UNUSED(context);
    /* the driver says the chip is in Rx (true) or has left it (false): that is what
     * the front-end and its LNA follow, the transmit path is DIO2's own */
    radio_frontend_set_rx(enable);
}

static const Sx1262Bus radio_bus = {
    .context = NULL,
    .transfer = radio_bus_transfer,
    .wait_busy = radio_bus_wait_busy,
    .reset = radio_bus_reset,
    .delay_ms = radio_bus_delay_ms,
    .set_rx_enable = radio_bus_set_rx_enable,
};

const Sx1262Bus* radio_bus_get(void) {
    return &radio_bus;
}

void radio_bus_diag(void) {
    FURI_LOG_I(
        TAG,
        "gpio: nrst=%u busy=%u dio1=%u nss=%u",
        furi_hal_gpio_read(&gpio_sx1262_nrst),
        furi_hal_gpio_read(&gpio_sx1262_busy),
        furi_hal_gpio_read(&gpio_sx1262_dio1),
        furi_hal_gpio_read(&gpio_sx1262_nss));
    FURI_LOG_I(
        TAG,
        "gpio: frontend=%u lna=%u filter=%u%u",
        furi_hal_gpio_read(&gpio_radio_fe),
        furi_hal_gpio_read(&gpio_radio_lna),
        furi_hal_gpio_read(&gpio_radio_filter_b),
        furi_hal_gpio_read(&gpio_radio_filter_a));

    /* last SPI transactions, oldest first */
    for(size_t i = 0; i < radio_bus_trace_count; i++) {
        const RadioBusTraceEntry* entry =
            &radio_bus_trace[(radio_bus_trace_head + RADIO_BUS_TRACE_DEPTH - radio_bus_trace_count + i) %
                             RADIO_BUS_TRACE_DEPTH];
        printf(
            "trace[%u] t=%lu len=%u tx=%02x %02x %02x %02x %02x %02x %02x %02x rx=%02x %02x %02x %02x %02x %02x %02x %02x\r\n",
            (unsigned int)i,
            (unsigned long)entry->tick,
            entry->len,
            entry->tx[0],
            entry->tx[1],
            entry->tx[2],
            entry->tx[3],
            entry->tx[4],
            entry->tx[5],
            entry->tx[6],
            entry->tx[7],
            entry->rx[0],
            entry->rx[1],
            entry->rx[2],
            entry->rx[3],
            entry->rx[4],
            entry->rx[5],
            entry->rx[6],
            entry->rx[7]);
    }

    uint8_t tx[8] = {0};
    uint8_t rx[8] = {0};

    /* the sx1262_init() sequence plus trailing NOPs to see whether the
     * status byte is current or delayed by one command */
    static const struct {
        const char* name;
        uint8_t cmd[6];
        uint8_t cmd_len;
        uint32_t delay_after_ms;
    } probes[] = {
        /* the error latch as found, before anything in this sequence can set it */
        {"GetStatus", {0xC0, 0x00, 0x00, 0x00}, 4, 0},
        {"GetDeviceErrors", {0x17, 0x00, 0x00, 0x00}, 4, 0},
        {"NOP", {0x00}, 1, 0},
        {"ClearDeviceErrors", {0x07}, 1, 0},
        {"SetStandby", {0x80, 0x00}, 2, 0},
        {"SetBufferBaseAddress", {0x8F, 0x00, 0x00}, 3, 0},
        {"ClearIrq(43FF)", {0x02, 0x43, 0xFF}, 3, 0},
        {"NOP", {0x00}, 1, 0},
        {"NOP", {0x00}, 1, 0},
        {"GetStatus", {0xC0, 0x00, 0x00, 0x00}, 4, 0},
    };

    for(size_t i = 0; i < (sizeof(probes) / sizeof(probes[0])); i++) {
        memset(rx, 0, sizeof(rx));
        memcpy(tx, probes[i].cmd, probes[i].cmd_len);

        bool busy_before = furi_hal_gpio_read(&gpio_sx1262_busy);
        bool busy_ok = radio_bus_wait_busy(NULL, 100);

        if(furi_hal_spi_acquire(&furi_hal_spi_device_sx1262) != FuriStatusOk) {
            FURI_LOG_E(TAG, "diag: %s: spi acquire failed", probes[i].name);
            return;
        }
        furi_hal_spi_trx(&furi_hal_spi_device_sx1262, tx, rx, probes[i].cmd_len, FURI_HAL_SPI_TIMEOUT_MS);
        furi_hal_spi_release(&furi_hal_spi_device_sx1262);

        FURI_LOG_I(
            TAG,
            "diag: %s: busy=%u wait=%u rx=%02x %02x %02x %02x %02x %02x",
            probes[i].name,
            busy_before,
            busy_ok,
            rx[0],
            rx[1],
            rx[2],
            rx[3],
            rx[4],
            rx[5]);

        if(probes[i].delay_after_ms > 0) {
            furi_delay_ms(probes[i].delay_after_ms);
        }
    }
}

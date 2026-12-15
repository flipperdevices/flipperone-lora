/**
 * @file meshcore_radio_server.c
 * @brief Core 0 side of the MeshCore radio IPC
 *
 * The SX1262 driver runs on core 0, using the same SPI/GPIO hardware as the
 * regular radio service.  Core 1 sends high-level radio operations (configure,
 * start Rx/Tx, read packet, IRQ status, RSSI, CAD) through the MeshCore
 * mailbox; this file executes them against the shared SX1262 library.  Only
 * the board's front-end GPIOs remain ordinary GPIO IPC operations because the
 * unmodified MeshCore board variant drives them through Arduino digitalWrite.
 */
#include "meshcore_ipc.h"

#include <furi.h>
#include <furi_hal.h>
#include <furi_hal_gpio.h>
#include <furi_hal_resources.h>
#include <furi_hal_spi.h>
#include <board_config.h>
#include <radio/radio.h>
#include <sx1262/sx1262.h>
#include <sx1262/sx1262_regs.h>

#include <hardware/gpio.h>
#include <hardware/sync.h>
#include <string.h>

#ifndef SX126X_CURRENT_LIMIT
#define SX126X_CURRENT_LIMIT 140
#endif

#define MESHCORE_RADIO_CAD_TIMEOUT_MS (200U)
#define MESHCORE_RADIO_REGISTER_PATCH  0x08B5U

static Sx1262* meshcore_radio;
static MeshcoreRadioParams meshcore_radio_last_params;
static bool meshcore_radio_has_params;

/* ------------------------------------------------------------------------- *
 * Sx1262Bus for the MeshCore-owned driver instance
 * ------------------------------------------------------------------------- */

static bool meshcore_radio_bus_transfer(void* context, const uint8_t* tx, uint8_t* rx, size_t len) {
    UNUSED(context);
    if(furi_hal_spi_acquire(&furi_hal_spi_device_sx1262) != FuriStatusOk) {
        return false;
    }
    FuriStatus status =
        furi_hal_spi_trx(&furi_hal_spi_device_sx1262, tx, rx, len, FURI_HAL_SPI_TIMEOUT_MS);
    furi_hal_spi_release(&furi_hal_spi_device_sx1262);
    return status == FuriStatusOk;
}

static bool meshcore_radio_bus_wait_busy(void* context, uint32_t timeout_ms) {
    UNUSED(context);
    uint32_t start = furi_get_tick();
    while(furi_hal_gpio_read(&gpio_sx1262_busy)) {
        if((furi_get_tick() - start) > timeout_ms) {
            return false;
        }
    }
    return true;
}

static void meshcore_radio_bus_reset(void* context) {
    UNUSED(context);
    furi_hal_gpio_write(&gpio_sx1262_nrst, false);
    furi_delay_ms(2);
    furi_hal_gpio_write(&gpio_sx1262_nrst, true);
    furi_delay_ms(10);
}

static void meshcore_radio_bus_delay_ms(void* context, uint32_t ms) {
    UNUSED(context);
    furi_delay_ms(ms);
}

/* The front-end pins are owned by the MeshCore board variant through GPIO
 * IPC, so the driver must not also toggle them through radio_frontend. */
static const Sx1262Bus meshcore_radio_bus = {
    .context = NULL,
    .transfer = meshcore_radio_bus_transfer,
    .wait_busy = meshcore_radio_bus_wait_busy,
    .reset = meshcore_radio_bus_reset,
    .delay_ms = meshcore_radio_bus_delay_ms,
    .set_rx_enable = NULL,
};

/* ------------------------------------------------------------------------- *
 * GPIO and DIO1 hook (board variant front-end pins)
 * ------------------------------------------------------------------------- */

void meshcore_radio_server_dio1_hook(void* context) {
    UNUSED(context);
    meshcore_ipc_shared.radio_irq_seq++;
    __dmb();
}

void meshcore_radio_server_gpio_mode(int32_t pin, int32_t mode) {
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

void meshcore_radio_server_gpio_write(int32_t pin, int32_t value) {
    if(pin < 0 || (uint32_t)pin >= NUM_BANK0_GPIOS) {
        return;
    }
    gpio_put((uint)pin, value != 0);
}

int32_t meshcore_radio_server_gpio_read(int32_t pin) {
    if(pin < 0 || (uint32_t)pin >= NUM_BANK0_GPIOS) {
        return 0;
    }
    return gpio_get((uint)pin) ? 1 : 0;
}

/* ------------------------------------------------------------------------- *
 * Lifecycle
 * ------------------------------------------------------------------------- */

bool meshcore_radio_server_init(void) {
    if(meshcore_radio != NULL) {
        return true;
    }
    meshcore_radio = sx1262_alloc(&meshcore_radio_bus);
    meshcore_radio_has_params = false;
    return meshcore_radio != NULL;
}

void meshcore_radio_server_deinit(void) {
    if(meshcore_radio != NULL) {
        sx1262_free(meshcore_radio);
        meshcore_radio = NULL;
    }
    meshcore_radio_has_params = false;
}

/* ------------------------------------------------------------------------- *
 * Configuration mapping
 * ------------------------------------------------------------------------- */

static Sx1262Status meshcore_radio_apply_params(const MeshcoreRadioParams* params) {
    if(meshcore_radio == NULL || params == NULL) {
        return Sx1262StatusError;
    }

    Sx1262Config config;
    radio_service_get_default_config(&config, Sx1262ModulationLora);

    config.frequency = params->frequency_hz;
    config.lora.spreading_factor = params->spreading_factor;
    config.lora.bandwidth_hz = params->bandwidth_hz;
    config.lora.coding_rate = (params->coding_rate >= 5U && params->coding_rate <= 8U) ?
                                  (Sx1262LoraCodingRate)(params->coding_rate - 5U) :
                                  Sx1262LoraCr4_5;
    config.lora.low_data_rate_optimize = params->low_data_rate_optimize != 0U;
    config.lora.sync_word = 0x12U; /* MeshCore private LoRa sync word */
    config.lora.crc_enabled = true;
    config.lora.implicit_header = false;
    config.lora.iq_inverted = false;
    config.rx_boosted_gain = params->rx_boosted_gain != 0U;
    config.preamble_length = params->preamble_symbols != 0U ?
                                 params->preamble_symbols :
                                 (uint16_t)((params->spreading_factor <= 8U) ? 32U : 16U);
    config.fixed_length = false;
    config.payload_length = 0;

    int power = (int)params->tx_power_dbm - (int)BOARD_RADIO_FE_GAIN_DB;
    if(power < -9) power = -9;
    if(power > 22) power = 22;
    config.tx_power = (int8_t)power;

    Sx1262Status status = sx1262_apply_config(meshcore_radio, &config);
    if(status != Sx1262StatusOk) {
        return status;
    }

    /* MeshCore's SX1262 variant sets the 140 mA OCP limit and enables the
     * extra sensitivity patch register; keep those board-level settings. */
    uint8_t ocp = (uint8_t)(SX126X_CURRENT_LIMIT / 2.5f);
    (void)sx1262_write_register(meshcore_radio, SX1262_REG_OCP_CONFIGURATION, &ocp, 1);

    uint8_t patch = 0;
    if(sx1262_read_register(meshcore_radio, MESHCORE_RADIO_REGISTER_PATCH, &patch, 1) ==
       Sx1262StatusOk) {
        patch |= 0x01U;
        (void)sx1262_write_register(meshcore_radio, MESHCORE_RADIO_REGISTER_PATCH, &patch, 1);
    }

    meshcore_radio_last_params = *params;
    meshcore_radio_has_params = true;
    return Sx1262StatusOk;
}

/* ------------------------------------------------------------------------- *
 * Request execution (called from the MeshCore service thread)
 * ------------------------------------------------------------------------- */

void meshcore_radio_server_execute(MeshcoreIpcMailbox* mailbox) {
    const uint32_t op = (uint32_t)mailbox->arg0;
    const int32_t arg0 = mailbox->arg1;
    int32_t result = -1;
    uint32_t response_len = 0;

    if(meshcore_radio == NULL) {
        mailbox->result = -1;
        mailbox->resp_len = 0;
        return;
    }

    switch((MeshcoreRadioOp)op) {
    case MeshcoreRadioOpInit: {
        Sx1262Status status = sx1262_init(meshcore_radio);
        if(status == Sx1262StatusOk && mailbox->len >= sizeof(MeshcoreRadioParams)) {
            MeshcoreRadioParams params;
            memcpy(&params, mailbox->data, sizeof(params));
            status = meshcore_radio_apply_params(&params);
        }
        result = (int32_t)status;
        break;
    }

    case MeshcoreRadioOpConfigure: {
        if(mailbox->len < sizeof(MeshcoreRadioParams)) {
            result = (int32_t)Sx1262StatusInvalidParameter;
            break;
        }
        MeshcoreRadioParams params;
        memcpy(&params, mailbox->data, sizeof(params));
        result = (int32_t)meshcore_radio_apply_params(&params);
        break;
    }

    case MeshcoreRadioOpStartRx: {
        const uint16_t irq_mask = SX1262_IRQ_RX_DONE | SX1262_IRQ_TIMEOUT | SX1262_IRQ_CRC_ERROR |
                                  SX1262_IRQ_HEADER_VALID | SX1262_IRQ_HEADER_ERROR |
                                  SX1262_IRQ_PREAMBLE_DETECTED;
        const uint16_t dio1_mask = SX1262_IRQ_RX_DONE;
        result = (int32_t)sx1262_start_rx_ext(meshcore_radio, 0, false, irq_mask, dio1_mask);
        break;
    }

    case MeshcoreRadioOpStartTx: {
        uint32_t len = mailbox->len;
        if(len == 0U || len > SX1262_MAX_PAYLOAD) {
            result = (int32_t)Sx1262StatusInvalidParameter;
            break;
        }
        result = (int32_t)sx1262_start_tx(meshcore_radio, mailbox->data, len, 0);
        break;
    }

    case MeshcoreRadioOpFinishTx: {
        Sx1262Status status = sx1262_clear_irq_status(meshcore_radio, SX1262_IRQ_ALL);
        if(status == Sx1262StatusOk) {
            status = sx1262_standby(meshcore_radio);
        }
        result = (int32_t)status;
        break;
    }

    case MeshcoreRadioOpStandby:
        result = (int32_t)sx1262_standby(meshcore_radio);
        break;

    case MeshcoreRadioOpSleep:
        result = (int32_t)sx1262_sleep(meshcore_radio);
        break;

    case MeshcoreRadioOpReset: {
        Sx1262Status status = sx1262_init(meshcore_radio);
        if(status == Sx1262StatusOk && meshcore_radio_has_params) {
            status = meshcore_radio_apply_params(&meshcore_radio_last_params);
        }
        result = (int32_t)status;
        break;
    }

    case MeshcoreRadioOpGetIrq:
        result = (int32_t)sx1262_get_irq_status(meshcore_radio);
        break;

    case MeshcoreRadioOpClearIrq: {
        uint16_t mask = (uint16_t)(uint32_t)arg0;
        result = (int32_t)sx1262_clear_irq_status(meshcore_radio, mask);
        break;
    }

    case MeshcoreRadioOpReadPacket: {
        uint16_t irq = sx1262_get_irq_status(meshcore_radio);
        bool crc_error = (irq & SX1262_IRQ_CRC_ERROR) != 0U ||
                         ((irq & SX1262_IRQ_HEADER_ERROR) != 0U &&
                          (irq & SX1262_IRQ_HEADER_VALID) == 0U);

        bool has_crc = true;
        uint8_t crc_reg = 0;
        if(sx1262_read_register(meshcore_radio, SX1262_REG_FREQ_ERROR, &crc_reg, 1) ==
           Sx1262StatusOk) {
            has_crc = (crc_reg & 0x10U) != 0U;
        }

        MeshcoreRadioRxPacket packet;
        memset(&packet, 0, sizeof(packet));
        size_t len = 0;
        Sx1262RxStatus rx_status = {0};
        Sx1262Status status = sx1262_read_rx_packet(
            meshcore_radio, packet.payload, sizeof(packet.payload), &len, &rx_status);
        (void)sx1262_clear_irq_status(meshcore_radio, SX1262_IRQ_ALL);

        packet.length = (uint8_t)((len > sizeof(packet.payload)) ? sizeof(packet.payload) : len);
        packet.flags = (crc_error ? MESHCORE_RADIO_RX_CRC_ERROR : 0U) |
                       (has_crc ? MESHCORE_RADIO_RX_HAS_CRC : 0U);
        packet.rssi = rx_status.rssi;
        packet.snr = rx_status.snr;
        packet.frequency_error = rx_status.frequency_error;

        if(status == Sx1262StatusOk) {
            memcpy(mailbox->data, &packet, sizeof(packet));
            response_len = sizeof(packet);
        }
        result = (int32_t)status;
        break;
    }

    case MeshcoreRadioOpGetRssiInst: {
        float rssi = 0.0f;
        Sx1262Status status = sx1262_get_rssi_inst(meshcore_radio, &rssi);
        if(status == Sx1262StatusOk) {
            memcpy(mailbox->data, &rssi, sizeof(rssi));
            response_len = sizeof(rssi);
        }
        result = (int32_t)status;
        break;
    }

    case MeshcoreRadioOpRandom: {
        uint32_t len = (arg0 <= 0) ? 0U : (uint32_t)arg0;
        if(len > 32U) {
            len = 32U;
        }
        uint32_t done = 0;
        bool ok = true;
        while(done < len) {
            uint32_t number = 0;
            if(sx1262_get_random_number(meshcore_radio, &number) != Sx1262StatusOk) {
                ok = false;
                break;
            }
            uint8_t bytes[4] = {
                (uint8_t)(number >> 24),
                (uint8_t)(number >> 16),
                (uint8_t)(number >> 8),
                (uint8_t)number,
            };
            uint32_t chunk = len - done;
            if(chunk > sizeof(bytes)) {
                chunk = sizeof(bytes);
            }
            memcpy(&mailbox->data[done], bytes, chunk);
            done += chunk;
        }
        result = ok ? (int32_t)len : -1;
        response_len = ok ? len : 0U;
        break;
    }

    case MeshcoreRadioOpScanChannel: {
        Sx1262Status status = sx1262_start_cad(meshcore_radio);
        bool detected = false;
        if(status == Sx1262StatusOk) {
            uint16_t irq = 0;
            uint32_t start = furi_get_tick();
            do {
                irq = sx1262_get_irq_status(meshcore_radio);
                if((irq & SX1262_IRQ_CAD_DONE) != 0U) {
                    break;
                }
                furi_delay_ms(1);
            } while((furi_get_tick() - start) < MESHCORE_RADIO_CAD_TIMEOUT_MS);

            if((irq & SX1262_IRQ_CAD_DONE) == 0U) {
                status = Sx1262StatusTimeout;
            } else {
                detected = (irq & SX1262_IRQ_CAD_DETECTED) != 0U;
            }
            (void)sx1262_clear_irq_status(
                meshcore_radio, SX1262_IRQ_CAD_DONE | SX1262_IRQ_CAD_DETECTED);
        }
        uint8_t value = detected ? 1U : 0U;
        mailbox->data[0] = value;
        response_len = 1U;
        result = (int32_t)status;
        break;
    }

    default:
        result = -1;
        break;
    }

    mailbox->result = result;
    mailbox->resp_len = response_len;
}

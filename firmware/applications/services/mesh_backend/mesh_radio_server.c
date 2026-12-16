/**
 * @file mesh_radio_server.c
 * @brief Core 0 side of the mesh radio IPC
 *
 * The SX1262 driver runs on core 0, using the same SPI/GPIO hardware as the
 * regular radio service.  Core 1 protocol apps send high-level radio
 * operations (configure, start Rx/Tx, read packet, IRQ status, RSSI, CAD)
 * through the mesh IPC mailbox; this file executes them against the shared
 * SX1262 library and drives the receive front-end / TX LED on core 0 through
 * the radio_frontend owner.  Core 1 never touches board GPIOs or pins.
 */
#include "mesh_ipc.h"

#include <furi.h>
#include <furi_hal.h>
#include <furi_hal_gpio.h>
#include <furi_hal_resources.h>
#include <furi_hal_spi.h>
#include <board_config.h>
#include <radio/radio.h>
#include <radio/radio_frontend.h>
#include <sx1262/sx1262.h>
#include <sx1262/sx1262_regs.h>

#include <pico/multicore.h>
#include <pico/platform.h>
#include <hardware/structs/sio.h>
#include <hardware/sync.h>
#include <string.h>

#ifndef SX126X_CURRENT_LIMIT
#define SX126X_CURRENT_LIMIT 140
#endif

#define MESH_RADIO_CAD_TIMEOUT_MS (200U)
#define MESH_RADIO_REGISTER_PATCH  0x08B5U

static Sx1262* mesh_radio_driver;
static MeshRadioParams mesh_radio_last_params;
static bool mesh_radio_has_params;

/* ------------------------------------------------------------------------- *
 * Sx1262Bus for the backend-owned driver instance
 * ------------------------------------------------------------------------- */

static bool mesh_radio_bus_transfer(void* context, const uint8_t* tx, uint8_t* rx, size_t len) {
    UNUSED(context);
    if(furi_hal_spi_acquire(&furi_hal_spi_device_sx1262) != FuriStatusOk) {
        return false;
    }
    FuriStatus status =
        furi_hal_spi_trx(&furi_hal_spi_device_sx1262, tx, rx, len, FURI_HAL_SPI_TIMEOUT_MS);
    furi_hal_spi_release(&furi_hal_spi_device_sx1262);
    return status == FuriStatusOk;
}

static bool mesh_radio_bus_wait_busy(void* context, uint32_t timeout_ms) {
    UNUSED(context);
    uint32_t start = furi_get_tick();
    while(furi_hal_gpio_read(&gpio_sx1262_busy)) {
        if((furi_get_tick() - start) > timeout_ms) {
            return false;
        }
    }
    return true;
}

static void mesh_radio_bus_reset(void* context) {
    UNUSED(context);
    furi_hal_gpio_write(&gpio_sx1262_nrst, false);
    furi_delay_ms(2);
    furi_hal_gpio_write(&gpio_sx1262_nrst, true);
    furi_delay_ms(10);
}

static void mesh_radio_bus_delay_ms(void* context, uint32_t ms) {
    UNUSED(context);
    furi_delay_ms(ms);
}

static void mesh_radio_bus_set_rx_enable(void* context, bool enable) {
    UNUSED(context);
    /* The SX1262 driver reports RX entry/exit; the front-end owner follows. */
    radio_frontend_set_rx(enable);
}

static const Sx1262Bus mesh_radio_bus = {
    .context = NULL,
    .transfer = mesh_radio_bus_transfer,
    .wait_busy = mesh_radio_bus_wait_busy,
    .reset = mesh_radio_bus_reset,
    .delay_ms = mesh_radio_bus_delay_ms,
    .set_rx_enable = mesh_radio_bus_set_rx_enable,
};

/* DIO1 is owned by the core 0 radio service (its callback calls this hook in
 * external radio mode). Push a radio event token into the core 0 -> core 1
 * FIFO; the SIO FIFO interrupt wakes core 1 and the protocol callback runs as
 * an interrupt, without core 1 polling. FIFO space is not waited for: a
 * dropped token only coalesces into the next SX1262 IRQ read (its flags stay
 * latched). */
void __not_in_flash_func(mesh_radio_server_dio1_hook)(void* context) {
    UNUSED(context);
    if(multicore_fifo_wready()) {
        sio_hw->fifo_wr = MESH_IPC_RADIO_EVENT;
    }
}

/* ------------------------------------------------------------------------- *
 * Lifecycle
 * ------------------------------------------------------------------------- */

static void mesh_radio_frontend_idle(void) {
    radio_frontend_set_tx(false);
    radio_frontend_set_rx(false);
    furi_hal_gpio_write(&gpio_led_tx, false);
}

bool mesh_radio_server_init(void) {
    if(mesh_radio_driver != NULL) {
        return true;
    }
    mesh_radio_driver = sx1262_alloc(&mesh_radio_bus);
    mesh_radio_has_params = false;
    mesh_radio_frontend_idle();
    return mesh_radio_driver != NULL;
}

void mesh_radio_server_deinit(void) {
    if(mesh_radio_driver != NULL) {
        sx1262_free(mesh_radio_driver);
        mesh_radio_driver = NULL;
    }
    mesh_radio_has_params = false;
    mesh_radio_frontend_idle();
}

/* ------------------------------------------------------------------------- *
 * Configuration mapping
 * ------------------------------------------------------------------------- */

static Sx1262Status mesh_radio_apply_params(const MeshRadioParams* params) {
    if(mesh_radio_driver == NULL || params == NULL) {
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
    config.lora.sync_word = params->sync_word;
    config.lora.crc_enabled = params->crc_enabled != 0U;
    config.lora.implicit_header = params->implicit_header != 0U;
    config.lora.iq_inverted = params->iq_inverted != 0U;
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

    Sx1262Status status = sx1262_apply_config(mesh_radio_driver, &config);
    if(status != Sx1262StatusOk) {
        return status;
    }

    /* Board-level SX1262 settings: 140 mA OCP limit and the extra sensitivity
     * patch register used by the Flipper LoRa module. */
    uint8_t ocp = (uint8_t)(SX126X_CURRENT_LIMIT / 2.5f);
    (void)sx1262_write_register(mesh_radio_driver, SX1262_REG_OCP_CONFIGURATION, &ocp, 1);

    uint8_t patch = 0;
    if(sx1262_read_register(mesh_radio_driver, MESH_RADIO_REGISTER_PATCH, &patch, 1) ==
       Sx1262StatusOk) {
        patch |= 0x01U;
        (void)sx1262_write_register(mesh_radio_driver, MESH_RADIO_REGISTER_PATCH, &patch, 1);
    }

    mesh_radio_last_params = *params;
    mesh_radio_has_params = true;
    radio_frontend_set_frequency(params->frequency_hz);
    return Sx1262StatusOk;
}

/* ------------------------------------------------------------------------- *
 * Request execution (called from the mesh_backend service thread)
 * ------------------------------------------------------------------------- */

void mesh_radio_server_execute(MeshIpcMailbox* mailbox) {
    const uint32_t op = (uint32_t)mailbox->arg0;
    const int32_t arg0 = mailbox->arg1;
    int32_t result = -1;
    uint32_t response_len = 0;

    if(mesh_radio_driver == NULL) {
        mailbox->result = -1;
        mailbox->resp_len = 0;
        return;
    }

    switch((MeshRadioOp)op) {
    case MeshRadioOpInit: {
        Sx1262Status status = sx1262_init(mesh_radio_driver);
        if(status == Sx1262StatusOk && mailbox->len >= sizeof(MeshRadioParams)) {
            MeshRadioParams params;
            memcpy(&params, mailbox->data, sizeof(params));
            status = mesh_radio_apply_params(&params);
        }
        result = (int32_t)status;
        break;
    }

    case MeshRadioOpConfigure: {
        if(mailbox->len < sizeof(MeshRadioParams)) {
            result = (int32_t)Sx1262StatusInvalidParameter;
            break;
        }
        MeshRadioParams params;
        memcpy(&params, mailbox->data, sizeof(params));
        result = (int32_t)mesh_radio_apply_params(&params);
        break;
    }

    case MeshRadioOpStartRx: {
        const uint16_t irq_mask = SX1262_IRQ_RX_DONE | SX1262_IRQ_TIMEOUT | SX1262_IRQ_CRC_ERROR |
                                  SX1262_IRQ_HEADER_VALID | SX1262_IRQ_HEADER_ERROR |
                                  SX1262_IRQ_PREAMBLE_DETECTED;
        const uint16_t dio1_mask = SX1262_IRQ_RX_DONE;
        result = (int32_t)sx1262_start_rx_ext(mesh_radio_driver, 0, false, irq_mask, dio1_mask);
        if(result == (int32_t)Sx1262StatusOk) {
            radio_frontend_set_tx(false);
            furi_hal_gpio_write(&gpio_led_tx, false);
        }
        break;
    }

    case MeshRadioOpStartTx: {
        uint32_t len = mailbox->len;
        if(len == 0U || len > SX1262_MAX_PAYLOAD) {
            result = (int32_t)Sx1262StatusInvalidParameter;
            break;
        }
        /* Keep the shared front-end powered across the RX->TX transition:
         * raise the TX flag before the driver clears the RX flag. */
        radio_frontend_set_tx(true);
        result = (int32_t)sx1262_start_tx(mesh_radio_driver, mailbox->data, len, 0);
        if(result == (int32_t)Sx1262StatusOk) {
            furi_hal_gpio_write(&gpio_led_tx, true);
        } else {
            radio_frontend_set_tx(false);
            furi_hal_gpio_write(&gpio_led_tx, false);
        }
        break;
    }

    case MeshRadioOpFinishTx: {
        Sx1262Status status = sx1262_clear_irq_status(mesh_radio_driver, SX1262_IRQ_ALL);
        if(status == Sx1262StatusOk) {
            status = sx1262_standby(mesh_radio_driver);
        }
        radio_frontend_set_tx(false);
        radio_frontend_set_rx(false);
        furi_hal_gpio_write(&gpio_led_tx, false);
        result = (int32_t)status;
        break;
    }

    case MeshRadioOpStandby:
        result = (int32_t)sx1262_standby(mesh_radio_driver);
        radio_frontend_set_tx(false);
        radio_frontend_set_rx(false);
        furi_hal_gpio_write(&gpio_led_tx, false);
        break;

    case MeshRadioOpSleep:
        result = (int32_t)sx1262_sleep(mesh_radio_driver);
        radio_frontend_set_tx(false);
        radio_frontend_set_rx(false);
        furi_hal_gpio_write(&gpio_led_tx, false);
        break;

    case MeshRadioOpReset: {
        radio_frontend_set_tx(false);
        radio_frontend_set_rx(false);
        furi_hal_gpio_write(&gpio_led_tx, false);
        Sx1262Status status = sx1262_init(mesh_radio_driver);
        if(status == Sx1262StatusOk && mesh_radio_has_params) {
            status = mesh_radio_apply_params(&mesh_radio_last_params);
        }
        result = (int32_t)status;
        break;
    }

    case MeshRadioOpGetIrq:
        result = (int32_t)sx1262_get_irq_status(mesh_radio_driver);
        break;

    case MeshRadioOpClearIrq: {
        uint16_t mask = (uint16_t)(uint32_t)arg0;
        result = (int32_t)sx1262_clear_irq_status(mesh_radio_driver, mask);
        break;
    }

    case MeshRadioOpReadPacket: {
        uint16_t irq = sx1262_get_irq_status(mesh_radio_driver);
        bool crc_error = (irq & SX1262_IRQ_CRC_ERROR) != 0U ||
                         ((irq & SX1262_IRQ_HEADER_ERROR) != 0U &&
                          (irq & SX1262_IRQ_HEADER_VALID) == 0U);

        bool has_crc = true;
        uint8_t crc_reg = 0;
        if(sx1262_read_register(mesh_radio_driver, SX1262_REG_FREQ_ERROR, &crc_reg, 1) ==
           Sx1262StatusOk) {
            has_crc = (crc_reg & 0x10U) != 0U;
        }

        MeshRadioRxPacket packet;
        memset(&packet, 0, sizeof(packet));
        size_t len = 0;
        Sx1262RxStatus rx_status = {0};
        Sx1262Status status = sx1262_read_rx_packet(
            mesh_radio_driver, packet.payload, sizeof(packet.payload), &len, &rx_status);
        (void)sx1262_clear_irq_status(mesh_radio_driver, SX1262_IRQ_ALL);

        packet.length = (uint8_t)((len > sizeof(packet.payload)) ? sizeof(packet.payload) : len);
        packet.flags = (crc_error ? MESH_RADIO_RX_CRC_ERROR : 0U) |
                       (has_crc ? MESH_RADIO_RX_HAS_CRC : 0U);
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

    case MeshRadioOpGetRssiInst: {
        float rssi = 0.0f;
        Sx1262Status status = sx1262_get_rssi_inst(mesh_radio_driver, &rssi);
        if(status == Sx1262StatusOk) {
            memcpy(mailbox->data, &rssi, sizeof(rssi));
            response_len = sizeof(rssi);
        }
        result = (int32_t)status;
        break;
    }

    case MeshRadioOpRandom: {
        uint32_t len = (arg0 <= 0) ? 0U : (uint32_t)arg0;
        if(len > 32U) {
            len = 32U;
        }
        uint32_t done = 0;
        bool ok = true;
        while(done < len) {
            uint32_t number = 0;
            if(sx1262_get_random_number(mesh_radio_driver, &number) != Sx1262StatusOk) {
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

    case MeshRadioOpScanChannel: {
        Sx1262Status status = sx1262_start_cad(mesh_radio_driver);
        bool detected = false;
        if(status == Sx1262StatusOk) {
            uint16_t irq = 0;
            uint32_t start = furi_get_tick();
            do {
                irq = sx1262_get_irq_status(mesh_radio_driver);
                if((irq & SX1262_IRQ_CAD_DONE) != 0U) {
                    break;
                }
                furi_delay_ms(1);
            } while((furi_get_tick() - start) < MESH_RADIO_CAD_TIMEOUT_MS);

            if((irq & SX1262_IRQ_CAD_DONE) == 0U) {
                status = Sx1262StatusTimeout;
            } else {
                detected = (irq & SX1262_IRQ_CAD_DETECTED) != 0U;
            }
            (void)sx1262_clear_irq_status(
                mesh_radio_driver, SX1262_IRQ_CAD_DONE | SX1262_IRQ_CAD_DETECTED);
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

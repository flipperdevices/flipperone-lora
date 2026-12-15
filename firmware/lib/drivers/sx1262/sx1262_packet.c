#include "sx1262_i.h"
#include "sx1262_regs.h"

#include <assert.h>
#include <stdlib.h>
#include <string.h>

Sx1262Status sx1262_standby(Sx1262* instance) {
    assert(instance != NULL);

    sx1262_io_set_rx_enable(instance, false);

    Sx1262Status status = sx1262_io_ensure_awake(instance);
    if(status != Sx1262StatusOk) return status;

    /* NOP pulls NSS low to exit sleep mode without side effects */
    status = sx1262_io_write_command(instance, SX1262_CMD_NOP, NULL, 0);
    if(status != Sx1262StatusOk) return status;

    /* XOSC standby keeps the reference clock (and the TCXO on DIO3) alive, which
     * is what makes a fast turn-around possible: leaving STDBY_RC restarts the
     * TCXO and costs its whole start-up delay on the next Rx/Tx. */
    uint8_t mode = instance->keep_xtal_on ? SX1262_STANDBY_XOSC : SX1262_STANDBY_RC;
    return sx1262_io_write_command(instance, SX1262_CMD_SET_STANDBY, &mode, 1);
}

void sx1262_set_fast_turnaround(Sx1262* instance, bool enabled) {
    assert(instance != NULL);
    instance->keep_xtal_on = enabled;
}

Sx1262Status sx1262_sleep(Sx1262* instance) {
    assert(instance != NULL);

    Sx1262Status status = sx1262_io_ensure_awake(instance);
    if(status != Sx1262StatusOk) return status;

    sx1262_io_set_rx_enable(instance, false);

    /* The chip stops answering on SPI as soon as SetSleep is accepted, so the
     * frame goes out without the BUSY handshake and without reading back a
     * status byte - both would time out and report a failure that did not
     * happen. */
    const uint8_t frame[2] = {
        SX1262_CMD_SET_SLEEP,
        (uint8_t)(SX1262_SLEEP_START_WARM | SX1262_SLEEP_RTC_OFF),
    };
    uint8_t reply[2] = {0};

    if(!instance->bus->wait_busy(instance->bus->context, SX1262_BUSY_TIMEOUT_MS)) {
        return Sx1262StatusTimeout;
    }
    if(!instance->bus->transfer(instance->bus->context, frame, reply, sizeof(frame))) {
        return Sx1262StatusTimeout;
    }

    instance->bus->delay_ms(instance->bus->context, 1);
    instance->sleeping = true;
    return Sx1262StatusOk;
}

Sx1262Status sx1262_start_tx(Sx1262* instance, const uint8_t* data, size_t len, uint32_t timeout_ms) {
    assert(instance != NULL);
    assert(data != NULL);

    if(!instance->configured) {
        return Sx1262StatusNotConfigured;
    }
    if(len == 0 || len > SX1262_MAX_PAYLOAD) {
        return Sx1262StatusInvalidParameter;
    }
    if(instance->config.modulation == Sx1262ModulationFsk && instance->config.fixed_length &&
       len != instance->config.payload_length) {
        return Sx1262StatusInvalidParameter;
    }

    Sx1262Status status = sx1262_standby(instance);
    if(status != Sx1262StatusOk) return status;

    uint8_t params[8];
    params[0] = (uint8_t)((SX1262_IRQ_TX_DONE | SX1262_IRQ_TIMEOUT) >> 8);
    params[1] = (uint8_t)((SX1262_IRQ_TX_DONE | SX1262_IRQ_TIMEOUT) & 0xFF);
    params[2] = params[0];
    params[3] = params[1];
    params[4] = 0x00;
    params[5] = 0x00;
    params[6] = 0x00;
    params[7] = 0x00;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_DIO_IRQ_PARAMS, params, 8);
    if(status != Sx1262StatusOk) return status;

    /* payload length is part of the packet parameters for both modems */
    status = sx1262_config_apply_packet_params(instance, (uint8_t)len);
    if(status != Sx1262StatusOk) return status;

    params[0] = 0x00;
    params[1] = 0x00;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_BUFFER_BASE_ADDRESS, params, 2);
    if(status != Sx1262StatusOk) return status;

    status = sx1262_write_buffer(instance, 0x00, data, len);
    if(status != Sx1262StatusOk) return status;

    status = sx1262_clear_irq_status(instance, SX1262_IRQ_ALL);
    if(status != Sx1262StatusOk) return status;

    uint32_t timeout = SX1262_TIMEOUT_MS_TO_TICKS(timeout_ms);
    if(timeout > 0xFFFFFEUL) {
        timeout = 0xFFFFFEUL;
    }
    params[0] = (uint8_t)((timeout >> 16) & 0xFF);
    params[1] = (uint8_t)((timeout >> 8) & 0xFF);
    params[2] = (uint8_t)(timeout & 0xFF);
    return sx1262_io_write_command(instance, SX1262_CMD_SET_TX, params, 3);
}

Sx1262Status sx1262_start_rx_ext(
    Sx1262* instance,
    uint32_t timeout_ms,
    bool single,
    uint16_t irq_mask,
    uint16_t dio1_mask) {
    assert(instance != NULL);

    if(!instance->configured) {
        return Sx1262StatusNotConfigured;
    }

    Sx1262Status status = sx1262_standby(instance);
    if(status != Sx1262StatusOk) return status;

    uint8_t params[8];
    params[0] = (uint8_t)(irq_mask >> 8);
    params[1] = (uint8_t)(irq_mask & 0xFF);
    params[2] = (uint8_t)(dio1_mask >> 8);
    params[3] = (uint8_t)(dio1_mask & 0xFF);
    params[4] = 0x00;
    params[5] = 0x00;
    params[6] = 0x00;
    params[7] = 0x00;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_DIO_IRQ_PARAMS, params, 8);
    if(status != Sx1262StatusOk) return status;

    params[0] = 0x00;
    params[1] = 0x00;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_BUFFER_BASE_ADDRESS, params, 2);
    if(status != Sx1262StatusOk) return status;

    status = sx1262_clear_irq_status(instance, SX1262_IRQ_ALL);
    if(status != Sx1262StatusOk) return status;

    uint8_t payload_length = 255;
    if(instance->config.modulation == Sx1262ModulationLora) {
        if(instance->config.lora.implicit_header) {
            payload_length = instance->config.payload_length;
        }
    } else if(instance->config.fixed_length) {
        payload_length = instance->config.payload_length;
    }

    status = sx1262_config_apply_packet_params(instance, payload_length);
    if(status != Sx1262StatusOk) return status;

    uint32_t timeout;
    if(timeout_ms == 0) {
        timeout = single ? SX1262_RX_TIMEOUT_NONE : SX1262_RX_TIMEOUT_INF;
    } else {
        timeout = SX1262_TIMEOUT_MS_TO_TICKS(timeout_ms);
        if(timeout > 0xFFFFFEUL) {
            timeout = 0xFFFFFEUL;
        }
    }

    params[0] = (uint8_t)((timeout >> 16) & 0xFF);
    params[1] = (uint8_t)((timeout >> 8) & 0xFF);
    params[2] = (uint8_t)(timeout & 0xFF);

    /* switch the receive front-end on before entering Rx */
    sx1262_io_set_rx_enable(instance, true);
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_RX, params, 3);
    if(status != Sx1262StatusOk) {
        sx1262_io_set_rx_enable(instance, false);
    }
    return status;
}

Sx1262Status sx1262_start_rx(Sx1262* instance, uint32_t timeout_ms, bool single) {
    const uint16_t irq =
        SX1262_IRQ_RX_DONE | SX1262_IRQ_CRC_ERROR | SX1262_IRQ_HEADER_ERROR | SX1262_IRQ_TIMEOUT;
    return sx1262_start_rx_ext(instance, timeout_ms, single, irq, irq);
}

Sx1262Status sx1262_start_cad(Sx1262* instance) {
    assert(instance != NULL);

    if(!instance->configured) {
        return Sx1262StatusNotConfigured;
    }

    Sx1262Status status = sx1262_standby(instance);
    if(status != Sx1262StatusOk) return status;

    /* CAD_DETECTED and CAD_DONE both drive DIO1 */
    const uint16_t irq = SX1262_IRQ_CAD_DONE | SX1262_IRQ_CAD_DETECTED;
    uint8_t params[8] = {
        (uint8_t)(irq >> 8),
        (uint8_t)(irq & 0xFF),
        (uint8_t)(irq >> 8),
        (uint8_t)(irq & 0xFF),
        0x00,
        0x00,
        0x00,
        0x00,
    };
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_DIO_IRQ_PARAMS, params, 8);
    if(status != Sx1262StatusOk) return status;

    status = sx1262_clear_irq_status(instance, SX1262_IRQ_ALL);
    if(status != Sx1262StatusOk) return status;

    if(instance->config.modulation != Sx1262ModulationLora) {
        return Sx1262StatusInvalidParameter;
    }

    /* Defaults from Semtech AN: 4 CAD symbols, 10 dB detection threshold,
     * return to STDBY_RC on completion, no timeout. */
    uint8_t cad[7] = {
        0x02,
        (uint8_t)(instance->config.lora.spreading_factor + 13U),
        0x0A,
        0x00,
        0x00,
        0x00,
        0x00,
    };
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_CAD_PARAMS, cad, sizeof(cad));
    if(status != Sx1262StatusOk) return status;

    return sx1262_io_write_command(instance, SX1262_CMD_SET_CAD, NULL, 0);
}

Sx1262Status sx1262_read_rx_packet(
    Sx1262* instance,
    uint8_t* data,
    size_t capacity,
    size_t* len,
    Sx1262RxStatus* status) {
    assert(instance != NULL);
    assert(data != NULL);
    assert(len != NULL);

    /* payload length and start address in the radio buffer */
    uint8_t buffer_status[2];
    Sx1262Status result = sx1262_io_read_command(instance, (const uint8_t[]){SX1262_CMD_GET_RX_BUFFER_STATUS}, 1, buffer_status, 2);
    if(result != Sx1262StatusOk) return result;

    *len = buffer_status[0];

    /* The packet status has to be read before the payload: the chip drops
     * RSSI/SNR as soon as RX_DONE is acknowledged and a payload read is slow
     * enough to race with that on a busy bus. */
    if(status != NULL) {
        uint8_t packet_status[3];
        result = sx1262_io_read_command(instance, (const uint8_t[]){SX1262_CMD_GET_PACKET_STATUS}, 1, packet_status, 3);
        if(result != Sx1262StatusOk) return result;

        status->rssi = 0.0f;
        status->snr = 0.0f;
        status->frequency_error = 0;

        if(instance->config.modulation == Sx1262ModulationLora) {
            status->rssi = sx1262_rssi_to_dbm(packet_status[0]);
            status->snr = sx1262_snr_to_db(packet_status[1]);
            /* frequency error of the last packet, 20 bit two's complement */
            uint8_t raw[3];
            result = sx1262_read_register(instance, SX1262_REG_FREQ_ERROR, raw, 3);
            if(result != Sx1262StatusOk) return result;

            uint32_t freq_error = ((uint32_t)raw[0] << 16) | ((uint32_t)raw[1] << 8) | raw[2];
            freq_error &= 0x0FFFFFU;

            float error;
            if(freq_error & 0x80000U) {
                freq_error |= 0xFFF00000U;
                freq_error = ~freq_error + 1U;
                error = -1.0f * 1.55f * (float)freq_error /
                        (1600.0f / ((float)instance->config.lora.bandwidth_hz / 1000.0f));
            } else {
                error = 1.55f * (float)freq_error / (1600.0f / ((float)instance->config.lora.bandwidth_hz / 1000.0f));
            }
            status->frequency_error = (int32_t)error;
        } else {
            /* GFSK packet status starts with RssiSync, which is only meaningful
             * while the preamble detector runs; the average packet RSSI sits in
             * the next byte and matches the level seen in LoRa mode. */
            status->rssi = sx1262_rssi_to_dbm(packet_status[1]);
        }
    }

    size_t copy_len = (*len < capacity) ? *len : capacity;
    result = sx1262_read_buffer(instance, buffer_status[1], data, copy_len);
    if(result != Sx1262StatusOk) return result;

    return Sx1262StatusOk;
}

Sx1262Status sx1262_set_tx_continuous_wave(Sx1262* instance) {
    assert(instance != NULL);

    if(!instance->configured) {
        return Sx1262StatusNotConfigured;
    }
    Sx1262Status status = sx1262_io_ensure_awake(instance);
    if(status != Sx1262StatusOk) return status;
    sx1262_io_set_rx_enable(instance, false);
    return sx1262_io_write_command(instance, SX1262_CMD_SET_TX_CONTINUOUS_WAVE, NULL, 0);
}

Sx1262Status sx1262_set_tx_infinite_preamble(Sx1262* instance) {
    assert(instance != NULL);

    if(!instance->configured) {
        return Sx1262StatusNotConfigured;
    }
    Sx1262Status status = sx1262_io_ensure_awake(instance);
    if(status != Sx1262StatusOk) return status;
    sx1262_io_set_rx_enable(instance, false);
    return sx1262_io_write_command(instance, SX1262_CMD_SET_TX_INFINITE_PREAMBLE, NULL, 0);
}

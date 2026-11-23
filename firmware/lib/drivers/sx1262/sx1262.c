#include "sx1262_i.h"
#include "sx1262_regs.h"

#include <assert.h>
#include <stdlib.h>
#include <string.h>

uint32_t sx1262_frequency_to_frf(uint32_t frequency_hz) {
    return (uint32_t)(((uint64_t)frequency_hz << 25) / SX1262_XOSC_FREQ_HZ);
}

uint32_t sx1262_bit_rate_to_raw(uint32_t bit_rate) {
    if(bit_rate == 0) {
        return 0;
    }
    return (uint32_t)(((uint64_t)SX1262_XOSC_FREQ_HZ << 5) / bit_rate);
}

uint32_t sx1262_freq_dev_to_raw(uint32_t freq_dev_hz) {
    return (uint32_t)(((uint64_t)freq_dev_hz << 25) / SX1262_XOSC_FREQ_HZ);
}

float sx1262_rssi_to_dbm(uint8_t raw) {
    return -1.0f * (float)raw / 2.0f;
}

float sx1262_snr_to_db(uint8_t raw) {
    return (raw < 128) ? ((float)raw / 4.0f) : (((float)raw - 256.0f) / 4.0f);
}

uint32_t sx1262_airtime_us(const Sx1262Config* config, size_t payload_len) {
    if(config == NULL || payload_len == 0 || payload_len > SX1262_MAX_PAYLOAD) {
        return 0;
    }

    if(config->modulation == Sx1262ModulationLora) {
        const Sx1262LoraConfig* lora = &config->lora;
        if(lora->bandwidth_hz == 0 || lora->spreading_factor < 5) {
            return 0;
        }

        /* symbol time in us, rounded up so the estimate never runs short */
        uint64_t symbol_us = (((uint64_t)1U << lora->spreading_factor) * 1000000ULL +
                              lora->bandwidth_hz - 1U) /
                             lora->bandwidth_hz;

        /* preamble plus the 4.25 symbol sync of the explicit header */
        uint64_t airtime = ((uint64_t)config->preamble_length + 5U) * symbol_us;

        int32_t numerator = (int32_t)(8U * payload_len) - 4 * (int32_t)lora->spreading_factor + 28;
        numerator += lora->crc_enabled ? 16 : 0;
        numerator -= lora->implicit_header ? 20 : 0;

        int32_t denominator = 4 * ((int32_t)lora->spreading_factor -
                                   (lora->low_data_rate_optimize ? 2 : 0));
        if(denominator <= 0) {
            return 0;
        }

        int32_t blocks = (numerator + denominator - 1) / denominator;
        if(blocks < 0) {
            blocks = 0;
        }

        uint32_t coding_rate = (uint32_t)lora->coding_rate + 4U;
        uint32_t payload_symbols = 8U + (uint32_t)blocks * coding_rate;
        return (uint32_t)(airtime + (uint64_t)payload_symbols * symbol_us);
    }

    const Sx1262FskConfig* fsk = &config->fsk;
    if(fsk->bit_rate == 0) {
        return 0;
    }

    uint64_t bits = config->preamble_length;
    bits += (uint64_t)fsk->sync_word_len * 8U;
    bits += (uint64_t)payload_len * 8U;

    switch(fsk->crc) {
    case Sx1262FskCrc1Byte:
    case Sx1262FskCrc1ByteInverted:
        bits += 8;
        break;
    case Sx1262FskCrc2Byte:
    case Sx1262FskCrc2ByteInverted:
        bits += 16;
        break;
    default:
        break;
    }

    return (uint32_t)((bits * 1000000ULL + fsk->bit_rate - 1U) / fsk->bit_rate);
}

Sx1262* sx1262_alloc(const Sx1262Bus* bus) {
    assert(bus != NULL);

    Sx1262* instance = malloc(sizeof(Sx1262));
    if(instance == NULL) {
        return NULL;
    }

    instance->bus = bus;
    instance->configured = false;
    instance->sleeping = false;
    instance->calibrated_band = 0xFF;
    memset(&instance->config, 0, sizeof(instance->config));
    return instance;
}

void sx1262_free(Sx1262* instance) {
    assert(instance != NULL);
    free(instance);
}

Sx1262Status sx1262_reset(Sx1262* instance) {
    assert(instance != NULL);

    instance->bus->reset(instance->bus->context);
    /* a chip reset drops the calibration image and every register setting */
    instance->calibrated_band = 0xFF;
    if(!sx1262_io_wait_busy(instance)) {
        return Sx1262StatusTimeout;
    }

    /* NOP pulls NSS low to exit sleep mode, see SX1262 datasheet section 8.2.2.
     * The first commands after power-on reset report a startup status byte
     * (0xaa), so send a few unchecked wake-up commands before the caller
     * starts checking status bytes. */
    uint8_t mode = SX1262_STANDBY_RC;
    sx1262_io_write_command(instance, SX1262_CMD_NOP, NULL, 0);
    sx1262_io_write_command(instance, SX1262_CMD_SET_STANDBY, &mode, 1);
    sx1262_io_write_command(instance, SX1262_CMD_NOP, NULL, 0);

    return Sx1262StatusOk;
}

Sx1262Status sx1262_init(Sx1262* instance) {
    assert(instance != NULL);

    Sx1262Status status = sx1262_reset(instance);
    if(status != Sx1262StatusOk) return status;

    uint8_t data[2];

    /* start on the 13 MHz RC oscillator, the TCXO is configured in
     * apply_config and must be active before any calibration runs */
    data[0] = SX1262_STANDBY_RC;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_STANDBY, data, 1);
    if(status != Sx1262StatusOk) return status;

    /* both buffer regions start at 0 */
    data[0] = 0x00;
    data[1] = 0x00;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_BUFFER_BASE_ADDRESS, data, 2);
    if(status != Sx1262StatusOk) return status;

    return sx1262_clear_irq_status(instance, SX1262_IRQ_ALL);
}

const Sx1262Config* sx1262_get_config(const Sx1262* instance) {
    assert(instance != NULL);
    return &instance->config;
}

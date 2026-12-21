#include "sx1262_i.h"
#include "sx1262_regs.h"

#include <assert.h>
#include <stdlib.h>
#include <string.h>

void sx1262_config_defaults(Sx1262Config* config, Sx1262Modulation modulation) {
    if(config == NULL) {
        return;
    }

    memset(config, 0, sizeof(Sx1262Config));

    config->modulation = modulation;
    config->frequency = 868300000UL;
    config->tx_power = 14;
    config->tx_ramp = Sx1262PaRamp200us;
    config->pa_duty_cycle = 0x04;
    config->hp_max = 0x07;
    config->fallback_mode = Sx1262FallbackStbRc;
    config->rx_boosted_gain = false;
    config->preamble_length = 8;
    config->fixed_length = false;
    config->payload_length = 0;

    if(modulation == Sx1262ModulationLora) {
        /* SF9 / BW125 kHz / CR4/5, private sync word, CRC on */
        config->lora.spreading_factor = 9;
        config->lora.bandwidth_hz = 125000;
        config->lora.coding_rate = Sx1262LoraCr4_5;
        config->lora.low_data_rate_optimize = false;
        config->lora.sync_word = 0x12;
        config->lora.crc_enabled = true;
        config->lora.implicit_header = false;
        config->lora.iq_inverted = false;
        config->lora.symb_num_timeout = 0;
    } else {
        /* 4800 bps, 5 kHz deviation, 117.3 kHz Rx bandwidth, CCITT CRC */
        config->fsk.bit_rate = 4800;
        config->fsk.frequency_deviation = 5000;
        config->fsk.rx_bandwidth = 117300;
        config->fsk.shaping = Sx1262FskShapingNone;
        config->fsk.preamble_detect = Sx1262FskPreambleDetectOff;
        config->fsk.sync_word_len = 0;
        config->fsk.crc = Sx1262FskCrc2Byte;
        config->fsk.crc_seed = 0x1D0F;
        config->fsk.crc_poly = 0x1021;
        config->fsk.whitening = false;
        config->fsk.whitening_seed = 0x01FF;
    }
}

static const struct {
    uint32_t bandwidth_hz;
    uint8_t code;
} sx1262_lora_bandwidths[] = {
    {7800, SX1262_LORA_BW_7_8},   {10400, SX1262_LORA_BW_10_4},  {15600, SX1262_LORA_BW_15_6},
    {20800, SX1262_LORA_BW_20_8}, {31250, SX1262_LORA_BW_31_25}, {41700, SX1262_LORA_BW_41_7},
    {62500, SX1262_LORA_BW_62_5}, {125000, SX1262_LORA_BW_125_0}, {250000, SX1262_LORA_BW_250_0},
    {500000, SX1262_LORA_BW_500_0},
};

uint8_t sx1262_lora_bandwidth_to_code(uint32_t bandwidth_hz) {
    for(size_t i = 0; i < (sizeof(sx1262_lora_bandwidths) / sizeof(sx1262_lora_bandwidths[0])); i++) {
        if(sx1262_lora_bandwidths[i].bandwidth_hz == bandwidth_hz) {
            return sx1262_lora_bandwidths[i].code;
        }
    }
    return 0xFF;
}

static const struct {
    uint32_t bandwidth_hz;
    uint8_t code;
} sx1262_fsk_bandwidths[] = {
    {4800, SX1262_GFSK_RX_BW_4_8},   {5800, SX1262_GFSK_RX_BW_5_8},   {7300, SX1262_GFSK_RX_BW_7_3},
    {9700, SX1262_GFSK_RX_BW_9_7},   {11700, SX1262_GFSK_RX_BW_11_7}, {14600, SX1262_GFSK_RX_BW_14_6},
    {19500, SX1262_GFSK_RX_BW_19_5}, {23400, SX1262_GFSK_RX_BW_23_4}, {29300, SX1262_GFSK_RX_BW_29_3},
    {39000, SX1262_GFSK_RX_BW_39_0}, {46900, SX1262_GFSK_RX_BW_46_9}, {58600, SX1262_GFSK_RX_BW_58_6},
    {78200, SX1262_GFSK_RX_BW_78_2}, {93800, SX1262_GFSK_RX_BW_93_8}, {117300, SX1262_GFSK_RX_BW_117_3},
    {156200, SX1262_GFSK_RX_BW_156_2}, {187200, SX1262_GFSK_RX_BW_187_2}, {234300, SX1262_GFSK_RX_BW_234_3},
    {312000, SX1262_GFSK_RX_BW_312_0}, {373600, SX1262_GFSK_RX_BW_373_6}, {467000, SX1262_GFSK_RX_BW_467_0},
};

uint8_t sx1262_fsk_rx_bandwidth_to_code(uint32_t bandwidth_hz) {
    for(size_t i = 0; i < (sizeof(sx1262_fsk_bandwidths) / sizeof(sx1262_fsk_bandwidths[0])); i++) {
        if(sx1262_fsk_bandwidths[i].bandwidth_hz == bandwidth_hz) {
            return sx1262_fsk_bandwidths[i].code;
        }
    }
    return 0xFF;
}

Sx1262Status sx1262_config_validate(const Sx1262Config* config) {
    if(config == NULL) {
        return Sx1262StatusInvalidParameter;
    }

    /* SX1262 supports 150 - 960 MHz */
    if(config->frequency < 150000000UL || config->frequency > 960000000UL) {
        return Sx1262StatusInvalidParameter;
    }

    if(config->tx_power < -9 || config->tx_power > 22) {
        return Sx1262StatusInvalidParameter;
    }

    if(config->tx_ramp > Sx1262PaRamp3400us) {
        return Sx1262StatusInvalidParameter;
    }
    if(config->pa_duty_cycle > 7 || config->hp_max > 7) {
        return Sx1262StatusInvalidParameter;
    }
    if(config->tcxo_voltage == Sx1262TcxoNone) {
        /* allowed */
    } else if(config->tcxo_voltage > Sx1262Tcxo3V3) {
        return Sx1262StatusInvalidParameter;
    }
    if(config->fallback_mode > Sx1262FallbackFs) {
        return Sx1262StatusInvalidParameter;
    }

    if(config->preamble_length == 0) {
        return Sx1262StatusInvalidParameter;
    }
    if(config->fixed_length && config->payload_length == 0) {
        return Sx1262StatusInvalidParameter;
    }

    switch(config->modulation) {
    case Sx1262ModulationLora: {
        const Sx1262LoraConfig* lora = &config->lora;
        if(lora->spreading_factor < 5 || lora->spreading_factor > 12) {
            return Sx1262StatusInvalidParameter;
        }
        if(sx1262_lora_bandwidth_to_code(lora->bandwidth_hz) == 0xFF) {
            return Sx1262StatusInvalidParameter;
        }
        if(lora->coding_rate > Sx1262LoraCr4_8) {
            return Sx1262StatusInvalidParameter;
        }
    } break;
    case Sx1262ModulationFsk: {
        const Sx1262FskConfig* fsk = &config->fsk;
        if(fsk->bit_rate < 600 || fsk->bit_rate > 300000) {
            return Sx1262StatusInvalidParameter;
        }
        if(fsk->frequency_deviation == 0 || fsk->frequency_deviation > 200000) {
            return Sx1262StatusInvalidParameter;
        }
        if(sx1262_fsk_rx_bandwidth_to_code(fsk->rx_bandwidth) == 0xFF) {
            return Sx1262StatusInvalidParameter;
        }
        if(fsk->shaping > Sx1262FskShapingBt1_0) {
            return Sx1262StatusInvalidParameter;
        }
        if(fsk->preamble_detect > Sx1262FskPreambleDetect32) {
            return Sx1262StatusInvalidParameter;
        }
        if(fsk->sync_word_len > 8) {
            return Sx1262StatusInvalidParameter;
        }
        if(fsk->crc > Sx1262FskCrc2ByteInverted) {
            return Sx1262StatusInvalidParameter;
        }
        if(fsk->whitening_seed > 0x01FFU) {
            return Sx1262StatusInvalidParameter;
        }
    } break;
    default:
        return Sx1262StatusInvalidParameter;
    }

    return Sx1262StatusOk;
}

Sx1262Status sx1262_config_apply_packet_params(Sx1262* instance, uint8_t payload_len) {
    const Sx1262Config* config = &instance->config;
    uint8_t data[9];

    if(config->modulation == Sx1262ModulationLora) {
        data[0] = (uint8_t)((config->preamble_length >> 8) & 0xFF);
        data[1] = (uint8_t)(config->preamble_length & 0xFF);
        data[2] = config->lora.implicit_header ? SX1262_LORA_HEADER_IMPLICIT : SX1262_LORA_HEADER_EXPLICIT;
        data[3] = payload_len;
        data[4] = config->lora.crc_enabled ? SX1262_LORA_CRC_ON : SX1262_LORA_CRC_OFF;
        data[5] = config->lora.iq_inverted ? SX1262_LORA_IQ_INVERTED : SX1262_LORA_IQ_STANDARD;
        return sx1262_io_write_command(instance, SX1262_CMD_SET_PACKET_PARAMS, data, 6);
    }

    const Sx1262FskConfig* fsk = &config->fsk;
    uint8_t crc_type;
    switch(fsk->crc) {
    case Sx1262FskCrc1Byte:
        crc_type = SX1262_GFSK_CRC_1_BYTE;
        break;
    case Sx1262FskCrc2Byte:
        crc_type = SX1262_GFSK_CRC_2_BYTE;
        break;
    case Sx1262FskCrc1ByteInverted:
        crc_type = SX1262_GFSK_CRC_1_BYTE_INV;
        break;
    case Sx1262FskCrc2ByteInverted:
        crc_type = SX1262_GFSK_CRC_2_BYTE_INV;
        break;
    default:
        crc_type = SX1262_GFSK_CRC_OFF;
        break;
    }

    static const uint8_t preamble_detect[] = {
        SX1262_GFSK_PREAMBLE_DETECT_OFF,
        SX1262_GFSK_PREAMBLE_DETECT_8,
        SX1262_GFSK_PREAMBLE_DETECT_16,
        SX1262_GFSK_PREAMBLE_DETECT_24,
        SX1262_GFSK_PREAMBLE_DETECT_32,
    };

    data[0] = (uint8_t)((config->preamble_length >> 8) & 0xFF);
    data[1] = (uint8_t)(config->preamble_length & 0xFF);
    data[2] = preamble_detect[fsk->preamble_detect];
    data[3] = (uint8_t)(fsk->sync_word_len * 8); /* sync word length in bits */
    /* Address comparison is always off: addressing is left to the host. The
     * chip can only compare addresses in fixed-length packets and the quirks
     * around it are not worth exposing (see NOTES.md). */
    data[4] = 0x00;
    data[5] = config->fixed_length ? SX1262_GFSK_PACKET_FIXED : SX1262_GFSK_PACKET_VARIABLE;
    data[6] = payload_len;
    data[7] = crc_type;
    data[8] = fsk->whitening ? SX1262_GFSK_WHITENING_ON : SX1262_GFSK_WHITENING_OFF;
    return sx1262_io_write_command(instance, SX1262_CMD_SET_PACKET_PARAMS, data, 9);
}

static Sx1262Status sx1262_set_modulation_params(Sx1262* instance) {
    const Sx1262Config* config = &instance->config;
    uint8_t data[8];

    if(config->modulation == Sx1262ModulationLora) {
        const Sx1262LoraConfig* lora = &config->lora;
        data[0] = lora->spreading_factor;
        data[1] = sx1262_lora_bandwidth_to_code(lora->bandwidth_hz);
        data[2] = (uint8_t)lora->coding_rate + 1; /* 0x01..0x04 */
        data[3] = lora->low_data_rate_optimize ? SX1262_LORA_LOW_DATA_RATE_OPTIMIZE_ON :
                                                 SX1262_LORA_LOW_DATA_RATE_OPTIMIZE_OFF;
        return sx1262_io_write_command(instance, SX1262_CMD_SET_MODULATION_PARAMS, data, 4);
    }

    const Sx1262FskConfig* fsk = &config->fsk;
    static const uint8_t shaping[] = {
        SX1262_GFSK_SHAPING_NONE,
        SX1262_GFSK_SHAPING_BT_0_3,
        SX1262_GFSK_SHAPING_BT_0_5,
        SX1262_GFSK_SHAPING_BT_0_7,
        SX1262_GFSK_SHAPING_BT_1_0,
    };

    uint32_t bit_rate_raw = sx1262_bit_rate_to_raw(fsk->bit_rate);
    uint32_t freq_dev_raw = sx1262_freq_dev_to_raw(fsk->frequency_deviation);

    data[0] = (uint8_t)((bit_rate_raw >> 16) & 0xFF);
    data[1] = (uint8_t)((bit_rate_raw >> 8) & 0xFF);
    data[2] = (uint8_t)(bit_rate_raw & 0xFF);
    data[3] = shaping[fsk->shaping];
    data[4] = sx1262_fsk_rx_bandwidth_to_code(fsk->rx_bandwidth);
    data[5] = (uint8_t)((freq_dev_raw >> 16) & 0xFF);
    data[6] = (uint8_t)((freq_dev_raw >> 8) & 0xFF);
    data[7] = (uint8_t)(freq_dev_raw & 0xFF);
    return sx1262_io_write_command(instance, SX1262_CMD_SET_MODULATION_PARAMS, data, 8);
}

/** Calibration image band of a frequency. The datasheet defines image
 *  calibration per band; frequencies outside those bands get a synthetic id
 *  from the frequency itself so that moving far still recalibrates. */
static uint8_t sx1262_image_band(uint32_t frequency) {
    uint32_t band = frequency / 1000000UL;

    if(band >= 902 && band <= 928) {
        return 0;
    }
    if(band >= 863 && band <= 870) {
        return 1;
    }
    if(band >= 779 && band <= 787) {
        return 2;
    }
    if(band >= 470 && band <= 510) {
        return 3;
    }
    if(band >= 430 && band <= 440) {
        return 4;
    }
    return (uint8_t)(0x80U | (band / 8U));
}

static Sx1262Status sx1262_calibrate_image(Sx1262* instance, uint32_t frequency) {
    uint8_t data[2];

    switch(sx1262_image_band(frequency)) {
    case 0:
        data[0] = SX1262_CAL_IMG_902_MHZ_1;
        data[1] = SX1262_CAL_IMG_902_MHZ_2;
        break;
    case 1:
        data[0] = SX1262_CAL_IMG_863_MHZ_1;
        data[1] = SX1262_CAL_IMG_863_MHZ_2;
        break;
    case 2:
        data[0] = SX1262_CAL_IMG_779_MHZ_1;
        data[1] = SX1262_CAL_IMG_779_MHZ_2;
        break;
    case 3:
        data[0] = SX1262_CAL_IMG_470_MHZ_1;
        data[1] = SX1262_CAL_IMG_470_MHZ_2;
        break;
    case 4:
        data[0] = SX1262_CAL_IMG_430_MHZ_1;
        data[1] = SX1262_CAL_IMG_430_MHZ_2;
        break;
    default:
        /* custom calibration for other bands, see datasheet section 13.1.14 */
        data[0] = (uint8_t)(((frequency / 1000000UL) - 1) / 4) & 0xFEU;
        data[1] = (uint8_t)((((frequency / 1000000UL) + 1) / 4) | 0x01U);
        break;
    }

    return sx1262_io_write_command(instance, SX1262_CMD_CALIBRATE_IMAGE, data, 2);
}

Sx1262Status sx1262_set_frequency(Sx1262* instance, uint32_t frequency) {
    assert(instance != NULL);

    if(frequency < 150000000UL || frequency > 960000000UL) {
        return Sx1262StatusInvalidParameter;
    }
    if(!instance->configured) {
        return Sx1262StatusNotConfigured;
    }

    Sx1262Status status = sx1262_standby(instance);
    if(status != Sx1262StatusOk) return status;

    /* the image calibration depends on the band only, so a retune inside the
     * configured band costs one SetRfFrequency command */
    uint8_t band = sx1262_image_band(frequency);
    if(band != instance->calibrated_band) {
        status = sx1262_calibrate_image(instance, frequency);
        if(status != Sx1262StatusOk) return status;
        instance->calibrated_band = band;
    }

    uint32_t frf = sx1262_frequency_to_frf(frequency);
    uint8_t data[4] = {
        (uint8_t)((frf >> 24) & 0xFF),
        (uint8_t)((frf >> 16) & 0xFF),
        (uint8_t)((frf >> 8) & 0xFF),
        (uint8_t)(frf & 0xFF),
    };
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_RF_FREQUENCY, data, 4);
    if(status != Sx1262StatusOk) return status;

    instance->config.frequency = frequency;
    return Sx1262StatusOk;
}

static Sx1262Status sx1262_apply_register_fixes(Sx1262* instance) {
    const Sx1262Config* config = &instance->config;
    Sx1262Status status;
    uint8_t value[2];

    /* workaround 15.1: fix receiver sensitivity for LoRa 500 kHz */
    status = sx1262_read_register(instance, SX1262_REG_SENSITIVITY_CONFIG, value, 1);
    if(status != Sx1262StatusOk) return status;
    if(config->modulation == Sx1262ModulationLora && config->lora.bandwidth_hz == 500000) {
        value[0] &= 0xFBU;
    } else {
        value[0] |= 0x04U;
    }
    status = sx1262_write_register(instance, SX1262_REG_SENSITIVITY_CONFIG, value, 1);
    if(status != Sx1262StatusOk) return status;

    /* workaround 15.2: fix overly eager PA clamping */
    status = sx1262_read_register(instance, SX1262_REG_TX_CLAMP_CONFIG, value, 1);
    if(status != Sx1262StatusOk) return status;
    value[0] |= 0x1EU;
    status = sx1262_write_register(instance, SX1262_REG_TX_CLAMP_CONFIG, value, 1);
    if(status != Sx1262StatusOk) return status;

    /* workaround 15.3: fix timeout in LoRa implicit header mode */
    if(config->modulation == Sx1262ModulationLora && config->lora.implicit_header) {
        value[0] = 0x00;
        status = sx1262_write_register(instance, SX1262_REG_RTC_CTRL, value, 1);
        if(status != Sx1262StatusOk) return status;

        status = sx1262_read_register(instance, SX1262_REG_EVENT_MASK, value, 1);
        if(status != Sx1262StatusOk) return status;
        value[0] |= 0x02U;
        status = sx1262_write_register(instance, SX1262_REG_EVENT_MASK, value, 1);
        if(status != Sx1262StatusOk) return status;
    }

    /* workaround 15.4: fix IQ configuration */
    status = sx1262_read_register(instance, SX1262_REG_IQ_CONFIG, value, 1);
    if(status != Sx1262StatusOk) return status;
    if(config->modulation == Sx1262ModulationLora && config->lora.iq_inverted) {
        value[0] &= 0xFBU;
    } else {
        value[0] |= 0x04U;
    }
    status = sx1262_write_register(instance, SX1262_REG_IQ_CONFIG, value, 1);
    if(status != Sx1262StatusOk) return status;

    /* Heltec/Semtech undocumented RX sensitivity patch: set bit 0 of register
     * 0x8B5 when the board enables it. It is applied after Calibrate(ALL),
     * which clears this bit. */
    if(!config->rx_sensitivity_patch) {
        return Sx1262StatusOk;
    }
    status = sx1262_read_register(instance, SX1262_REG_RX_SENSITIVITY_PATCH, value, 1);
    if(status != Sx1262StatusOk) return status;
    value[0] |= SX1262_RX_SENSITIVITY_PATCH_BIT;
    return sx1262_write_register(instance, SX1262_REG_RX_SENSITIVITY_PATCH, value, 1);
}

static Sx1262Status sx1262_apply_modem_config(Sx1262* instance) {
    const Sx1262Config* config = &instance->config;
    Sx1262Status status;

    if(config->modulation == Sx1262ModulationLora) {
        const Sx1262LoraConfig* lora = &config->lora;

        /* LoRa sync word registers */
        uint8_t sync_word[2] = {
            (uint8_t)((lora->sync_word & 0xF0U) | 0x04U),
            (uint8_t)(((lora->sync_word & 0x0FU) << 4) | 0x04U),
        };
        status = sx1262_write_register(instance, SX1262_REG_LORA_SYNC_WORD_MSB, sync_word, 2);
        if(status != Sx1262StatusOk) return status;

        /* LoRa symbol number timeout */
        return sx1262_io_write_command(instance, SX1262_CMD_SET_LORA_SYMB_NUM_TIMEOUT, &lora->symb_num_timeout, 1);
    }

    const Sx1262FskConfig* fsk = &config->fsk;

    /* GFSK sync word registers */
    if(fsk->sync_word_len > 0) {
        status = sx1262_write_register(instance, SX1262_REG_SYNC_WORD_0, fsk->sync_word, fsk->sync_word_len);
        if(status != Sx1262StatusOk) return status;
    }

    /* CRC seed and polynomial */
    uint8_t value[2];
    value[0] = (uint8_t)(fsk->crc_seed >> 8);
    value[1] = (uint8_t)(fsk->crc_seed & 0xFF);
    status = sx1262_write_register(instance, SX1262_REG_CRC_INITIAL_MSB, value, 2);
    if(status != Sx1262StatusOk) return status;

    value[0] = (uint8_t)(fsk->crc_poly >> 8);
    value[1] = (uint8_t)(fsk->crc_poly & 0xFF);
    status = sx1262_write_register(instance, SX1262_REG_CRC_POLYNOMIAL_MSB, value, 2);
    if(status != Sx1262StatusOk) return status;

    /* whitening seed, the 7 MSBs of the register must be preserved */
    if(fsk->whitening) {
        status = sx1262_read_register(instance, SX1262_REG_WHITENING_INITIAL_MSB, value, 1);
        if(status != Sx1262StatusOk) return status;
        value[0] = (uint8_t)((value[0] & 0xFEU) | ((fsk->whitening_seed >> 8) & 0x01U));
        value[1] = (uint8_t)(fsk->whitening_seed & 0xFF);
        status = sx1262_write_register(instance, SX1262_REG_WHITENING_INITIAL_MSB, value, 2);
        if(status != Sx1262StatusOk) return status;
    }

    return Sx1262StatusOk;
}

/* Reference clock, regulator, RF switch and the calibrations that depend on
 * them. Runs before anything else touches the RF path. */
static Sx1262Status sx1262_apply_clock(Sx1262* instance, const Sx1262Config* config) {
    uint8_t data[4];
    Sx1262Status status;

    if(config->tcxo_voltage != Sx1262TcxoNone) {
        static const uint8_t tcxo_voltage[] = {
            SX1262_DIO3_OUTPUT_1_6,
            SX1262_DIO3_OUTPUT_1_7,
            SX1262_DIO3_OUTPUT_1_8,
            SX1262_DIO3_OUTPUT_2_2,
            SX1262_DIO3_OUTPUT_2_4,
            SX1262_DIO3_OUTPUT_2_7,
            SX1262_DIO3_OUTPUT_3_0,
            SX1262_DIO3_OUTPUT_3_3,
        };
        data[0] = tcxo_voltage[config->tcxo_voltage - 1];
        uint32_t delay = (uint32_t)(((uint64_t)config->tcxo_delay_us * 64U) / 1000U);
        data[1] = (uint8_t)((delay >> 16) & 0xFF);
        data[2] = (uint8_t)((delay >> 8) & 0xFF);
        data[3] = (uint8_t)(delay & 0xFF);
        status = sx1262_io_write_command(instance, SX1262_CMD_SET_DIO3_AS_TCXO_CTRL, data, 4);
        if(status != Sx1262StatusOk) return status;

        /* the chip needs the reference clock running before it can calibrate,
         * give the TCXO its startup time instead of relying on the chip */
        uint32_t tcxo_startup_ms = (config->tcxo_delay_us + 999U) / 1000U;
        instance->bus->delay_ms(instance->bus->context, (tcxo_startup_ms > 0) ? tcxo_startup_ms : 1U);
    }

    data[0] = config->use_ldo ? SX1262_REGULATOR_LDO : SX1262_REGULATOR_DC_DC;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_REGULATOR_MODE, data, 1);
    if(status != Sx1262StatusOk) return status;

    data[0] = config->dio2_rf_switch ? SX1262_DIO2_AS_RF_SWITCH : SX1262_DIO2_AS_IRQ;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_DIO2_AS_RF_SWITCH_CTRL, data, 1);
    if(status != Sx1262StatusOk) return status;

    data[0] = SX1262_CALIBRATE_ALL;
    status = sx1262_io_write_command(instance, SX1262_CMD_CALIBRATE, data, 1);
    if(status != Sx1262StatusOk) return status;
    instance->bus->delay_ms(instance->bus->context, SX1262_CALIBRATE_TIME_MS);

    status = sx1262_calibrate_image(instance, config->frequency);
    if(status != Sx1262StatusOk) return status;
    instance->calibrated_band = sx1262_image_band(config->frequency);

    /* the chip latches XOSC_START_ERR from the power-on window, before the
     * TCXO is configured; drop the stale latch so diagnostics show the state
     * of this configuration */
    return sx1262_io_write_command(instance, SX1262_CMD_CLEAR_DEVICE_ERRORS, NULL, 0);
}

/* Packet type, frequency, PA and Tx parameters. */
static Sx1262Status sx1262_apply_rf(Sx1262* instance, const Sx1262Config* config) {
    uint8_t data[4];
    Sx1262Status status;

    data[0] = (config->modulation == Sx1262ModulationLora) ? SX1262_PACKET_TYPE_LORA :
                                                              SX1262_PACKET_TYPE_GFSK;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_PACKET_TYPE, data, 1);
    if(status != Sx1262StatusOk) return status;

    uint32_t frf = sx1262_frequency_to_frf(config->frequency);
    data[0] = (uint8_t)((frf >> 24) & 0xFF);
    data[1] = (uint8_t)((frf >> 16) & 0xFF);
    data[2] = (uint8_t)((frf >> 8) & 0xFF);
    data[3] = (uint8_t)(frf & 0xFF);
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_RF_FREQUENCY, data, 4);
    if(status != Sx1262StatusOk) return status;

    data[0] = config->pa_duty_cycle;
    data[1] = config->hp_max;
    data[2] = SX1262_PA_CONFIG_DEVICE_SEL;
    data[3] = SX1262_PA_CONFIG_PA_LUT;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_PA_CONFIG, data, 4);
    if(status != Sx1262StatusOk) return status;

    /* power is in dBm, two's complement, -9..+22 (SetTxParams table) */
    data[0] = (uint8_t)(int8_t)config->tx_power;
    data[1] = (uint8_t)config->tx_ramp;
    status = sx1262_io_write_command(instance, SX1262_CMD_SET_TX_PARAMS, data, 2);
    if(status != Sx1262StatusOk) return status;

    switch(config->fallback_mode) {
    case Sx1262FallbackStbXosc:
        data[0] = SX1262_FALLBACK_STDBY_XOSC;
        break;
    case Sx1262FallbackFs:
        data[0] = SX1262_FALLBACK_FS;
        break;
    default:
        data[0] = SX1262_FALLBACK_STDBY_RC;
        break;
    }
    return sx1262_io_write_command(instance, SX1262_CMD_SET_RX_TX_FALLBACK_MODE, data, 1);
}

/* Modulation, packet parameters and the modem specific register setup. */
static Sx1262Status sx1262_apply_packet_layer(Sx1262* instance, const Sx1262Config* config) {
    uint8_t payload_length = 255;
    if(config->modulation == Sx1262ModulationLora) {
        if(config->lora.implicit_header) {
            payload_length = config->payload_length;
        }
    } else if(config->fixed_length) {
        payload_length = config->payload_length;
    }

    Sx1262Status status = sx1262_set_modulation_params(instance);
    if(status != Sx1262StatusOk) return status;

    status = sx1262_config_apply_packet_params(instance, payload_length);
    if(status != Sx1262StatusOk) return status;

    status = sx1262_apply_modem_config(instance);
    if(status != Sx1262StatusOk) return status;

    return sx1262_apply_register_fixes(instance);
}

Sx1262Status sx1262_apply_config(Sx1262* instance, const Sx1262Config* config) {
    assert(instance != NULL);

    Sx1262Status status = sx1262_config_validate(config);
    if(status != Sx1262StatusOk) return status;

    /* store the configuration first, the helpers below work on it */
    instance->config = *config;

    status = sx1262_standby(instance);
    if(status != Sx1262StatusOk) return status;

    status = sx1262_apply_clock(instance, config);
    if(status != Sx1262StatusOk) return status;

    status = sx1262_apply_rf(instance, config);
    if(status != Sx1262StatusOk) return status;

    status = sx1262_apply_packet_layer(instance, config);
    if(status != Sx1262StatusOk) return status;

    uint8_t rx_gain = config->rx_boosted_gain ? SX1262_RX_GAIN_BOOSTED : SX1262_RX_GAIN_POWER_SAVING;
    status = sx1262_write_register(instance, SX1262_REG_RX_GAIN, &rx_gain, 1);
    if(status != Sx1262StatusOk) return status;

    instance->configured = true;
    return Sx1262StatusOk;
}

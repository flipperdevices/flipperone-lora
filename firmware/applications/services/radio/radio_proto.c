/**
 * @file radio_proto.c
 * @brief Radio configuration protobuf mapping and settings payload codec
 */
#include "radio_proto.h"

#include <pb_decode.h>
#include <pb_encode.h>

#include <string.h>

void radio_proto_config_from(const flipperone_radio_modem_RadioConfig* src, Sx1262Config* dst) {
    memset(dst, 0, sizeof(Sx1262Config));

    dst->modulation =
        (src->modulation == flipperone_radio_modem_Modulation_MODULATION_FSK) ? Sx1262ModulationFsk :
                                                                                Sx1262ModulationLora;
    dst->frequency = src->frequency;
    dst->tx_power = (int8_t)src->tx_power;
    dst->tx_ramp = (Sx1262PaRamp)src->tx_ramp;
    dst->rx_boosted_gain = src->rx_boosted_gain;
    dst->preamble_length = (uint16_t)src->preamble_length;
    dst->fixed_length = src->fixed_length;
    dst->payload_length = (uint8_t)src->payload_length;

    if(src->which_modem_config == flipperone_radio_modem_RadioConfig_lora_tag) {
        const flipperone_radio_modem_LoraConfig* lora = &src->modem_config.lora;
        dst->lora.spreading_factor = (uint8_t)lora->spreading_factor;
        dst->lora.bandwidth_hz = lora->bandwidth_hz;
        dst->lora.coding_rate = (Sx1262LoraCodingRate)lora->coding_rate;
        dst->lora.low_data_rate_optimize = lora->low_data_rate_optimize;
        dst->lora.sync_word = (uint8_t)lora->sync_word;
        dst->lora.crc_enabled = lora->crc_enabled;
        dst->lora.implicit_header = lora->implicit_header;
        dst->lora.iq_inverted = lora->iq_inverted;
        dst->lora.symb_num_timeout = (uint8_t)lora->symb_num_timeout;
    } else if(src->which_modem_config == flipperone_radio_modem_RadioConfig_fsk_tag) {
        const flipperone_radio_modem_FskConfig* fsk = &src->modem_config.fsk;
        dst->fsk.bit_rate = fsk->bit_rate;
        dst->fsk.frequency_deviation = fsk->frequency_deviation;
        dst->fsk.rx_bandwidth = fsk->rx_bandwidth;
        dst->fsk.shaping = (Sx1262FskShaping)fsk->shaping;
        dst->fsk.preamble_detect = (Sx1262FskPreambleDetect)fsk->preamble_detect;
        dst->fsk.sync_word_len = (fsk->sync_word.size <= sizeof(dst->fsk.sync_word)) ?
                                     (uint8_t)fsk->sync_word.size :
                                     (uint8_t)sizeof(dst->fsk.sync_word);
        memcpy(dst->fsk.sync_word, fsk->sync_word.bytes, dst->fsk.sync_word_len);
        dst->fsk.crc = (Sx1262FskCrcType)fsk->crc;
        dst->fsk.crc_seed = (uint16_t)fsk->crc_seed;
        dst->fsk.crc_poly = (uint16_t)fsk->crc_poly;
        dst->fsk.whitening = fsk->whitening;
        dst->fsk.whitening_seed = (uint16_t)fsk->whitening_seed;
    }
}

void radio_proto_config_to(const Sx1262Config* src, flipperone_radio_modem_RadioConfig* dst) {
    memset(dst, 0, sizeof(flipperone_radio_modem_RadioConfig));

    dst->modulation = (src->modulation == Sx1262ModulationFsk) ?
                          flipperone_radio_modem_Modulation_MODULATION_FSK :
                          flipperone_radio_modem_Modulation_MODULATION_LORA;
    dst->frequency = src->frequency;
    dst->tx_power = src->tx_power;
    dst->tx_ramp = (flipperone_radio_modem_PaRamp)src->tx_ramp;
    dst->rx_boosted_gain = src->rx_boosted_gain;
    dst->preamble_length = src->preamble_length;
    dst->fixed_length = src->fixed_length;
    dst->payload_length = src->payload_length;

    if(src->modulation == Sx1262ModulationLora) {
        flipperone_radio_modem_LoraConfig* lora = &dst->modem_config.lora;
        dst->which_modem_config = flipperone_radio_modem_RadioConfig_lora_tag;
        lora->spreading_factor = src->lora.spreading_factor;
        lora->bandwidth_hz = src->lora.bandwidth_hz;
        lora->coding_rate = (flipperone_radio_modem_LoraCodingRate)src->lora.coding_rate;
        lora->low_data_rate_optimize = src->lora.low_data_rate_optimize;
        lora->sync_word = src->lora.sync_word;
        lora->crc_enabled = src->lora.crc_enabled;
        lora->implicit_header = src->lora.implicit_header;
        lora->iq_inverted = src->lora.iq_inverted;
        lora->symb_num_timeout = src->lora.symb_num_timeout;
    } else {
        flipperone_radio_modem_FskConfig* fsk = &dst->modem_config.fsk;
        dst->which_modem_config = flipperone_radio_modem_RadioConfig_fsk_tag;
        fsk->bit_rate = src->fsk.bit_rate;
        fsk->frequency_deviation = src->fsk.frequency_deviation;
        fsk->rx_bandwidth = src->fsk.rx_bandwidth;
        fsk->shaping = (flipperone_radio_modem_FskShaping)src->fsk.shaping;
        fsk->preamble_detect = (flipperone_radio_modem_FskPreambleDetect)src->fsk.preamble_detect;
        fsk->sync_word.size = src->fsk.sync_word_len;
        memcpy(fsk->sync_word.bytes, src->fsk.sync_word, src->fsk.sync_word_len);
        fsk->crc = (flipperone_radio_modem_FskCrcType)src->fsk.crc;
        fsk->crc_seed = src->fsk.crc_seed;
        fsk->crc_poly = src->fsk.crc_poly;
        fsk->whitening = src->fsk.whitening;
        fsk->whitening_seed = src->fsk.whitening_seed;
    }
}

bool radio_proto_encode_config(
    const Sx1262Config* config,
    uint8_t* data,
    size_t max_len,
    size_t* out_len) {
    if(config == NULL || data == NULL || out_len == NULL) {
        return false;
    }

    flipperone_radio_modem_RadioConfig proto;
    radio_proto_config_to(config, &proto);

    pb_ostream_t stream = pb_ostream_from_buffer(data, max_len);
    if(!pb_encode(&stream, flipperone_radio_modem_RadioConfig_fields, &proto)) {
        return false;
    }
    *out_len = stream.bytes_written;
    return true;
}

bool radio_proto_decode_config(
    const uint8_t* data,
    size_t len,
    Sx1262Config* config) {
    if(data == NULL || config == NULL) {
        return false;
    }

    flipperone_radio_modem_RadioConfig proto;
    memset(&proto, 0, sizeof(proto));
    pb_istream_t stream = pb_istream_from_buffer(data, len);
    if(!pb_decode(&stream, flipperone_radio_modem_RadioConfig_fields, &proto)) {
        return false;
    }
    if(proto.which_modem_config != flipperone_radio_modem_RadioConfig_lora_tag &&
       proto.which_modem_config != flipperone_radio_modem_RadioConfig_fsk_tag) {
        return false;
    }

    radio_proto_config_from(&proto, config);
    return true;
}

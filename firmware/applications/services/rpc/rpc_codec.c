#include "rpc_i.h"

#include <radio/radio.h>
#include <version/version.h>

#include <pb_encode.h>
#include <pb_decode.h>
#include <radio_modem.pb.h>

#include <stdio.h>
#include <string.h>

void rpc_config_from_proto(const flipperone_radio_modem_RadioConfig* src, Sx1262Config* dst) {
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
        dst->fsk.sync_word_len =
            (fsk->sync_word.size <= sizeof(dst->fsk.sync_word)) ? (uint8_t)fsk->sync_word.size : sizeof(dst->fsk.sync_word);
        memcpy(dst->fsk.sync_word, fsk->sync_word.bytes, dst->fsk.sync_word_len);
        dst->fsk.crc = (Sx1262FskCrcType)fsk->crc;
        dst->fsk.crc_seed = (uint16_t)fsk->crc_seed;
        dst->fsk.crc_poly = (uint16_t)fsk->crc_poly;
        dst->fsk.whitening = fsk->whitening;
        dst->fsk.whitening_seed = (uint16_t)fsk->whitening_seed;
    }
}

void rpc_config_to_proto(const Sx1262Config* src, flipperone_radio_modem_RadioConfig* dst) {
    memset(dst, 0, sizeof(flipperone_radio_modem_RadioConfig));

    dst->modulation = (src->modulation == Sx1262ModulationFsk) ? flipperone_radio_modem_Modulation_MODULATION_FSK :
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

void rpc_fhss_from_proto(const flipperone_radio_modem_RadioConfig* src, FhssConfig* dst) {
    /* proto3 marks the submessage as present only when the host touched it; a
     * touched but empty block (channels = 0) is not a usable grid either, so
     * both fall back to the defaults, hopping off */
    if(!src->has_fhss || src->fhss.channels == 0) {
        fhss_config_defaults(dst);
        return;
    }

    dst->enabled = src->fhss.enabled;
    dst->freq_min = src->fhss.freq_min;
    dst->freq_max = src->fhss.freq_max;
    dst->channels = (uint8_t)src->fhss.channels;
    dst->seed = src->fhss.seed;
    dst->hop_packets = (uint8_t)src->fhss.hop_packets;
}

void rpc_fhss_to_proto(const FhssConfig* src, flipperone_radio_modem_RadioConfig* dst) {
    dst->has_fhss = true;
    dst->fhss.enabled = src->enabled;
    dst->fhss.freq_min = src->freq_min;
    dst->fhss.freq_max = src->freq_max;
    dst->fhss.channels = src->channels;
    dst->fhss.seed = src->seed;
    dst->fhss.hop_packets = src->hop_packets;
}

flipperone_radio_modem_Status rpc_status_from_sx1262(Sx1262Status status) {
    switch(status) {
    case Sx1262StatusOk:
        return flipperone_radio_modem_Status_STATUS_OK;
    case Sx1262StatusInvalidParameter:
        return flipperone_radio_modem_Status_STATUS_INVALID_PARAMETER;
    case Sx1262StatusTimeout:
        return flipperone_radio_modem_Status_STATUS_TIMEOUT;
    case Sx1262StatusNotConfigured:
        return flipperone_radio_modem_Status_STATUS_ERROR;
    case Sx1262StatusBusy:
        return flipperone_radio_modem_Status_STATUS_BUSY;
    default:
        return flipperone_radio_modem_Status_STATUS_RADIO_ERROR;
    }
}

void rpc_stats_to_proto(const RadioStats* src, flipperone_radio_modem_RadioStats* dst) {
    memset(dst, 0, sizeof(flipperone_radio_modem_RadioStats));

    switch(src->state) {
    case RadioStateRx:
        dst->state = flipperone_radio_modem_RadioState_RADIO_STATE_RX;
        break;
    case RadioStateTx:
        dst->state = flipperone_radio_modem_RadioState_RADIO_STATE_TX;
        break;
    default:
        dst->state = flipperone_radio_modem_RadioState_RADIO_STATE_IDLE;
        break;
    }

    dst->uptime = src->uptime_ms;
    dst->tx_packets = src->tx_packets;
    dst->tx_bytes = src->tx_bytes;
    dst->tx_errors = src->tx_errors;
    dst->rx_packets = src->rx_packets;
    dst->rx_bytes = src->rx_bytes;
    dst->rx_crc_errors = src->rx_crc_errors;
    dst->rx_header_errors = src->rx_header_errors;
    dst->rx_timeouts = src->rx_timeouts;
    dst->rx_dropped = src->rx_dropped;
    dst->tx_queue_drops = src->tx_queue_drops;
    dst->tx_queue_depth = src->tx_queue_depth;
    dst->rssi = src->rssi;
    dst->snr = src->snr;
    dst->frequency_error = src->frequency_error;
    dst->noise_floor_dbm = src->noise_floor_dbm;
    dst->last_rx_timestamp = src->last_rx_timestamp;

    dst->fhss_index = src->fhss_index;
    dst->fhss_channel = src->fhss_channel;
    dst->fhss_frequency = src->fhss_frequency;
    dst->fhss_hops = src->fhss_hops;
    dst->fhss_locked = src->fhss_locked;
}

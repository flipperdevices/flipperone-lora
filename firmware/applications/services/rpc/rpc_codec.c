#include "rpc_i.h"

#include <radio/radio.h>
#include <version/version.h>

#include <pb_encode.h>
#include <pb_decode.h>
#include <radio_modem.pb.h>

#include <stdio.h>
#include <string.h>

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
}

/**
 * @file radio_rx.c
 * @brief Reception handling of the radio service
 */
#include "radio_i.h"

Sx1262Status radio_service_start_rx(RadioService* instance) {
    Sx1262Status status =
        sx1262_start_rx(instance->radio, instance->rx_timeout_ms, instance->rx_single);
    if(status == Sx1262StatusOk) {
        radio_service_set_state(instance, RadioStateRx);
    } else {
        FURI_LOG_E(RADIO_TAG, "Rx start failed: %d", status);
        instance->rx_enabled = false;
        radio_service_set_state(instance, RadioStateIdle);
    }
    return status;
}

void radio_service_rx_event(RadioService* instance, uint16_t irq) {
    /* A failed CRC/header leaves the Rx buffer untouched, so what the buffer
     * still holds is the previous packet. Such packets are counted only, never
     * published: the payload would be a duplicate of an older frame. */
    const bool payload_valid = (irq & (SX1262_IRQ_CRC_ERROR | SX1262_IRQ_HEADER_ERROR)) == 0;

    if(irq & SX1262_IRQ_CRC_ERROR) {
        instance->stats.rx_crc_errors++;
    }
    if(irq & SX1262_IRQ_HEADER_ERROR) {
        instance->stats.rx_header_errors++;
    }

    if((irq & (SX1262_IRQ_CRC_ERROR | SX1262_IRQ_HEADER_ERROR)) != 0 && instance->fhss_running) {
        /* a corrupt packet still means the transmitter is on this channel: the
         * next packet will be on the next channel, so keep the hop cadence */
        radio_fhss_on_packet_boundary(instance);
    }

    if((irq & SX1262_IRQ_RX_DONE) == 0) {
        return;
    }

    RadioEvent event = {
        .type = RadioEventPacketReceived,
        .timestamp_ms = furi_get_tick(),
    };

    size_t length = 0;
    Sx1262RxStatus rx_status = {0};
    Sx1262Status status = sx1262_read_rx_packet(
        instance->radio, event.rx.data, sizeof(event.rx.data), &length, &rx_status);

    if(status == Sx1262StatusOk && payload_valid) {
        event.rx.length = length;
        event.rx.rssi = rx_status.rssi;
        event.rx.snr = rx_status.snr;
        event.rx.frequency_error = rx_status.frequency_error;
        event.rx.crc_ok = true;
        event.rx.sequence = instance->rx_sequence++;
        /* the driver keeps the live carrier, so a hopped packet reports the
         * channel it actually arrived on */
        event.rx.channel = instance->fhss_running ? instance->fhss_channel : 0xFF;
        event.rx.frequency = sx1262_get_config(instance->radio)->frequency;

        instance->stats.rx_packets++;
        instance->stats.rx_bytes += length;
        instance->stats.rssi = rx_status.rssi;
        instance->stats.snr = rx_status.snr;
        instance->stats.frequency_error = rx_status.frequency_error;
        instance->stats.last_rx_timestamp = event.timestamp_ms;

        radio_fhss_on_rx_packet(instance, length);
        radio_service_publish(instance, &event);
    } else {
        instance->stats.rx_dropped++;
    }

    if(instance->rx_single) {
        /* the radio leaves Rx automatically, update the state */
        instance->rx_enabled = false;
        radio_service_set_state(instance, RadioStateIdle);
        radio_fhss_stop(instance);
    }
}

/**
 * @file radio_tx.c
 * @brief Tx queue and transmission handling of the radio service
 */
#include "radio_i.h"

bool radio_service_tx_queue_push(RadioService* instance, const RadioCommand* command) {
    if(instance->tx_count >= RADIO_TX_QUEUE_LEN) {
        /* drop the oldest packet to keep the stream fresh */
        instance->tx_head = (instance->tx_head + 1) % RADIO_TX_QUEUE_LEN;
        instance->tx_count--;
        instance->stats.tx_queue_drops++;
    }

    RadioTxItem* item = &instance->tx_queue[instance->tx_tail];
    item->queued = true;
    item->len = command->send.len;
    memcpy(item->data, command->send.data, command->send.len);
    item->tx_id = command->send.tx_id;
    item->timeout_ms = command->send.timeout_ms;

    instance->tx_tail = (instance->tx_tail + 1) % RADIO_TX_QUEUE_LEN;
    instance->tx_count++;
    return true;
}

RadioTxItem* radio_service_tx_queue_front(RadioService* instance) {
    if(instance->tx_count == 0) {
        return NULL;
    }
    return &instance->tx_queue[instance->tx_head];
}

void radio_service_tx_queue_pop(RadioService* instance) {
    if(instance->tx_count == 0) {
        return;
    }
    instance->tx_queue[instance->tx_head].queued = false;
    instance->tx_head = (instance->tx_head + 1) % RADIO_TX_QUEUE_LEN;
    instance->tx_count--;
}

/** Airtime of the front item, i.e. how long the chip was keyed */
static uint32_t radio_service_tx_airtime_us(const RadioTxItem* item) {
    if(item == NULL) {
        return 0;
    }
    return (furi_get_tick() - item->timestamp_ms) * 1000U;
}

static void radio_service_publish_tx(RadioService* instance, uint32_t tx_id, uint32_t airtime_us, Sx1262Status status) {
    RadioEvent event = {
        .type = RadioEventPacketSent,
        .timestamp_ms = furi_get_tick(),
        .tx =
            {
                .tx_id = tx_id,
                .airtime_us = airtime_us,
                .queue_depth = (uint32_t)instance->tx_count,
                .status = status,
            },
    };
    radio_service_publish(instance, &event);
}

void radio_service_start_next_tx(RadioService* instance) {
    if(instance->fhss_running) {
        /* the hop timer paces transmission: one packet per slot, on the
         * channel of that slot */
        instance->tx_active = false;
        radio_service_set_state(instance, instance->rx_enabled ? RadioStateRx : RadioStateIdle);
        return;
    }

    /* packets that fail to start are dropped inside, so this drains them */
    while(instance->tx_count > 0) {
        if(radio_service_tx_start_front(instance)) {
            return;
        }
    }

    /* nothing to send, resume reception */
    instance->tx_active = false;
    if(instance->rx_enabled) {
        radio_service_start_rx(instance);
    } else {
        radio_service_set_state(instance, RadioStateIdle);
    }
}

bool radio_service_tx_start_front(RadioService* instance) {
    RadioTxItem* item = radio_service_tx_queue_front(instance);
    if(item == NULL) {
        return false;
    }

    item->timestamp_ms = furi_get_tick();
    /* The front-end carries the transmit path too: power it before the driver
     * drops the receive flag, or it would blink off for the length of the call */
    radio_frontend_set_tx(true);
    Sx1262Status status = sx1262_start_tx(instance->radio, item->data, item->len, item->timeout_ms);
    if(status == Sx1262StatusOk) {
        instance->tx_active = true;
        radio_service_set_state(instance, RadioStateTx);
        return true;
    }

    FURI_LOG_E(RADIO_TAG, "Tx start failed: %d", status);
    radio_frontend_set_tx(false);
    instance->stats.tx_errors++;

    uint32_t tx_id = item->tx_id;
    radio_service_tx_queue_pop(instance);
    radio_service_publish_tx(instance, tx_id, 0, status);
    return false;
}

void radio_service_tx_done(RadioService* instance) {
    radio_frontend_set_tx(false);

    RadioTxItem* item = radio_service_tx_queue_front(instance);
    uint32_t tx_id = (item != NULL) ? item->tx_id : 0;
    uint32_t airtime_us = radio_service_tx_airtime_us(item);
    size_t len = (item != NULL) ? item->len : 0;

    radio_service_tx_queue_pop(instance);

    instance->stats.tx_packets++;
    instance->stats.tx_bytes += len;

    radio_service_publish_tx(instance, tx_id, airtime_us, Sx1262StatusOk);

    if(instance->fhss_running) {
        /* the next packet leaves in the next slot, on the channel the hop
         * counter picked */
        radio_fhss_on_tx_done(instance);
        instance->tx_active = false;
        radio_service_set_state(instance, instance->rx_enabled ? RadioStateRx : RadioStateIdle);
        return;
    }

    radio_service_start_next_tx(instance);
}

static void radio_service_rx_timeout(RadioService* instance) {
    if(instance->fhss_running) {
        /* one slot without a packet: the hop engine decides what to do */
        radio_fhss_on_rx_timeout(instance);
        return;
    }

    /* reception timed out: the radio leaves Rx on its own, the host has to
     * call RxStart again to continue listening */
    instance->stats.rx_timeouts++;
    instance->rx_enabled = false;
    radio_service_set_state(instance, RadioStateIdle);
    /* the chip left Rx on its own: put it in standby so the front-end follows */
    sx1262_standby(instance->radio);
}

void radio_service_radio_timeout(RadioService* instance) {
    if(instance->state != RadioStateTx) {
        radio_service_rx_timeout(instance);
        return;
    }

    radio_frontend_set_tx(false);

    RadioTxItem* item = radio_service_tx_queue_front(instance);
    uint32_t tx_id = (item != NULL) ? item->tx_id : 0;
    uint32_t airtime_us = radio_service_tx_airtime_us(item);

    radio_service_tx_queue_pop(instance);
    instance->stats.tx_errors++;

    radio_service_publish_tx(instance, tx_id, airtime_us, Sx1262StatusTimeout);
    radio_service_start_next_tx(instance);
}

/**
 * @file rpc.c
 * @brief RPC service: USB CDC transport, framing, event forwarding
 *
 * The host talks to the device over the RPC CDC interface using length
 * prefixed COBS frames that carry protobuf messages. Request handling lives in
 * rpc_handlers.c, protobuf conversion in rpc_codec.c.
 */
#include "rpc_i.h"

#include <furi_hal.h>
#include <furi_hal_usb_cdc.h>

#include <pb_encode.h>
#include <pb_decode.h>

#include "tusb.h"

/* ---------------------------------------------------------------- */
/* Frame transport                                                  */
/* ---------------------------------------------------------------- */

void rpc_send_frame(RpcService* instance, const flipperone_radio_modem_Frame* frame) {
    if(!instance->connected) {
        return;
    }

    uint8_t payload[RPC_FRAMING_MAX_PAYLOAD];
    pb_ostream_t stream = pb_ostream_from_buffer(payload, sizeof(payload));
    if(!pb_encode(&stream, flipperone_radio_modem_Frame_fields, frame)) {
        FURI_LOG_E(RPC_TAG, "Encode failed: %s", PB_GET_ERROR(&stream));
        return;
    }

    uint8_t encoded[RPC_FRAMING_ENCODED_MAX];
    size_t encoded_len = rpc_framing_encode(payload, stream.bytes_written, encoded, sizeof(encoded));
    if(encoded_len == 0) {
        FURI_LOG_E(RPC_TAG, "Framing failed");
        return;
    }

    furi_hal_cdc_send(RPC_IF_NUM, encoded, (uint16_t)encoded_len);
}

static void rpc_frame_received(const uint8_t* payload, size_t len, void* context) {
    RpcService* instance = context;

    flipperone_radio_modem_Frame frame = flipperone_radio_modem_Frame_init_default;
    pb_istream_t stream = pb_istream_from_buffer(payload, len);
    if(!pb_decode(&stream, flipperone_radio_modem_Frame_fields, &frame)) {
        FURI_LOG_W(RPC_TAG, "Decode failed: %s", PB_GET_ERROR(&stream));
        return;
    }

    if(frame.which_frame == flipperone_radio_modem_Frame_request_tag) {
        rpc_handle_request(instance, &frame.frame.request);
    }
}

/* ---------------------------------------------------------------- */
/* Radio events                                                     */
/* ---------------------------------------------------------------- */

static void rpc_radio_event_callback(const void* message, void* context) {
    RpcService* instance = context;

    if(furi_message_queue_put(instance->event_queue, message, 0) != FuriStatusOk) {
        instance->dropped_events++;
    }
}

static void rpc_rx_packet_to_proto(const RadioEvent* event, flipperone_radio_modem_Frame* frame) {
    flipperone_radio_modem_RxPacket* rx = &frame->frame.event.event.rx_packet;

    frame->frame.event.which_event = flipperone_radio_modem_Event_rx_packet_tag;
    rx->data.size = (pb_size_t)event->rx.length;
    memcpy(rx->data.bytes, event->rx.data, event->rx.length);
    rx->rssi = event->rx.rssi;
    rx->snr = event->rx.snr;
    rx->frequency_error = event->rx.frequency_error;
    rx->timestamp = event->timestamp_ms;
    rx->crc_ok = event->rx.crc_ok;
    rx->sequence = event->rx.sequence;
    rx->channel = event->rx.channel;
    rx->frequency = event->rx.frequency;
}

static void rpc_tx_done_to_proto(const RadioEvent* event, flipperone_radio_modem_Frame* frame) {
    flipperone_radio_modem_TxDone* tx = &frame->frame.event.event.tx_done;

    frame->frame.event.which_event = flipperone_radio_modem_Event_tx_done_tag;
    tx->tx_id = event->tx.tx_id;
    tx->timestamp = event->timestamp_ms;
    tx->airtime = event->tx.airtime_us;
    tx->status = rpc_status_from_sx1262(event->tx.status);
    tx->queue_depth = event->tx.queue_depth;
}

static void rpc_radio_event_received(FuriEventLoopObject* object, void* context) {
    RpcService* instance = context;
    RadioEvent event;

    if(furi_message_queue_get(object, &event, 0) != FuriStatusOk) {
        return;
    }

    flipperone_radio_modem_Frame frame = flipperone_radio_modem_Frame_init_default;
    frame.which_frame = flipperone_radio_modem_Frame_event_tag;

    if(event.type == RadioEventPacketReceived) {
        rpc_rx_packet_to_proto(&event, &frame);
    } else {
        rpc_tx_done_to_proto(&event, &frame);
    }

    rpc_send_frame(instance, &frame);
}

/* ---------------------------------------------------------------- */
/* CDC events                                                       */
/* ---------------------------------------------------------------- */

static void rpc_signal_event(RpcService* instance, RpcEventFlag event) {
    uint32_t ret = furi_event_flag_set(instance->event_flag, event);
    if((ret & FuriFlagError)) {
        FURI_LOG_E(RPC_TAG, "Failed to set event flag, error code: 0x%08lX", ret);
    }
}

static void rpc_cdc_tx_done(void* context) {
    rpc_signal_event(context, RpcEventTxDone);
}

static void rpc_cdc_rx(void* context) {
    rpc_signal_event(context, RpcEventRx);
}

static void rpc_cdc_state_callback(void* context, uint8_t state) {
    if(state != 0) {
        rpc_signal_event(context, RpcEventConnected);
    } else {
        rpc_signal_event(context, RpcEventDisconnected);
    }
}

static CdcCallbacks rpc_cdc_cb = {
    rpc_cdc_tx_done,
    rpc_cdc_rx,
    rpc_cdc_state_callback,
    NULL,
    NULL,
};

static void rpc_handle_cdc_rx(RpcService* instance) {
    uint8_t buffer[RPC_CDC_PKT_LEN];
    int32_t length = furi_hal_cdc_receive(RPC_IF_NUM, buffer, sizeof(buffer));

    while(length > 0) {
        rpc_framing_parser_feed(&instance->parser, buffer, (size_t)length, rpc_frame_received, instance);
        length = furi_hal_cdc_receive(RPC_IF_NUM, buffer, sizeof(buffer));
    }
}

static void rpc_handle_connection(RpcService* instance, bool connected) {
    if(instance->connected == connected) {
        return;
    }

    FURI_LOG_D(RPC_TAG, connected ? "Connected" : "Disconnected");
    instance->connected = connected;
    rpc_framing_parser_init(&instance->parser);
}

static void rpc_event_happened(FuriEventLoopObject* object, void* context) {
    RpcService* instance = context;

    uint32_t event = furi_event_flag_clear(object, RpcEventAll);
    if(event & FuriFlagError) {
        FURI_LOG_E(RPC_TAG, "Error while waiting for event flag, error code: 0x%08lX", event);
        return;
    }

    if(event & RpcEventRx) {
        rpc_handle_cdc_rx(instance);
    }
    if(event & RpcEventDisconnected) {
        rpc_handle_connection(instance, false);
    }
    if(event & RpcEventConnected) {
        rpc_handle_connection(instance, true);
    }
}

/* ---------------------------------------------------------------- */
/* Service                                                          */
/* ---------------------------------------------------------------- */

static RpcService* rpc_service_alloc(void) {
    RpcService* instance = malloc(sizeof(RpcService));
    furi_check(instance);
    memset(instance, 0, sizeof(RpcService));

    instance->event_loop = furi_event_loop_alloc();

    instance->event_queue = furi_message_queue_alloc(RPC_EVENT_QUEUE_LEN, sizeof(RadioEvent));
    furi_event_loop_subscribe_message_queue(
        instance->event_loop, instance->event_queue, FuriEventLoopEventIn, rpc_radio_event_received, instance);

    instance->event_flag = furi_event_flag_alloc();
    furi_event_loop_subscribe_event_flag(
        instance->event_loop,
        instance->event_flag,
        FuriEventLoopEventIn | FuriEventLoopEventFlagEdge,
        rpc_event_happened,
        instance);

    instance->stats_timer = furi_event_loop_timer_alloc(
        instance->event_loop, rpc_stats_timer_callback, FuriEventLoopTimerTypePeriodic, instance);
    rpc_stats_period_apply(instance, RPC_STATS_PERIOD_DEFAULT_MS);

    rpc_framing_parser_init(&instance->parser);

    return instance;
}

int32_t rpc_srv(void* context) {
    UNUSED(context);

    RpcService* instance = rpc_service_alloc();

    /* the radio service must be up before events can be forwarded */
    instance->radio = furi_record_open(RECORD_RADIO);
    instance->radio_subscription = furi_pubsub_subscribe(
        radio_service_get_event_pubsub(instance->radio), rpc_radio_event_callback, instance);

    furi_hal_usb_cdc_init();
    furi_hal_cdc_set_callbacks(RPC_IF_NUM, &rpc_cdc_cb, instance);

    furi_record_create(RECORD_RPC, instance);
    furi_event_loop_run(instance->event_loop);

    furi_crash("RPC service thread exited unexpectedly");
}

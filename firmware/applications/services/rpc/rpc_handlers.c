/**
 * @file rpc_handlers.c
 * @brief Request handlers and the periodic statistics push
 */
#include "rpc_i.h"

#include <board_config.h>
#include <version/version.h>
#include <mesh_backend/mesh_backend.h>

#include <pb_decode.h>
#include <pb_encode.h>

#include "pico/bootrom.h"
#include "pico/unique_id.h"
#include "tusb.h"

#include <stdio.h>
#include <string.h>

/* ---------------------------------------------------------------- */
/* Statistics push                                                  */
/* ---------------------------------------------------------------- */

void rpc_stats_period_apply(RpcService* instance, uint32_t period_ms) {
    instance->stats_period_ms = period_ms;

    if(period_ms == 0) {
        furi_event_loop_timer_stop(instance->stats_timer);
    } else {
        furi_event_loop_timer_start(instance->stats_timer, period_ms);
    }
}

void rpc_stats_timer_callback(void* context) {
    RpcService* instance = context;

    /* no direct radio activity while a mesh protocol owns the modem */
    if(mesh_backend_is_active()) {
        return;
    }

    /* a periodic push must never block the service: skip it when the host is
     * not connected or the CDC pipe has no room (see furi_hal_cdc_send) */
    if(!instance->connected || !tud_cdc_n_connected(RPC_IF_NUM) ||
       (tud_cdc_n_write_available(RPC_IF_NUM) < RPC_STATS_MIN_TX_SPACE)) {
        return;
    }

    RadioStats stats;
    radio_service_get_stats(instance->radio, &stats);

    flipperone_radio_modem_Frame frame = flipperone_radio_modem_Frame_init_default;
    frame.which_frame = flipperone_radio_modem_Frame_event_tag;
    frame.frame.event.which_event = flipperone_radio_modem_Event_stats_tag;
    rpc_stats_to_proto(&stats, &frame.frame.event.event.stats);

    rpc_send_frame(instance, &frame);
}

/* ---------------------------------------------------------------- */
/* Individual handlers                                              */
/* ---------------------------------------------------------------- */

static void rpc_handle_ping(const flipperone_radio_modem_Request* request, flipperone_radio_modem_Response* response) {
    const flipperone_radio_modem_PingRequest* ping = &request->request.ping;

    response->which_response = flipperone_radio_modem_Response_ping_tag;
    response->response.ping.payload.size = ping->payload.size;
    memcpy(response->response.ping.payload.bytes, ping->payload.bytes, ping->payload.size);
}

static void rpc_handle_device_info(flipperone_radio_modem_Response* response) {
    response->which_response = flipperone_radio_modem_Response_device_info_tag;
    flipperone_radio_modem_DeviceInfo* info = &response->response.device_info;

    const Version* version = version_get();
    info->protocol_version = RPC_PROTOCOL_VERSION;
    snprintf(info->firmware_version, sizeof(info->firmware_version), "%s", version_get_version(version));
    snprintf(info->git_hash, sizeof(info->git_hash), "%s", version_get_githash(version));
    info->target = version_get_target(version);

    pico_unique_board_id_t uid;
    pico_get_unique_board_id(&uid);
    memcpy(info->uid.bytes, uid.id, 8);
    info->uid.size = 8;

    info->max_payload = SX1262_MAX_PAYLOAD;
    info->capabilities = RPC_CAPABILITY_LORA | RPC_CAPABILITY_FSK | RPC_CAPABILITY_TCXO |
                         RPC_CAPABILITY_RAW_REGISTER | RPC_CAPABILITY_STATS;
    info->uptime = furi_get_tick();

    /* what this board may transmit on; the radio service refuses anything else */
    info->freq_min_hz = BOARD_RADIO_FREQ_MIN_HZ;
    info->freq_max_hz = BOARD_RADIO_FREQ_MAX_HZ;
    info->power_min_dbm = BOARD_RADIO_POWER_MIN_DBM;
    info->power_max_dbm = BOARD_RADIO_POWER_MAX_DBM;
}

static void rpc_handle_get_config(RpcService* instance, flipperone_radio_modem_Response* response) {
    response->which_response = flipperone_radio_modem_Response_radio_config_tag;
    response->response.radio_config.has_config = true;

    Sx1262Config config;
    Sx1262Status status = radio_service_get_config(instance->radio, &config);
    response->status = rpc_status_from_sx1262(status);
    if(status == Sx1262StatusOk) {
        rpc_config_to_proto(&config, &response->response.radio_config.config);

        FhssConfig fhss;
        radio_service_fhss_get_config(instance->radio, &fhss);
        rpc_fhss_to_proto(&fhss, &response->response.radio_config.config);
    }
}

static void rpc_handle_set_config(
    RpcService* instance,
    const flipperone_radio_modem_Request* request,
    flipperone_radio_modem_Response* response) {
    if(!request->request.set_radio_config.has_config) {
        response->status = flipperone_radio_modem_Status_STATUS_INVALID_PARAMETER;
        return;
    }

    Sx1262Config config;
    rpc_config_from_proto(&request->request.set_radio_config.config, &config);

    /* validate the hop schedule before anything is applied, so a bad grid
     * cannot leave the radio configured but hopping refused */
    FhssConfig fhss;
    rpc_fhss_from_proto(&request->request.set_radio_config.config, &fhss);
    if(!fhss_config_validate(&fhss)) {
        response->status = flipperone_radio_modem_Status_STATUS_INVALID_PARAMETER;
        snprintf(
            response->error,
            sizeof(response->error),
            "invalid hop schedule: channels %u..%u, freq_min < freq_max, hop_packets %u..%u",
            (unsigned)FHSS_CHANNELS_MIN,
            (unsigned)FHSS_CHANNELS_MAX,
            (unsigned)FHSS_HOP_PACKETS_MIN,
            (unsigned)FHSS_HOP_PACKETS_MAX);
        return;
    }

    Sx1262Status status = radio_service_configure(instance->radio, &config);
    if(status == Sx1262StatusOk) {
        /* configure stops all radio activity, so hopping starts on the next
         * RxStart or Send */
        status = radio_service_fhss_configure(instance->radio, &fhss);
    }

    response->status = rpc_status_from_sx1262(status);
    if(status != Sx1262StatusOk) {
        snprintf(response->error, sizeof(response->error), "invalid radio configuration");
    }
}

static void rpc_handle_send(
    RpcService* instance,
    const flipperone_radio_modem_Request* request,
    flipperone_radio_modem_Response* response) {
    const flipperone_radio_modem_SendRequest* send = &request->request.send;

    uint32_t queue_depth = 0;
    Sx1262Status status = radio_service_send(
        instance->radio, send->data.bytes, send->data.size, send->tx_id, send->timeout, &queue_depth);

    response->status = rpc_status_from_sx1262(status);
    if(status == Sx1262StatusOk) {
        response->which_response = flipperone_radio_modem_Response_send_tag;
        response->response.send.queue_depth = queue_depth;
    }
}

static void rpc_handle_get_stats(RpcService* instance, flipperone_radio_modem_Response* response) {
    response->which_response = flipperone_radio_modem_Response_stats_tag;

    RadioStats stats;
    radio_service_get_stats(instance->radio, &stats);
    rpc_stats_to_proto(&stats, &response->response.stats);
}

static void rpc_handle_register_read(
    RpcService* instance,
    const flipperone_radio_modem_Request* request,
    flipperone_radio_modem_Response* response) {
    const flipperone_radio_modem_RegisterReadRequest* read = &request->request.register_read;

    if(read->length == 0 || read->length > sizeof(response->response.register_read.data.bytes)) {
        response->status = flipperone_radio_modem_Status_STATUS_INVALID_PARAMETER;
        return;
    }

    uint8_t buffer[256];
    Sx1262Status status =
        radio_service_register_read(instance->radio, (uint16_t)read->address, buffer, read->length);

    response->status = rpc_status_from_sx1262(status);
    if(status == Sx1262StatusOk) {
        response->which_response = flipperone_radio_modem_Response_register_read_tag;
        response->response.register_read.data.size = (pb_size_t)read->length;
        memcpy(response->response.register_read.data.bytes, buffer, read->length);
    }
}

static void rpc_handle_register_write(
    RpcService* instance,
    const flipperone_radio_modem_Request* request,
    flipperone_radio_modem_Response* response) {
    const flipperone_radio_modem_RegisterWriteRequest* write = &request->request.register_write;

    Sx1262Status status = radio_service_register_write(
        instance->radio, (uint16_t)write->address, write->data.bytes, write->data.size);
    response->status = rpc_status_from_sx1262(status);
}

static void rpc_handle_set_stats_period(
    RpcService* instance,
    const flipperone_radio_modem_Request* request,
    flipperone_radio_modem_Response* response) {
    uint32_t period_ms = request->request.set_stats_period.period_ms;

    if(period_ms > RPC_STATS_PERIOD_MAX_MS) {
        response->status = flipperone_radio_modem_Status_STATUS_INVALID_PARAMETER;
        snprintf(
            response->error,
            sizeof(response->error),
            "period must be 0..%u ms",
            (unsigned int)RPC_STATS_PERIOD_MAX_MS);
        return;
    }

    rpc_stats_period_apply(instance, period_ms);
    response->which_response = flipperone_radio_modem_Response_stats_period_tag;
    response->response.stats_period.period_ms = instance->stats_period_ms;
}

/* ---------------------------------------------------------------- */
/* Dispatch                                                         */
/* ---------------------------------------------------------------- */

static void rpc_handle_command(
    RpcService* instance,
    const flipperone_radio_modem_Request* request,
    flipperone_radio_modem_Response* response) {
    if(mesh_backend_is_active()) {
        switch(request->which_request) {
        case flipperone_radio_modem_Request_ping_tag:
        case flipperone_radio_modem_Request_get_device_info_tag:
        case flipperone_radio_modem_Request_set_stats_period_tag:
        case flipperone_radio_modem_Request_bootloader_tag:
            break;
        default:
            response->status = flipperone_radio_modem_Status_STATUS_BUSY;
            snprintf(
                response->error,
                sizeof(response->error),
                "A mesh protocol is active; disable it from the CLI first");
            return;
        }
    }

    switch(request->which_request) {
    case flipperone_radio_modem_Request_ping_tag:
        rpc_handle_ping(request, response);
        break;

    case flipperone_radio_modem_Request_get_device_info_tag:
        rpc_handle_device_info(response);
        break;

    case flipperone_radio_modem_Request_get_radio_config_tag:
        rpc_handle_get_config(instance, response);
        break;

    case flipperone_radio_modem_Request_set_radio_config_tag:
        rpc_handle_set_config(instance, request, response);
        break;

    case flipperone_radio_modem_Request_send_tag:
        rpc_handle_send(instance, request, response);
        break;

    case flipperone_radio_modem_Request_rx_start_tag: {
        const flipperone_radio_modem_RxStartRequest* rx_start = &request->request.rx_start;
        response->status = rpc_status_from_sx1262(
            radio_service_rx_start(instance->radio, rx_start->timeout, rx_start->single));
    } break;

    case flipperone_radio_modem_Request_rx_stop_tag:
        response->status = rpc_status_from_sx1262(radio_service_rx_stop(instance->radio));
        break;

    case flipperone_radio_modem_Request_get_stats_tag:
        rpc_handle_get_stats(instance, response);
        break;

    case flipperone_radio_modem_Request_reset_stats_tag:
        radio_service_reset_stats(instance->radio);
        break;

    case flipperone_radio_modem_Request_register_read_tag:
        rpc_handle_register_read(instance, request, response);
        break;

    case flipperone_radio_modem_Request_register_write_tag:
        rpc_handle_register_write(instance, request, response);
        break;

    case flipperone_radio_modem_Request_reset_radio_tag:
        response->status = rpc_status_from_sx1262(radio_service_reset(instance->radio));
        break;

    case flipperone_radio_modem_Request_sleep_tag:
        response->status = rpc_status_from_sx1262(radio_service_sleep(instance->radio));
        break;

    case flipperone_radio_modem_Request_bootloader_tag:
        /* the reboot is performed after the response is sent */
        instance->reboot_bootloader = true;
        break;

    case flipperone_radio_modem_Request_set_stats_period_tag:
        rpc_handle_set_stats_period(instance, request, response);
        break;

    default:
        response->status = flipperone_radio_modem_Status_STATUS_UNSUPPORTED;
        break;
    }
}

void rpc_handle_request(RpcService* instance, const flipperone_radio_modem_Request* request) {
    flipperone_radio_modem_Frame frame = flipperone_radio_modem_Frame_init_default;
    flipperone_radio_modem_Response* response = &frame.frame.response;

    frame.which_frame = flipperone_radio_modem_Frame_response_tag;
    response->id = request->id;
    response->status = flipperone_radio_modem_Status_STATUS_OK;

    rpc_handle_command(instance, request, response);
    rpc_send_frame(instance, &frame);

    if(instance->reboot_bootloader) {
        furi_delay_ms(100);
        reset_usb_boot(0, 0);
    }
}

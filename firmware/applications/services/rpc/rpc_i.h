/**
 * @file rpc_internal.h
 * @brief Private interfaces of the RPC service modules
 */
#pragma once

#include "rpc.h"

#include <furi.h>
#include <framing/rpc_framing.h>
#include <radio/radio.h>
#include <radio_modem.pb.h>

#define RPC_TAG "RpcSrv"

#define RPC_IF_NUM                  (0U)
#define RPC_CDC_PKT_LEN             (64U)
#define RPC_EVENT_QUEUE_LEN         (16U)
#define RPC_PROTOCOL_VERSION        (1U)
#define RPC_STATS_PERIOD_DEFAULT_MS (1000U)
#define RPC_STATS_PERIOD_MAX_MS     (60000U)
#define RPC_STATS_MIN_TX_SPACE      (64U)

#define RPC_CAPABILITY_LORA         (1U << 0)
#define RPC_CAPABILITY_FSK          (1U << 1)
#define RPC_CAPABILITY_TCXO         (1U << 2)
#define RPC_CAPABILITY_RAW_REGISTER (1U << 3)
#define RPC_CAPABILITY_STATS        (1U << 4)

typedef enum {
    RpcEventConnected = (1 << 0),
    RpcEventDisconnected = (1 << 1),
    RpcEventTxDone = (1 << 2),
    RpcEventRx = (1 << 3),
    RpcEventAll = (RpcEventConnected | RpcEventDisconnected | RpcEventTxDone | RpcEventRx),
} RpcEventFlag;

struct RpcService {
    FuriEventLoop* event_loop;
    FuriMessageQueue* event_queue; // radio events to forward
    FuriEventFlag* event_flag; // CDC events

    FuriPubSubSubscription* radio_subscription;
    RadioService* radio;

    RpcFramingParser parser;
    bool connected;
    bool reboot_bootloader;
    uint32_t dropped_events;

    FuriEventLoopTimer* stats_timer;
    uint32_t stats_period_ms;
};

/* --- rpc.c ---------------------------------------------------------------- */

/** Encode and queue a frame for the host */
void rpc_send_frame(RpcService* instance, const flipperone_radio_modem_Frame* frame);

/* --- rpc_codec.c ---------------------------------------------------------- */

void rpc_config_from_proto(const flipperone_radio_modem_RadioConfig* src, Sx1262Config* dst);
void rpc_config_to_proto(const Sx1262Config* src, flipperone_radio_modem_RadioConfig* dst);
void rpc_fhss_from_proto(const flipperone_radio_modem_RadioConfig* src, FhssConfig* dst);
void rpc_fhss_to_proto(const FhssConfig* src, flipperone_radio_modem_RadioConfig* dst);
flipperone_radio_modem_Status rpc_status_from_sx1262(Sx1262Status status);
void rpc_stats_to_proto(const RadioStats* src, flipperone_radio_modem_RadioStats* dst);

/* --- rpc_handlers.c ------------------------------------------------------- */

/** Execute one decoded request and send the response */
void rpc_handle_request(RpcService* instance, const flipperone_radio_modem_Request* request);

/** (Re)arm the periodic statistics push */
void rpc_stats_period_apply(RpcService* instance, uint32_t period_ms);

/** Timer callback of the periodic statistics push */
void rpc_stats_timer_callback(void* context);

#ifdef __cplusplus
}
#endif

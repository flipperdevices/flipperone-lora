/**
 * @file radio_internal.h
 * @brief Private interfaces shared by the radio service modules
 */
#pragma once

#include "radio.h"
#include "radio_bus.h"
#include "radio_frontend.h"

#include <furi.h>
#include <api_lock.h>
#include <sx1262/sx1262_regs.h>

#define RADIO_TAG            "RadioService"
#define RADIO_CMD_QUEUE_LEN  (8U)
#define RADIO_EVENT_FLAG_IRQ (1U << 0)
/** a packet boundary was crossed, hop now (receiver driven) */
#define RADIO_EVENT_FLAG_HOP (1U << 1)
/** hop timer tick (transmitter pacing, receiver sweep and watchdog) */
#define RADIO_EVENT_FLAG_SLOT (1U << 2)

/** Background noise floor: how many idle samples one measurement averages */
#define RADIO_NOISE_SAMPLES   (32U)
/** How often an idle receiver is sampled */
#define RADIO_NOISE_PERIOD_MS (50U)
/** How long a full window takes to collect, in milliseconds */
#define RADIO_NOISE_WINDOW_MS (RADIO_NOISE_SAMPLES * RADIO_NOISE_PERIOD_MS)
/** The lowest floor the average may reach */
#define RADIO_NOISE_MIN_DBM   (-120)
/** How long a measurement started from the CLI may listen before it gives up */
#define RADIO_NOISE_PROBE_MS  (4000U)

/** Interrupt flags that belong to a received packet.
 *
 * They are acknowledged only after the packet and its status have been read,
 * otherwise the chip drops RSSI/SNR, and the buffer still holds the previous
 * frame when the CRC check failed.
 */
#define RADIO_RX_IRQ_FLAGS (SX1262_IRQ_RX_DONE | SX1262_IRQ_CRC_ERROR | SX1262_IRQ_HEADER_ERROR)

typedef enum {
    RadioCommandTypeConfigure,
    RadioCommandTypeGetConfig,
    RadioCommandTypeSend,
    RadioCommandTypeRxStart,
    RadioCommandTypeRxStop,
    RadioCommandTypeReset,
    RadioCommandTypeSleep,
    RadioCommandTypeRegisterRead,
    RadioCommandTypeRegisterWrite,
    RadioCommandTypeGetStats,
    RadioCommandTypeResetStats,
    RadioCommandTypeTestStart,
    RadioCommandTypeTestStop,
    RadioCommandTypeFhssConfigure,
    RadioCommandTypeFhssGetConfig,
    RadioCommandTypeNoiseCalibrate,
    RadioCommandTypeExternalEnter,
    RadioCommandTypeExternalExit,
} RadioCommandType;

typedef struct {
    RadioCommandType type;
    FuriApiLock api_lock;
    Sx1262Status status;

    union {
        Sx1262Config config;
        struct {
            uint8_t data[SX1262_MAX_PAYLOAD];
            size_t len;
            uint32_t tx_id;
            uint32_t timeout_ms;
            uint32_t queue_depth;
        } send;
        struct {
            uint32_t timeout_ms;
            bool single;
        } rx_start;
        struct {
            uint16_t address;
            uint8_t data[SX1262_MAX_PAYLOAD];
            size_t len;
        } reg;
        struct {
            bool preamble;
        } test;
        struct {
            RadioServiceDio1Hook hook;
            void* context;
        } external;
        FhssConfig fhss;
        RadioStats stats;
    };
} RadioCommand;

typedef struct {
    bool queued;
    uint8_t data[SX1262_MAX_PAYLOAD];
    size_t len;
    uint32_t tx_id;
    uint32_t timeout_ms;
    uint32_t timestamp_ms;
} RadioTxItem;

/**
 * One level measurement.
 *
 * The receiver is sampled while it listens; every sample counts, so the mean of
 * a full window is whatever the channel carries - background on a quiet one, the
 * carrier when something is transmitting on it.
 */
typedef struct {
    int16_t floor_dbm; /**< the last completed average, 0 until there is one */
    int32_t sum;
    uint16_t count;
} RadioNoise;

struct RadioService {
    FuriEventLoop* event_loop;
    FuriMessageQueue* cmd_queue;
    FuriEventFlag* irq_flag;
    FuriPubSub* pubsub;

    Sx1262* radio;
    Sx1262Config config;

    RadioTxItem tx_queue[RADIO_TX_QUEUE_LEN];
    uint8_t tx_head;
    uint8_t tx_tail;
    uint8_t tx_count;
    bool tx_active;

    RadioState state;
    bool rx_enabled;
    bool rx_single;
    uint32_t rx_timeout_ms;
    uint32_t rx_sequence;
    bool test_mode;

    /* FHSS engine, see radio_fhss.c */
    FhssConfig fhss_config;
    uint8_t fhss_sequence[FHSS_SEQUENCE_LEN];
    uint16_t fhss_length;
    uint16_t fhss_index;
    uint16_t fhss_misses;
    uint32_t fhss_hops;
    uint32_t fhss_frequency;
    uint8_t fhss_channel;
    bool fhss_locked;
    bool fhss_running;
    uint8_t fhss_hunt_phase;
    uint16_t fhss_hunt_count;
    uint8_t fhss_packet_count;
    uint16_t fhss_quiet_slots;
    uint32_t fhss_slot_ms;
    uint32_t fhss_timer_period_ms;
    FuriTimer* fhss_timer;
    FuriEventFlag* hop_flag;

    /* Background noise floor, see radio_noise.c */
    RadioNoise noise;
    FuriTimer* noise_timer;
    FuriEventFlag* noise_flag;
    /** A measurement put the receiver on air for itself and must put it back */
    bool noise_probe;
    uint32_t noise_probe_deadline_ms;

    RadioStats stats;

    /* External protocol owns the chip and the front-end while enabled */
    bool external_mode;
    RadioServiceDio1Hook dio1_hook;
    void* dio1_hook_context;
};

/* --- radio.c -------------------------------------------------------------- */

/** Publish an event from the radio thread */
void radio_service_publish(RadioService* instance, RadioEvent* event);

/** Drop queue and reception state, used by configure/reset/sleep/test */
void radio_service_clear_activity(RadioService* instance);

/* --- radio_config.c ------------------------------------------------------- */

/**
 * Stamp the board level hardware options (TCXO, regulator, DIO2 TX enable, PA)
 * onto a configuration. They are fixed by the board design and not controlled
 * through the host protocol.
 */
void radio_service_apply_board_config(Sx1262Config* config);

/**
 * Whether a configuration is inside the board's frequency and power ranges;
 * the driver validates against the wider chip limits.
 */
bool radio_service_config_within_board_limits(const Sx1262Config* config);

/**
 * Host configuration -> chip configuration: board options stamped on, power
 * mapped through BOARD_RADIO_FE_GAIN_DB. `requested` is left untouched.
 */
void radio_service_config_to_chip(const Sx1262Config* requested, Sx1262Config* chip);

/* --- radio_tx.c ----------------------------------------------------------- */

bool radio_service_tx_queue_push(RadioService* instance, const RadioCommand* command);
RadioTxItem* radio_service_tx_queue_front(RadioService* instance);
void radio_service_tx_queue_pop(RadioService* instance);

/** Start the next queued packet or return the radio to reception */
void radio_service_start_next_tx(RadioService* instance);

/** Start the front packet of the queue, returns true when it is on air */
bool radio_service_tx_start_front(RadioService* instance);

/** Handle TxDone: report the packet, then continue with the queue */
void radio_service_tx_done(RadioService* instance);

/** Handle a timeout interrupt (Tx or Rx) */
void radio_service_radio_timeout(RadioService* instance);

/* --- radio_rx.c ----------------------------------------------------------- */

/** Enter reception with the current timeout settings */
Sx1262Status radio_service_start_rx(RadioService* instance);

/** Read the received packet, update counters and publish it */
void radio_service_rx_event(RadioService* instance, uint16_t irq);

/* --- radio_fhss.c --------------------------------------------------------- */

/** Allocate the hop timer, called once from the service allocator */
void radio_fhss_init(RadioService* instance);

/** Validate a configuration, rebuild the sequence, stop a running engine */
Sx1262Status radio_fhss_configure(RadioService* instance, const FhssConfig* config);

/** Arm the hop timer and serve the first slot (Tx if queued, else Rx) */
void radio_fhss_start(RadioService* instance);

/** Disarm the hop timer, the current channel and state stay as they are */
void radio_fhss_stop(RadioService* instance);

/** Serve one slot: hop, retune and start Tx or Rx, called from the event loop */
void radio_fhss_slot(RadioService* instance);

/** A packet was received: lock the sequence on the sync channel */
void radio_fhss_on_rx_packet(RadioService* instance, size_t payload_len);

/** A packet was transmitted: count it towards the next hop */
void radio_fhss_on_tx_done(RadioService* instance);

/** A packet boundary (reception) is done: schedule the hop of the receiver */
void radio_fhss_on_packet_boundary(RadioService* instance);

/** Execute the deferred hop of a received packet */
void radio_fhss_packet_hop(RadioService* instance);

/** The slot expired without a packet: count a miss, drop the lock when lost */
void radio_fhss_on_rx_timeout(RadioService* instance);

/* --- radio_noise.c -------------------------------------------------------- */

/** Allocate the sampling timer, called once from the service allocator */
void radio_noise_init(RadioService* instance);

/** Empty the window, keeping the current floor as the filter's base */
void radio_noise_restart(RadioNoise* noise);

/**
 * File one idle sample, returning true when it completed the window and the
 * floor was updated. Pure, so the averaging is tested without a radio.
 */
bool radio_noise_add(RadioNoise* noise, int16_t dbm);

#ifdef __cplusplus
}
#endif

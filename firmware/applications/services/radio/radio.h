/**
 * @file radio.h
 * @brief Radio service: owns the SX1262, executes commands, publishes events
 */
#pragma once

#include <furi.h>
#include <fhss/fhss.h>
#include <sx1262/sx1262.h>

#ifdef __cplusplus
extern "C" {
#endif

#define RECORD_RADIO "radio"

#define RADIO_TX_QUEUE_LEN (8U)
#define RADIO_TX_DEFAULT_TIMEOUT_MS (10000U)

typedef struct RadioService RadioService;

typedef enum {
    RadioStateIdle,
    RadioStateRx,
    RadioStateTx,
} RadioState;

typedef enum {
    RadioEventPacketReceived,
    RadioEventPacketSent,
    /** The radio moved to another state, `state` says which one */
    RadioEventStateChanged,
} RadioEventType;

typedef struct {
    RadioEventType type;
    uint32_t timestamp_ms;
    union {
        struct {
            uint8_t data[SX1262_MAX_PAYLOAD];
            size_t length;
            float rssi;
            float snr;
            int32_t frequency_error;
            bool crc_ok;
            uint32_t sequence;
            uint8_t channel; /**< FHSS channel index, 0xFF when hopping is off */
            uint32_t frequency; /**< carrier the packet was received on, Hz */
        } rx;
        struct {
            uint32_t tx_id;
            uint32_t airtime_us;
            uint32_t queue_depth;
            Sx1262Status status;
        } tx;
        RadioState state;
    };
} RadioEvent;

typedef struct {
    RadioState state;
    uint32_t uptime_ms;
    uint32_t tx_packets;
    uint32_t tx_bytes;
    uint32_t tx_errors;
    uint32_t rx_packets;
    uint32_t rx_bytes;
    uint32_t rx_crc_errors;
    uint32_t rx_header_errors;
    uint32_t rx_timeouts;
    uint32_t rx_dropped;
    uint32_t tx_queue_drops;
    uint32_t tx_queue_depth;
    float rssi;
    float snr;
    int32_t frequency_error;
    int16_t noise_floor_dbm; /**< dBm, background averaged while idling; 0 until measured */
    uint32_t last_rx_timestamp;
    /* FHSS engine snapshot, all zero when hopping is off */
    uint16_t fhss_index; /**< position in the hop sequence */
    uint8_t fhss_channel; /**< channel index of the current slot */
    uint32_t fhss_frequency; /**< carrier of the current slot, Hz */
    uint32_t fhss_hops; /**< slots served since the engine started */
    bool fhss_locked; /**< receiver is aligned with the transmitter */
} RadioStats;

/** FHSS engine state, for the CLI and diagnostics */
typedef struct {
    bool running; /**< the hop timer is armed */
    bool locked; /**< receiver has found the transmitter, TX is always locked */
    uint16_t index; /**< position in the hop sequence */
    uint16_t sequence_length; /**< entries in the generated sequence */
    uint8_t channel; /**< channel index of the current slot */
    uint32_t frequency; /**< carrier of the current slot, Hz */
    uint32_t hops; /**< slots served since start */
    uint32_t slot_ms; /**< airtime of the current packet plus the turn-around */
} FhssState;

/** Service thread entry, spawned via FLIPPER_SERVICES */
int32_t radio_srv(void* context);

/** Get the radio event pubsub, events are published from the radio thread */
FuriPubSub* radio_service_get_event_pubsub(RadioService* instance);

/** Every state change goes through here: it publishes RadioEventStateChanged */
void radio_service_set_state(RadioService* instance, RadioState state);

/** Validate and apply the full radio configuration, returns Sx1262StatusOk on success */
Sx1262Status radio_service_configure(RadioService* instance, const Sx1262Config* config);

/** Get the active radio configuration */
Sx1262Status radio_service_get_config(RadioService* instance, Sx1262Config* config);

/**
 * Queue a payload for transmission, it is sent as soon as the radio is free.
 * @param tx_id       host defined id, echoed in RadioEventPacketSent
 * @param timeout_ms  Tx timeout, 0 = RADIO_TX_DEFAULT_TIMEOUT_MS
 * @param queue_depth queue fill level after the packet was queued
 */
Sx1262Status radio_service_send(
    RadioService* instance,
    const uint8_t* data,
    size_t len,
    uint32_t tx_id,
    uint32_t timeout_ms,
    uint32_t* queue_depth);

/** Start reception, packets are published as RadioEventPacketReceived */
Sx1262Status radio_service_rx_start(RadioService* instance, uint32_t timeout_ms, bool single);

/** Stop reception */
Sx1262Status radio_service_rx_stop(RadioService* instance);

/** Hardware reset and re-apply the active configuration */
Sx1262Status radio_service_reset(RadioService* instance);

/** Enter radio sleep mode */
Sx1262Status radio_service_sleep(RadioService* instance);

/**
 * Transmit an unmodulated carrier for RF tests (antenna, power, matching).
 * The transmission continues until radio_service_test_stop() or a reset;
 * Send and RxStart are refused while it runs.
 */
Sx1262Status radio_service_tx_test_wave(RadioService* instance);

/** Transmit an infinite preamble for RF tests, same lifetime as the CW test */
Sx1262Status radio_service_tx_test_preamble(RadioService* instance);

/** Stop a test transmission and return the radio to idle */
Sx1262Status radio_service_test_stop(RadioService* instance);

/** Raw register access */
Sx1262Status radio_service_register_read(RadioService* instance, uint16_t address, uint8_t* data, size_t len);
Sx1262Status radio_service_register_write(RadioService* instance, uint16_t address, const uint8_t* data, size_t len);

/** Get radio counters */
void radio_service_get_stats(RadioService* instance, RadioStats* stats);


/**
 * Start a fresh noise-floor measurement. The current floor stays in place as
 * the filter's base until the new window is complete.
 */
Sx1262Status radio_service_noise_calibrate(RadioService* instance);

/**
 * Apply the FHSS configuration: validates it, rebuilds the hop sequence and
 * stops a running hop engine. With hopping enabled the radio is driven by the
 * hop timer from the next RxStart or Send on, one packet per slot.
 */
Sx1262Status radio_service_fhss_configure(RadioService* instance, const FhssConfig* config);

/** Get the active FHSS configuration */
void radio_service_fhss_get_config(RadioService* instance, FhssConfig* config);

/** Get the FHSS engine state (slot index, channel, lock) */
void radio_service_fhss_get_state(RadioService* instance, FhssState* state);

/** Reset radio counters */
void radio_service_reset_stats(RadioService* instance);

/** Get the default radio configuration for the given modulation (LoRa: SF9/BW125k, 868.3 MHz) */
void radio_service_get_default_config(Sx1262Config* config, Sx1262Modulation modulation);

/**
 * External protocol ownership: while a mesh protocol is enabled the radio
 * service stops touching the chip and rejects every direct host request with
 * Sx1262StatusBusy.  The DIO1 edge is forwarded to the supplied hook; the SPI
 * bus, reset/BUSY/DIO1 lines and front-end pins are driven through the mesh
 * backend IPC handlers instead.
 */
typedef void (*RadioServiceDio1Hook)(void* context);

Sx1262Status radio_service_external_enter(RadioService* instance, RadioServiceDio1Hook hook, void* context);
Sx1262Status radio_service_external_exit(RadioService* instance);
bool radio_service_is_external(RadioService* instance);

#ifdef __cplusplus
}
#endif

/**
 * @file radio_fhss.c
 * @brief Frequency hopping engine of the radio service
 *
 * Follows the ExpressLRS scheme: the hop order is a permutation of the channel
 * grid whose first entry is the sync channel, derived from a seed, so both ends
 * build the same sequence without exchanging it. The sequence is a single block
 * on purpose - it makes a channel identify its hop uniquely, which is what lets
 * the receiver follow the hops without a sync payload.
 *
 * Hopping is counted in packets (`hop_packets` packets per channel):
 *   transmitter - one packet per slot, where the slot is the packet airtime plus
 *                 a turn-around; after `hop_packets` packets it retunes and
 *                 continues on the next channel. An empty queue does not advance
 *                 the sequence.
 *   receiver    - counts received packets and hops by the same rule. Listening
 *                 is continuous between hops (the chip timeout is off), and each
 *                 packet re-anchors the position on the channel it arrived on,
 *                 so a lost packet costs one slot, not the link.
 *
 * Without a packet the receiver hunts: it waits on the sync channel for two
 * cycles (the transmitter passes there once per cycle), then sweeps the grid,
 * repeating until a packet arrives.
 *
 * A hop is one SetRfFrequency with the reference clock kept alive, about a
 * millisecond; the full configuration path costs 34 ms and is never used here.
 */
#include "radio_i.h"

#include <board_config.h>

/** Guard between two packets: the receiver has to be listening again before
 *  the transmitter starts, and a hop costs about a millisecond */
#define RADIO_FHSS_TURNAROUND_MS (2U)

/** Shortest slot, so a very short packet cannot make the timer spin */
#define RADIO_FHSS_SLOT_MIN_MS (2U)

/** Slots without a packet before a locked receiver starts hunting again */
#define RADIO_FHSS_LOSS_SLOTS(channels) ((uint16_t)(channels) * 4U)

/** Dwell of one sweep step, relative to the packet slot */
#define RADIO_FHSS_HUNT_DWELL_MIN_MS (2U)

/** Hunt phases: wait on the sync channel, then sweep the grid once */
typedef enum {
    RadioFhssHuntPark,
    RadioFhssHuntSweep,
} RadioFhssHuntPhase;

/* ---------------------------------------------------------------- */
/* Timer                                                            */
/* ---------------------------------------------------------------- */

/** Runs in the timer thread, so it only wakes the radio event loop */
static void radio_fhss_timer_callback(void* context) {
    RadioService* instance = context;
    furi_event_flag_set(instance->hop_flag, RADIO_EVENT_FLAG_SLOT);
}

void radio_fhss_init(RadioService* instance) {
    furi_check(instance);

    instance->hop_flag = furi_event_flag_alloc();
    furi_check(instance->hop_flag);

    instance->fhss_timer = furi_timer_alloc(radio_fhss_timer_callback, FuriTimerTypePeriodic, instance);
    furi_check(instance->fhss_timer);

    fhss_config_defaults(&instance->fhss_config);
    instance->fhss_channel = 0xFF;

    /* build the default sequence now, so the engine has a valid one before the
     * host ever touches the schedule */
    (void)radio_fhss_configure(instance, &instance->fhss_config);
}

/* ---------------------------------------------------------------- */
/* Slots                                                            */
/* ---------------------------------------------------------------- */

/** Restart the hop timer with a new period, a no-op when it already runs at it */
static void radio_fhss_set_timer(RadioService* instance, uint32_t period_ms) {
    if(instance->fhss_timer_period_ms == period_ms) {
        return;
    }

    instance->fhss_timer_period_ms = period_ms;
    if(instance->fhss_running) {
        furi_timer_start(instance->fhss_timer, furi_ms_to_ticks(period_ms));
    }
}

/** Slot length for a packet of this size: airtime plus the turn-around */
static uint32_t radio_fhss_slot_ms(const RadioService* instance, size_t payload_len) {
    uint32_t airtime_ms = (sx1262_airtime_us(&instance->config, payload_len) + 999U) / 1000U;
    if(airtime_ms == 0) {
        airtime_ms = 1;
    }

    uint32_t slot = airtime_ms + RADIO_FHSS_TURNAROUND_MS;
    return (slot < RADIO_FHSS_SLOT_MIN_MS) ? RADIO_FHSS_SLOT_MIN_MS : slot;
}

/** Follow the packet size that is actually on the air */
static void radio_fhss_update_slot(RadioService* instance, size_t payload_len) {
    instance->fhss_slot_ms = radio_fhss_slot_ms(instance, payload_len);
    radio_fhss_set_timer(instance, instance->fhss_slot_ms);
}

/** Retune to a channel, a no-op when the carrier is already there */
static bool radio_fhss_tune(RadioService* instance, uint8_t channel) {
    uint32_t frequency = fhss_channel_frequency(&instance->fhss_config, channel);
    if(frequency == 0) {
        return false;
    }

    if(frequency != instance->fhss_frequency) {
        Sx1262Status status = sx1262_set_frequency(instance->radio, frequency);
        if(status != Sx1262StatusOk) {
            FURI_LOG_E(RADIO_TAG, "FHSS retune to %lu Hz failed: %d", (unsigned long)frequency, status);
            return false;
        }
        instance->fhss_frequency = frequency;
        /* a hop can cross a band: the receive filters follow it */
        radio_frontend_set_frequency(frequency);
    }

    instance->fhss_channel = channel;
    return true;
}

/** Start the queue's front packet, or reception, on the current channel */
static void radio_fhss_serve_slot(RadioService* instance) {
    if(instance->tx_count > 0) {
        RadioTxItem* item = radio_service_tx_queue_front(instance);
        radio_fhss_update_slot(instance, (item != NULL) ? item->len : (size_t)16U);
        radio_service_tx_start_front(instance);
    } else if(instance->rx_enabled) {
        radio_service_start_rx(instance);
    } else {
        radio_service_set_state(instance, RadioStateIdle);
    }
}

/** Enter a slot: retune to that sequence entry and start Tx or Rx there */
static void radio_fhss_enter(RadioService* instance, uint16_t index) {
    instance->fhss_index = index;
    if(!radio_fhss_tune(instance, instance->fhss_sequence[index])) {
        return;
    }
    radio_fhss_serve_slot(instance);
}

/** One hop forward: next sequence index, retune, start Tx or Rx there */
static void radio_fhss_hop(RadioService* instance) {
    instance->fhss_hops++;
    radio_fhss_enter(instance, (uint16_t)((instance->fhss_index + 1U) % instance->fhss_length));
}

/** One hop forward without starting anything, used by the transmitter: the next
 *  packet leaves on the next slot and gives the receiver time to follow */
static void radio_fhss_retune_next(RadioService* instance) {
    instance->fhss_hops++;
    uint16_t index = (uint16_t)((instance->fhss_index + 1U) % instance->fhss_length);
    instance->fhss_index = index;
    radio_fhss_tune(instance, instance->fhss_sequence[index]);
}

/** Dwell of one sweep step: short enough to walk the grid quickly */
static uint32_t radio_fhss_hunt_dwell_ms(const RadioService* instance) {
    uint32_t dwell = instance->fhss_slot_ms / 2U;
    return (dwell < RADIO_FHSS_HUNT_DWELL_MIN_MS) ? RADIO_FHSS_HUNT_DWELL_MIN_MS : dwell;
}

/** Find the transmitter again: wait on the sync channel for two cycles (the
 *  transmitter returns there once per cycle), then sweep the whole grid once
 *  and repeat. */
static void radio_fhss_hunt(RadioService* instance) {
    const uint8_t channels = instance->fhss_config.channels;

    if(instance->fhss_hunt_phase == RadioFhssHuntPark) {
        instance->fhss_hunt_count++;
        if(instance->fhss_hunt_count > (uint16_t)(channels * 2U)) {
            /* two cycles without a packet: sweep instead of waiting longer */
            instance->fhss_hunt_phase = RadioFhssHuntSweep;
            instance->fhss_hunt_count = 0;
        } else {
            radio_fhss_set_timer(instance, instance->fhss_slot_ms);
            /* arm once, not on every slot: with continuous listening the chip
             * already hears the channel, and re-arming would keep punching
             * 1 ms holes into the very window the packet has to fit into */
            if(instance->fhss_index != 0 || instance->state != RadioStateRx) {
                radio_fhss_enter(instance, 0);
            }
            return;
        }
    }

    radio_fhss_set_timer(instance, radio_fhss_hunt_dwell_ms(instance));

    instance->fhss_hunt_count++;
    if(instance->fhss_hunt_count > channels) {
        instance->fhss_hunt_phase = RadioFhssHuntPark;
        instance->fhss_hunt_count = 0;
    }
    radio_fhss_hop(instance);
}

void radio_fhss_slot(RadioService* instance) {
    if(!instance->fhss_running || !instance->fhss_config.enabled) {
        return;
    }
    /* a packet in flight owns the PLL: skip the slot rather than retune under
     * it */
    if(instance->test_mode || instance->tx_active || instance->state == RadioStateTx) {
        return;
    }

    if(instance->rx_enabled) {
        if(!instance->fhss_locked) {
            radio_fhss_hunt(instance);
            return;
        }

        /* locked: the received packets drive the hop. Silence must not move
         * the receiver - the transmitter does not advance its sequence without
         * a packet either, so a quiet slot just means it had nothing to send
         * (the host did not feed the queue). Only a long silence means the
         * link is gone and the receiver has to hunt. */
        instance->fhss_misses++;

        if(instance->fhss_misses > RADIO_FHSS_LOSS_SLOTS(instance->fhss_config.channels)) {
            instance->fhss_locked = false;
            instance->fhss_misses = 0;
            instance->fhss_packet_count = 0;
            instance->fhss_hunt_phase = RadioFhssHuntPark;
            instance->fhss_hunt_count = 0;
            FURI_LOG_W(RADIO_TAG, "FHSS lock lost, hunting");
        }
        return;
    }

    /* transmitter: one packet per slot, on the channel the count picked */
    if(instance->tx_count == 0) {
        radio_service_set_state(instance, RadioStateIdle);
        return;
    }
    radio_fhss_serve_slot(instance);
}

/** A packet boundary was crossed: the receiver follows it */
void radio_fhss_on_packet_boundary(RadioService* instance) {
    if(!instance->fhss_running || instance->test_mode) {
        return;
    }
    /* deferred to the event loop: the DIO1 handler still has to acknowledge the
     * interrupt flags of the packet it just read */
    furi_event_flag_set(instance->hop_flag, RADIO_EVENT_FLAG_HOP);
}

/** The deferred hop of a received packet, runs in the radio event loop */
void radio_fhss_packet_hop(RadioService* instance) {
    if(!instance->fhss_running || !instance->fhss_config.enabled) {
        return;
    }
    if(instance->test_mode || instance->tx_active) {
        return;
    }
    if(instance->rx_enabled && !instance->fhss_locked) {
        /* still hunting: a corrupt packet must not move the receiver off the
         * channel it is trying to acquire on */
        return;
    }
    radio_fhss_hop(instance);
}

/* ---------------------------------------------------------------- */
/* Lifetime                                                         */
/* ---------------------------------------------------------------- */

Sx1262Status radio_fhss_configure(RadioService* instance, const FhssConfig* config) {
    furi_check(instance);
    if(config == NULL) {
        return Sx1262StatusInvalidParameter;
    }

    radio_fhss_stop(instance);

    /* a client that only sets the radio configuration leaves this block at its
     * defaults, which proto3 encodes as zeros */
    FhssConfig applied = *config;
    if(!applied.enabled && applied.channels == 0) {
        fhss_config_defaults(&applied);
    }

    if(!fhss_config_validate(&applied)) {
        return Sx1262StatusInvalidParameter;
    }
    /* the chip's range is wider than the board's: hop only where the board may transmit */
    if(applied.freq_min < BOARD_RADIO_FREQ_MIN_HZ || applied.freq_max > BOARD_RADIO_FREQ_MAX_HZ) {
        return Sx1262StatusInvalidParameter;
    }

    uint16_t length = fhss_sequence_build(&applied, instance->fhss_sequence, sizeof(instance->fhss_sequence));
    if(length == 0) {
        return Sx1262StatusInvalidParameter;
    }

    instance->fhss_config = applied;
    instance->fhss_length = length;
    instance->fhss_index = 0;
    instance->fhss_misses = 0;
    instance->fhss_packet_count = 0;
    instance->fhss_quiet_slots = 0;
    instance->fhss_hops = 0;
    instance->fhss_locked = false;
    instance->fhss_hunt_phase = RadioFhssHuntPark;
    instance->fhss_hunt_count = 0;
    instance->fhss_channel = 0xFF;
    instance->fhss_frequency = 0;

    /* the slot follows the packet size, use the configured one until the first
     * packet tells better */
    instance->fhss_slot_ms = radio_fhss_slot_ms(
        instance, (instance->config.payload_length > 0) ? instance->config.payload_length : (size_t)16U);
    return Sx1262StatusOk;
}

void radio_fhss_start(RadioService* instance) {
    furi_check(instance);

    if(!instance->fhss_config.enabled || instance->fhss_length == 0 || instance->fhss_running) {
        return;
    }
    if(instance->test_mode) {
        return;
    }

    instance->fhss_running = true;
    instance->fhss_index = 0;
    instance->fhss_misses = 0;
    instance->fhss_packet_count = 0;
    instance->fhss_quiet_slots = 0;
    instance->fhss_hops = 0;
    instance->fhss_locked = false;
    instance->fhss_hunt_phase = RadioFhssHuntPark;
    instance->fhss_hunt_count = 0;
    instance->fhss_frequency = 0; /* force a retune in the first slot */

    /* keep the reference clock alive: leaving STDBY_RC restarts the TCXO and
     * costs its whole start-up delay on every hop */
    sx1262_set_fast_turnaround(instance->radio, true);

    /* the receiver listens continuously between hops, the timer only paces them */
    instance->rx_timeout_ms = 0;
    instance->rx_single = false;

    furi_timer_start(instance->fhss_timer, furi_ms_to_ticks(instance->fhss_slot_ms));
    instance->fhss_timer_period_ms = instance->fhss_slot_ms;

    /* the first slot is the sync channel: both ends meet there */
    instance->fhss_hops = 1;
    radio_fhss_enter(instance, 0);
}

void radio_fhss_stop(RadioService* instance) {
    furi_check(instance);

    if(instance->fhss_timer != NULL) {
        furi_timer_stop(instance->fhss_timer);
    }

    instance->fhss_running = false;
    instance->fhss_locked = false;
    instance->fhss_misses = 0;
    instance->fhss_packet_count = 0;
    instance->fhss_quiet_slots = 0;
    instance->fhss_timer_period_ms = 0;
    sx1262_set_fast_turnaround(instance->radio, false);
}

/* ---------------------------------------------------------------- */
/* Packet hooks                                                     */
/* ---------------------------------------------------------------- */

/** Sequence position of a channel. The sequence is one permutation of the grid,
 *  so a received channel identifies the hop the transmitter is on. */
static uint16_t radio_fhss_index_of(RadioService* instance, uint8_t channel) {
    for(uint16_t i = 0; i < instance->fhss_length; i++) {
        if(instance->fhss_sequence[i] == channel) {
            return i;
        }
    }
    return 0;
}

void radio_fhss_on_tx_done(RadioService* instance) {
    if(!instance->fhss_running) {
        return;
    }

    instance->fhss_packet_count++;
    if(instance->fhss_packet_count >= instance->fhss_config.hop_packets) {
        instance->fhss_packet_count = 0;
        radio_fhss_retune_next(instance);
    }
}

void radio_fhss_on_rx_packet(RadioService* instance, size_t payload_len) {
    if(!instance->fhss_running) {
        return;
    }

    if(!instance->fhss_locked) {
        FURI_LOG_I(RADIO_TAG, "FHSS locked on channel %u", instance->fhss_channel);
        radio_fhss_set_timer(instance, instance->fhss_slot_ms);
    }

    /* Re-anchor the position on the channel that was just heard: a receiver
     * that locked mid-sweep has no idea where in the sequence it is, and the
     * same channel appears only once, so this is exact. */
    instance->fhss_index = radio_fhss_index_of(instance, instance->fhss_channel);
    instance->fhss_locked = true;
    instance->fhss_misses = 0;
    instance->fhss_quiet_slots = 0;
    radio_fhss_update_slot(instance, payload_len);

    /* hop after `hop_packets` packets on this channel, exactly like the
     * transmitter counts what it sends */
    instance->fhss_packet_count++;
    if(instance->fhss_packet_count >= instance->fhss_config.hop_packets) {
        instance->fhss_packet_count = 0;
        radio_fhss_on_packet_boundary(instance);
    }
}

void radio_fhss_on_rx_timeout(RadioService* instance) {
    instance->stats.rx_timeouts++;

    if(!instance->fhss_running) {
        return;
    }

    /* listening is continuous in hopping mode; a chip timeout here only means
     * an arm that was cut short by a retune */
    radio_service_set_state(instance, RadioStateIdle);
}

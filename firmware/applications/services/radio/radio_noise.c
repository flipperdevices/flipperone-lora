/**
 * @file radio_noise.c
 * @brief Background noise floor, measured while the receiver idles
 *
 * The radio samples its own instantaneous RSSI while it listens, and the mean of
 * the window is the level the channel carries: background when it is quiet, the
 * carrier when a generator or a neighbour fills it. Nothing is filtered out - a
 * measurement that only counted quiet samples would never finish on a busy
 * channel, and the number is meant to say what the receiver actually hears.
 *
 * The sampling itself is cheap but needs SPI, and SPI belongs to the service
 * thread: the timer only wakes the event loop, the sample is taken there.
 */

#include "radio_i.h"

/** Runs in the timer thread, so it only wakes the radio event loop */
static void radio_noise_timer_callback(void* context) {
    RadioService* instance = context;
    furi_event_flag_set(instance->noise_flag, 1U);
}

/** Put back a receiver the probe took: the measurement is over or out of time */
static void radio_noise_end_probe(RadioService* instance) {
    if(!instance->noise_probe) {
        return;
    }
    instance->noise_probe = false;
    instance->rx_enabled = false;
    if(instance->state == RadioStateRx) {
        sx1262_standby(instance->radio);
        radio_service_set_state(instance, RadioStateIdle);
    }
}

static void radio_noise_sample(RadioService* instance) {
    /* Only an idle receiver has a background to measure */
    if(instance->state != RadioStateRx || instance->tx_active) {
        return;
    }
    float rssi = 0.0f;
    if(sx1262_get_rssi_inst(instance->radio, &rssi) != Sx1262StatusOk) {
        return;
    }

    /* The chip reports a float; the floor is a whole dBm. */
    int16_t dbm = (int16_t)(rssi < 0.0f ? rssi - 0.5f : rssi + 0.5f);
    if(radio_noise_add(&instance->noise, dbm)) {
        instance->stats.noise_floor_dbm = instance->noise.floor_dbm;
        radio_noise_end_probe(instance);
    }
}

static void radio_noise_handler(FuriEventLoopObject* object, void* context) {
    UNUSED(object);
    RadioService* instance = context;

    furi_event_flag_clear(instance->noise_flag, 1U);

    if(instance->noise_probe && furi_get_tick() >= instance->noise_probe_deadline_ms) {
        /* The channel was too busy to collect a window in time */
        radio_noise_end_probe(instance);
    }
    radio_noise_sample(instance);
}

bool radio_noise_add(RadioNoise* noise, int16_t dbm) {
    if(noise->count >= RADIO_NOISE_SAMPLES) {
        return false;
    }

    noise->sum += dbm;
    noise->count++;
    if(noise->count < RADIO_NOISE_SAMPLES) {
        return false;
    }

    int32_t mean = noise->sum / (int32_t)RADIO_NOISE_SAMPLES;
    if(mean < RADIO_NOISE_MIN_DBM) {
        mean = RADIO_NOISE_MIN_DBM;
    }
    noise->floor_dbm = (int16_t)mean;
    noise->sum = 0;
    return true;
}

void radio_noise_restart(RadioNoise* noise) {
    noise->sum = 0;
    noise->count = 0;
}

void radio_noise_init(RadioService* instance) {
    instance->noise_flag = furi_event_flag_alloc();
    furi_check(instance->noise_flag);
    furi_event_loop_subscribe_event_flag(
        instance->event_loop,
        instance->noise_flag,
        FuriEventLoopEventIn,
        radio_noise_handler,
        instance);

    instance->noise_timer =
        furi_timer_alloc(radio_noise_timer_callback, FuriTimerTypePeriodic, instance);
    furi_check(instance->noise_timer);
    furi_timer_start(instance->noise_timer, furi_ms_to_ticks(RADIO_NOISE_PERIOD_MS));
}

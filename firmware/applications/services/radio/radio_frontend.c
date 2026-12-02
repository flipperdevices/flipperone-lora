/**
 * @file radio_frontend.c
 * @brief Receive front-end: power, LNA and the band filters
 *
 * One place owns the four lines, so the radio service and the debug CLI cannot
 * fight over them: every change goes through the same state and the same apply.
 *
 * The enable and LNA lines are only high while the chip receives. The filter
 * lines are driven all the time - they select a path, not a power - so the CLI
 * can be used to sweep them while the radio is idle.
 */
#include "radio_frontend.h"

#include <board_config.h>
#include <furi.h>
#include <furi_hal_gpio.h>
#include <furi_hal_resources.h>

typedef struct {
    FuriMutex* mutex;
    /** The chip is receiving, from the driver's own Rx/Tx transitions */
    bool rx;
    /** The front-end may be powered: the `radio frontend off` switch */
    bool enabled;
    /** The LNA runs whenever the front-end does */
    bool lna;
    /** The filter follows the frequency rather than `manual` */
    bool auto_filter;
    /** The filter picked by hand, used when `auto_filter` is off */
    RadioFrontendFilter manual;
    /** The code the select lines carry now */
    RadioFrontendFilter active;
    /** The carrier the auto filter is chosen for, 0 when nothing is configured */
    uint32_t frequency_hz;
} RadioFrontend;

static RadioFrontend frontend = {
    .enabled = true,
    .lna = true,
    .auto_filter = true,
    .manual = RadioFrontendFilterBypass,
};

static void frontend_lock(void) {
    furi_mutex_acquire(frontend.mutex, FuriWaitForever);
}

static void frontend_unlock(void) {
    furi_mutex_release(frontend.mutex);
}

/** Put the state on the pins. Called with the lock held. */
static void frontend_apply(void) {
    const bool powered = frontend.rx && frontend.enabled;
    furi_hal_gpio_write(&gpio_radio_fe, powered);
    furi_hal_gpio_write(&gpio_radio_lna, powered && frontend.lna);

    const RadioFrontendFilter filter = frontend.auto_filter ?
                                           radio_frontend_filter_for_frequency(frontend.frequency_hz) :
                                           frontend.manual;
    frontend.active = filter;
    furi_hal_gpio_write(&gpio_radio_filter_a, (filter & 0x01U) != 0);
    furi_hal_gpio_write(&gpio_radio_filter_b, (filter & 0x02U) != 0);
}

void radio_frontend_init(void) {
    furi_check(frontend.mutex == NULL);
    frontend.mutex = furi_mutex_alloc(FuriMutexTypeNormal);
    furi_check(frontend.mutex);

    frontend_lock();
    frontend_apply();
    frontend_unlock();
}

void radio_frontend_set_rx(bool receiving) {
    frontend_lock();
    if(frontend.rx != receiving) {
        frontend.rx = receiving;
        frontend_apply();
    }
    frontend_unlock();
}

void radio_frontend_set_frequency(uint32_t frequency_hz) {
    frontend_lock();
    if(frontend.frequency_hz != frequency_hz) {
        frontend.frequency_hz = frequency_hz;
        if(frontend.auto_filter) {
            frontend_apply();
        }
    }
    frontend_unlock();
}

void radio_frontend_set_enabled(bool enabled) {
    frontend_lock();
    frontend.enabled = enabled;
    frontend_apply();
    frontend_unlock();
}

void radio_frontend_set_lna(bool lna) {
    frontend_lock();
    frontend.lna = lna;
    frontend_apply();
    frontend_unlock();
}

void radio_frontend_set_auto_filter(bool automatic) {
    frontend_lock();
    frontend.auto_filter = automatic;
    frontend_apply();
    frontend_unlock();
}

void radio_frontend_set_filter(RadioFrontendFilter filter) {
    frontend_lock();
    frontend.manual = filter;
    frontend.auto_filter = false;
    frontend_apply();
    frontend_unlock();
}

void radio_frontend_get_state(RadioFrontendState* state) {
    furi_check(state);

    frontend_lock();
    *state = (RadioFrontendState){
        .rx = frontend.rx,
        .enabled = frontend.enabled,
        .lna = frontend.lna,
        .auto_filter = frontend.auto_filter,
        .active = frontend.active,
        .frequency_hz = frontend.frequency_hz,
    };
    frontend_unlock();
}

RadioFrontendFilter radio_frontend_filter_for_frequency(uint32_t frequency_hz) {
    if(frequency_hz == 0) {
        /* nothing configured yet: keep the input isolated */
        return RadioFrontendFilterIsolate;
    }
    if(frequency_hz >= BOARD_RADIO_FILTER_868_MIN_HZ &&
       frequency_hz <= BOARD_RADIO_FILTER_868_MAX_HZ) {
        return RadioFrontendFilter868;
    }
    if(frequency_hz >= BOARD_RADIO_FILTER_915_MIN_HZ &&
       frequency_hz <= BOARD_RADIO_FILTER_915_MAX_HZ) {
        return RadioFrontendFilter915;
    }
    return RadioFrontendFilterBypass;
}

const char* radio_frontend_filter_name(RadioFrontendFilter filter) {
    switch(filter) {
    case RadioFrontendFilterIsolate:
        return "isolate";
    case RadioFrontendFilter915:
        return "915";
    case RadioFrontendFilter868:
        return "868";
    case RadioFrontendFilterBypass:
        return "bypass";
    }
    return "?";
}

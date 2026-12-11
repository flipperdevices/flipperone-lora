/**
 * @file radio_frontend.c
 * @brief Receive front-end: power, LNA and the band filters
 *
 * One owner for the four lines, so the radio service and the debug CLI share a
 * single state. The front-end carries both directions - the transmit path goes
 * through it too, DIO2 only keys the PA - so its power line is high while the
 * chip transmits or receives, and the LNA line only while it receives. The
 * filter lines always carry a code: they select a path, not a power.
 */
#include "radio_frontend.h"

#include <board_config.h>
#include <furi.h>
#include <furi_hal_gpio.h>
#include <furi_hal_resources.h>

typedef struct {
    FuriMutex* mutex;
    bool rx;
    bool tx;
    RadioFrontendMode fe_mode;
    RadioFrontendMode lna_mode;
    bool fe_pin;
    bool lna_on; /**< the LNA is enabled, which is the line pulled low */
    bool lna_pin;
    /** The filter follows the frequency rather than `manual` */
    bool auto_filter;
    /** The filter picked by hand, used when `auto_filter` is off */
    RadioFrontendFilter manual;
    /** The code the select lines carry now */
    RadioFrontendFilter active;
    /** The carrier the auto filter is chosen for, 0 when not configured */
    uint32_t frequency_hz;
} RadioFrontend;

static RadioFrontend frontend = {
    .fe_mode = RadioFrontendModeAuto,
    .lna_mode = RadioFrontendModeAuto,
    .auto_filter = true,
    .manual = RadioFrontendFilterBypass,
};

static void frontend_lock(void) {
    furi_mutex_acquire(frontend.mutex, FuriWaitForever);
}

static void frontend_unlock(void) {
    furi_mutex_release(frontend.mutex);
}

/** What a line is driven to: the mode's own answer, or what the path implies */
static bool frontend_line(RadioFrontendMode mode, bool automatic) {
    switch(mode) {
    case RadioFrontendModeOn:
        return true;
    case RadioFrontendModeOff:
        return false;
    case RadioFrontendModeAuto:
        break;
    }
    return automatic;
}

/** Put the state on the pins. Called with the lock held. */
static void frontend_apply(void) {
    const bool active = frontend.rx || frontend.tx;
    const bool fe = frontend_line(frontend.fe_mode, active);
    const bool lna = frontend_line(frontend.lna_mode, frontend.rx);
    frontend.fe_pin = fe;
    frontend.lna_on = lna;
    /* the LNA enable is active low: 0 switches it on */
    frontend.lna_pin = !lna;
    furi_hal_gpio_write(&gpio_radio_fe, fe);
    furi_hal_gpio_write(&gpio_radio_lna, !lna);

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

void radio_frontend_set_tx(bool transmitting) {
    frontend_lock();
    if(frontend.tx != transmitting) {
        frontend.tx = transmitting;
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

void radio_frontend_set_fe_mode(RadioFrontendMode mode) {
    frontend_lock();
    frontend.fe_mode = mode;
    frontend_apply();
    frontend_unlock();
}

void radio_frontend_set_lna_mode(RadioFrontendMode mode) {
    frontend_lock();
    frontend.lna_mode = mode;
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
        .tx = frontend.tx,
        .fe_mode = frontend.fe_mode,
        .lna_mode = frontend.lna_mode,
        .fe_pin = frontend.fe_pin,
        .lna_on = frontend.lna_on,
        .lna_pin = frontend.lna_pin,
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

const char* radio_frontend_mode_name(RadioFrontendMode mode) {
    switch(mode) {
    case RadioFrontendModeAuto:
        return "auto";
    case RadioFrontendModeOn:
        return "on";
    case RadioFrontendModeOff:
        return "off";
    }
    return "?";
}

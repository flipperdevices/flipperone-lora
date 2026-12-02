/**
 * @file radio_frontend.h
 * @brief Receive front-end: power, LNA and the band filters
 *
 * The board has one front-end enable line, an LNA enable and two filter select
 * bits. The front-end and the LNA are on while the chip receives and off while
 * it transmits - the transmit path is the chip's own, DIO2 drives it. The filter
 * follows the carrier: each band filter covers a range and anything outside them
 * goes to the bypass.
 */
#pragma once

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/**
 * The four codes of the filter select bits.
 *
 * The values are the pin pattern itself: bit 0 is the first select line, bit 1
 * the second, so `isolate` (00) drives both low and `bypass` (11) both high.
 */
typedef enum {
    RadioFrontendFilterIsolate = 0x00, /**< 00, input isolated: the safe state */
    RadioFrontendFilter915 = 0x01, /**< 01, the 915 MHz band filter */
    RadioFrontendFilter868 = 0x02, /**< 10, the 868 MHz band filter */
    RadioFrontendFilterBypass = 0x03, /**< 11, no filter */
} RadioFrontendFilter;

/** What the front-end is set to, for `radio frontend` to print */
typedef struct {
    bool rx; /**< the chip is receiving right now */
    bool enabled; /**< the front-end may be powered at all */
    bool lna; /**< the LNA is on whenever the front-end is */
    bool auto_filter; /**< the filter follows the frequency */
    RadioFrontendFilter active; /**< the code on the select lines now */
    uint32_t frequency_hz; /**< the carrier the auto filter is chosen for, 0 if unknown */
} RadioFrontendState;

/** Take the pins over: front-end and LNA off, filters isolated */
void radio_frontend_init(void);

/** The chip entered or left reception; drives the enable and LNA lines */
void radio_frontend_set_rx(bool receiving);

/** The carrier changed; moves the filter when it is in auto */
void radio_frontend_set_frequency(uint32_t frequency_hz);

/** Allow or forbid powering the front-end (the LNA follows it) */
void radio_frontend_set_enabled(bool enabled);

/** Switch the LNA on or off while receiving */
void radio_frontend_set_lna(bool lna);

/** Follow the frequency (true) or keep the filter the person picked (false) */
void radio_frontend_set_auto_filter(bool automatic);

/** Pick a filter by hand; this leaves auto */
void radio_frontend_set_filter(RadioFrontendFilter filter);

void radio_frontend_get_state(RadioFrontendState* state);

/**
 * The filter a carrier would be received with: one of the band ranges from
 * board_config.h, or the bypass for anything outside them. 0 Hz (nothing
 * configured yet) is the isolate state.
 */
RadioFrontendFilter radio_frontend_filter_for_frequency(uint32_t frequency_hz);

/** "isolate", "915", "868", "bypass" */
const char* radio_frontend_filter_name(RadioFrontendFilter filter);

#ifdef __cplusplus
}
#endif

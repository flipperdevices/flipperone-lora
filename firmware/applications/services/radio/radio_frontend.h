/**
 * @file radio_frontend.h
 * @brief Receive front-end: power, LNA and the band filters
 */
#pragma once

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/**
 * The filter select codes; the values are the pin pattern: bit 0 is the first
 * select line, bit 1 the second.
 */
typedef enum {
    RadioFrontendFilterIsolate = 0x00, /**< 00, input isolated */
    RadioFrontendFilter915 = 0x01, /**< 01, 915 MHz band filter */
    RadioFrontendFilter868 = 0x02, /**< 10, 868 MHz band filter */
    RadioFrontendFilterBypass = 0x03, /**< 11, no filter */
} RadioFrontendFilter;

/** What the front-end is set to, for `radio frontend` to print */
typedef struct {
    bool rx; /**< the chip is receiving right now */
    bool enabled; /**< the front-end may be powered */
    bool lna; /**< the LNA is on whenever the front-end is */
    bool auto_filter; /**< the filter follows the frequency */
    RadioFrontendFilter active; /**< the code on the select lines now */
    uint32_t frequency_hz; /**< the carrier the auto filter is chosen for */
} RadioFrontendState;

void radio_frontend_init(void);

/** The chip entered or left reception */
void radio_frontend_set_rx(bool receiving);

/** The carrier changed; moves the filter when it is in auto */
void radio_frontend_set_frequency(uint32_t frequency_hz);

void radio_frontend_set_enabled(bool enabled);
void radio_frontend_set_lna(bool lna);
void radio_frontend_set_auto_filter(bool automatic);

/** Pick a filter by hand; this leaves auto */
void radio_frontend_set_filter(RadioFrontendFilter filter);

void radio_frontend_get_state(RadioFrontendState* state);

/**
 * The filter a carrier would be received with: a band from board_config.h, or
 * the bypass outside them. 0 Hz is the isolate state.
 */
RadioFrontendFilter radio_frontend_filter_for_frequency(uint32_t frequency_hz);

/** "isolate", "915", "868", "bypass" */
const char* radio_frontend_filter_name(RadioFrontendFilter filter);

#ifdef __cplusplus
}
#endif

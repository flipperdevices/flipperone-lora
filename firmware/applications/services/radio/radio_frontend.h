/**
 * @file radio_frontend.h
 * @brief Radio front-end: power, LNA and the band filters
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

/**
 * How a line is driven: by the radio's own path, or forced.
 *
 * Auto is the default: the front-end is powered while the radio transmits or
 * receives, the LNA only while it receives. On and Off override that for
 * debugging and stay until auto is asked for again.
 */
typedef enum {
    RadioFrontendModeAuto,
    RadioFrontendModeOn,
    RadioFrontendModeOff,
} RadioFrontendMode;

/** What the front-end is set to, for `radio frontend` to print */
typedef struct {
    bool rx; /**< the chip is receiving right now */
    bool tx; /**< the chip is transmitting right now */
    RadioFrontendMode fe_mode; /**< how the power line (io6) is driven */
    RadioFrontendMode lna_mode; /**< how the LNA line (io7) is driven */
    bool fe_pin; /**< what the power line is at now */
    bool lna_on; /**< the LNA is enabled, which is the line pulled low */
    bool lna_pin; /**< what the LNA line is at now (low = on, active low) */
    bool auto_filter; /**< the filter follows the frequency */
    RadioFrontendFilter active; /**< the code on the select lines now */
    uint32_t frequency_hz; /**< the carrier the auto filter is chosen for */
} RadioFrontendState;

void radio_frontend_init(void);

/** The chip entered or left reception */
void radio_frontend_set_rx(bool receiving);

/** The chip started or finished a transmission */
void radio_frontend_set_tx(bool transmitting);

/** How the power line is driven: auto (the path), always on, always off */
void radio_frontend_set_fe_mode(RadioFrontendMode mode);

/** How the LNA line is driven: auto (receive only), always on, always off. The
 * line itself is active low: 0 switches the LNA on. */
void radio_frontend_set_lna_mode(RadioFrontendMode mode);

/** The carrier changed; moves the filter when it is in auto */
void radio_frontend_set_frequency(uint32_t frequency_hz);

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

/** "auto", "on", "off" */
const char* radio_frontend_mode_name(RadioFrontendMode mode);

#ifdef __cplusplus
}
#endif

/**
 * @file radio_cli_frontend.c
 * @brief `radio frontend` command: front-end, LNA and filter debugging
 *
 * CLI only, deliberately not on the RPC protocol. It drives the same state the
 * radio service does, so a manual change is visible immediately.
 */
#include "radio_cli_i.h"
#include "radio_frontend.h"

#include <mesh_backend/mesh_settings.h>

#include <board_config.h>

#include <furi_hal_gpio.h>
#include <furi_hal_resources.h>

#include <string.h>

static const char* radio_cli_frontend_bits(RadioFrontendFilter filter) {
    switch(filter) {
    case RadioFrontendFilterIsolate:
        return "00";
    case RadioFrontendFilter915:
        return "01";
    case RadioFrontendFilter868:
        return "10";
    case RadioFrontendFilterBypass:
        return "11";
    }
    return "??";
}

/** Where the radio is: what auto follows */
static const char* radio_cli_frontend_path(const RadioFrontendState* state) {
    if(state->tx) {
        return "transmitting";
    }
    if(state->rx) {
        return "receiving";
    }
    return "idle";
}

/** One line, printed after every change */
static void radio_cli_frontend_line(void) {
    RadioFrontendState state;
    radio_frontend_get_state(&state);
    printf(
        "frontend %s (io6 %s), lna %s (io7 %s = %s), filter %s%s (%s), %lu Hz, %s\r\n",
        radio_frontend_mode_name(state.fe_mode),
        state.fe_pin ? "high" : "low",
        radio_frontend_mode_name(state.lna_mode),
        state.lna_pin ? "high" : "low",
        state.lna_on ? "on" : "off",
        state.auto_filter ? "auto -> " : "manual -> ",
        radio_frontend_filter_name(state.active),
        radio_cli_frontend_bits(state.active),
        (unsigned long)state.frequency_hz,
        radio_cli_frontend_path(&state));
}

static void radio_cli_frontend_print_state(void) {
    RadioFrontendState state;
    radio_frontend_get_state(&state);

    printf("Radio front-end:\r\n");
    printf(
        "\tfrontend\t: %s, io6 %s (auto: high while the radio transmits or receives)\r\n",
        radio_frontend_mode_name(state.fe_mode),
        state.fe_pin ? "high" : "low");
    printf(
        "\tlna\t\t: %s, io7 %s = %s (auto: on while receiving)\r\n",
        radio_frontend_mode_name(state.lna_mode),
        state.lna_pin ? "high" : "low",
        state.lna_on ? "on" : "off");
    printf(
        "\tfilter\t\t: %s -> %s (%s)\r\n",
        state.auto_filter ? "auto" : "manual",
        radio_frontend_filter_name(state.active),
        radio_cli_frontend_bits(state.active));
    printf(
        "\t868 band\t: %lu..%lu Hz\r\n",
        (unsigned long)BOARD_RADIO_FILTER_868_MIN_HZ,
        (unsigned long)BOARD_RADIO_FILTER_868_MAX_HZ);
    printf(
        "\t915 band\t: %lu..%lu Hz\r\n",
        (unsigned long)BOARD_RADIO_FILTER_915_MIN_HZ,
        (unsigned long)BOARD_RADIO_FILTER_915_MAX_HZ);
    printf("\tfrequency\t: %lu Hz\r\n", (unsigned long)state.frequency_hz);
    printf("\tradio\t\t: %s\r\n", radio_cli_frontend_path(&state));
    /* the lines as the pads read them, not the state the service thinks it set */
    printf(
        "\tpins\t\t: fe=%u lna=%u led=%u filter=%u%u (io6, io7, io15, io8, io9)\r\n",
        furi_hal_gpio_read(&gpio_radio_fe),
        furi_hal_gpio_read(&gpio_radio_lna),
        furi_hal_gpio_read(&gpio_led_tx),
        furi_hal_gpio_read(&gpio_radio_filter_b),
        furi_hal_gpio_read(&gpio_radio_filter_a));
    printf("Codes: 00 isolate, 01 915 MHz, 10 868 MHz, 11 bypass\r\n");
}

static void radio_cli_frontend_usage(void) {
    printf("Usage:\r\n");
    printf("radio frontend\r\n");
    printf("  Print the front-end state, the filter bands and the carrier\r\n");
    printf("radio frontend on | off | auto\r\n");
    printf("  Drive the front-end power (io6): always on, always off, or by the radio's path\r\n");
    printf("radio frontend lna on | off | auto\r\n");
    printf("  Drive the LNA (io7, active low): always on, always off, or only while receiving\r\n");
    printf("radio frontend filter auto | isolate | 915 | 868 | bypass\r\n");
    printf("  Pick the filter by hand, or let the carrier pick it (io9, io8)\r\n");
}

static void radio_cli_frontend_save_state(void) {
    RadioFrontendState state;
    radio_frontend_get_state(&state);
    if(!mesh_settings_frontend_save(
           state.fe_mode, state.lna_mode, state.auto_filter, state.active)) {
        FURI_LOG_W("RadioCli", "Failed to save frontend settings");
    }
}

/** "auto", "on" or "off" */
static bool radio_cli_frontend_mode(const FuriString* value, RadioFrontendMode* mode) {
    if(furi_string_equal_str(value, "auto")) {
        *mode = RadioFrontendModeAuto;
    } else if(furi_string_equal_str(value, "on")) {
        *mode = RadioFrontendModeOn;
    } else if(furi_string_equal_str(value, "off")) {
        *mode = RadioFrontendModeOff;
    } else {
        return false;
    }
    return true;
}

/** `radio frontend <on|off|auto>`: the power line */
static void radio_cli_frontend_fe(FuriString* args, const char* first) {
    FuriString* value = furi_string_alloc();
    RadioFrontendMode mode;
    bool ok;
    if(first != NULL) {
        furi_string_set_str(value, first);
        ok = true;
    } else {
        ok = args_read_string_and_trim(args, value);
    }

    if(!ok || !radio_cli_frontend_mode(value, &mode)) {
        printf("frontend needs on, off or auto\r\n");
    } else {
        radio_frontend_set_fe_mode(mode);
        radio_cli_frontend_save_state();
        radio_cli_frontend_line();
    }
    furi_string_free(value);
}

/** `radio frontend lna <on|off|auto>`: the receive amplifier */
static void radio_cli_frontend_lna(FuriString* args) {
    FuriString* value = furi_string_alloc();
    RadioFrontendMode mode;
    if(!args_read_string_and_trim(args, value) || !radio_cli_frontend_mode(value, &mode)) {
        printf("lna needs on, off or auto\r\n");
    } else {
        radio_frontend_set_lna_mode(mode);
        radio_cli_frontend_save_state();
        radio_cli_frontend_line();
    }
    furi_string_free(value);
}

/** `radio frontend filter <auto|isolate|915|868|bypass>` */
static void radio_cli_frontend_filter(FuriString* args) {
    FuriString* value = furi_string_alloc();
    if(!args_read_string_and_trim(args, value)) {
        printf("filter needs auto, isolate, 915, 868 or bypass\r\n");
        furi_string_free(value);
        return;
    }

    const char* name = furi_string_get_cstr(value);
    if(strcmp(name, "auto") == 0) {
        radio_frontend_set_auto_filter(true);
        radio_cli_frontend_save_state();
        radio_cli_frontend_line();
    } else {
        RadioFrontendFilter filter;
        if(strcmp(name, "isolate") == 0) {
            filter = RadioFrontendFilterIsolate;
        } else if(strcmp(name, "915") == 0) {
            filter = RadioFrontendFilter915;
        } else if(strcmp(name, "868") == 0) {
            filter = RadioFrontendFilter868;
        } else if(strcmp(name, "bypass") == 0) {
            filter = RadioFrontendFilterBypass;
        } else {
            printf("filter needs auto, isolate, 915, 868 or bypass\r\n");
            furi_string_free(value);
            return;
        }
        radio_frontend_set_filter(filter);
        radio_cli_frontend_save_state();
        radio_cli_frontend_line();
    }

    furi_string_free(value);
}

void radio_cli_command_frontend(PipeSide* pipe, RadioService* radio, FuriString* args) {
    UNUSED(pipe);
    UNUSED(radio);

    FuriString* word = furi_string_alloc();
    if(!args_read_string_and_trim(args, word)) {
        radio_cli_frontend_print_state();
        furi_string_free(word);
        return;
    }

    const char* command = furi_string_get_cstr(word);
    if(strcmp(command, "on") == 0 || strcmp(command, "off") == 0 || strcmp(command, "auto") == 0) {
        radio_cli_frontend_fe(args, command);
    } else if(strcmp(command, "lna") == 0) {
        radio_cli_frontend_lna(args);
    } else if(strcmp(command, "filter") == 0) {
        radio_cli_frontend_filter(args);
    } else {
        radio_cli_frontend_usage();
    }

    furi_string_free(word);
}

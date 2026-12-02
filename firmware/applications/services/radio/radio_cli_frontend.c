/**
 * @file radio_cli_frontend.c
 * @brief `radio frontend` command: receive front-end, LNA and filter debugging
 *
 * Debug only - none of this is on the RPC protocol. The radio service drives the
 * same state when it receives, so a manual change here is visible immediately and
 * survives until the next thing the service does with the line.
 */
#include "radio_cli_i.h"
#include "radio_frontend.h"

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

/** One line, printed after every change */
static void radio_cli_frontend_line(void) {
    RadioFrontendState state;
    radio_frontend_get_state(&state);
    printf(
        "frontend %s, lna %s, filter %s%s (%s), %lu Hz, %s\r\n",
        state.enabled ? "on" : "off",
        state.lna ? "on" : "off",
        state.auto_filter ? "auto -> " : "manual -> ",
        radio_frontend_filter_name(state.active),
        radio_cli_frontend_bits(state.active),
        (unsigned long)state.frequency_hz,
        state.rx ? "receiving" : "idle");
}

static void radio_cli_frontend_print_state(void) {
    RadioFrontendState state;
    radio_frontend_get_state(&state);

    printf("Receive front-end:\r\n");
    printf("\tfrontend\t: %s (io6, high while receiving)\r\n", state.enabled ? "on" : "off");
    printf("\tlna\t\t: %s (io7, high while receiving)\r\n", state.lna ? "on" : "off");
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
    printf("\treceiving\t: %s\r\n", state.rx ? "yes" : "no");
    /* the lines as the pads read them, not the state the service thinks it set */
    printf(
        "\tpins\t\t: fe=%u lna=%u filter=%u%u (io6, io7, io9, io8)\r\n",
        furi_hal_gpio_read(&gpio_radio_fe),
        furi_hal_gpio_read(&gpio_radio_lna),
        furi_hal_gpio_read(&gpio_radio_filter_b),
        furi_hal_gpio_read(&gpio_radio_filter_a));
    printf("Codes: 00 isolate, 01 915 MHz, 10 868 MHz, 11 bypass\r\n");
}

static void radio_cli_frontend_usage(void) {
    printf("Usage:\r\n");
    printf("radio frontend\r\n");
    printf("  Print the front-end state, the filter bands and the carrier\r\n");
    printf("radio frontend on | off\r\n");
    printf("  Allow or forbid powering the receive front-end (io6)\r\n");
    printf("radio frontend lna on | off\r\n");
    printf("  The LNA, on whenever the front-end is (io7)\r\n");
    printf("radio frontend filter auto | isolate | 915 | 868 | bypass\r\n");
    printf("  Pick the filter by hand, or let the carrier pick it (io8, io9)\r\n");
}

/** `radio frontend lna <on|off>` */
static void radio_cli_frontend_lna(FuriString* args) {
    FuriString* value = furi_string_alloc();
    if(!args_read_string_and_trim(args, value)) {
        printf("lna needs on or off\r\n");
    } else if(furi_string_equal_str(value, "on")) {
        radio_frontend_set_lna(true);
        radio_cli_frontend_line();
    } else if(furi_string_equal_str(value, "off")) {
        radio_frontend_set_lna(false);
        radio_cli_frontend_line();
    } else {
        printf("lna needs on or off\r\n");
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
    if(strcmp(command, "on") == 0) {
        radio_frontend_set_enabled(true);
        radio_cli_frontend_line();
    } else if(strcmp(command, "off") == 0) {
        radio_frontend_set_enabled(false);
        radio_cli_frontend_line();
    } else if(strcmp(command, "lna") == 0) {
        radio_cli_frontend_lna(args);
    } else if(strcmp(command, "filter") == 0) {
        radio_cli_frontend_filter(args);
    } else {
        radio_cli_frontend_usage();
    }

    furi_string_free(word);
}

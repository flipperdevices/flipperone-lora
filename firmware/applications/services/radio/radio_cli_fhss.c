/**
 * @file radio_cli_fhss.c
 * @brief `radio fhss` command: hop schedule settings and engine state
 */
#include "radio_cli_i.h"

#include <board_config.h>

#include <string.h>

static void radio_cli_fhss_print_config(const FhssConfig* config, const FhssState* state) {
    uint32_t spacing = (config->channels > 1) ?
                           (config->freq_max - config->freq_min) / (config->channels - 1) :
                           0;

    printf("FHSS\t\t: %s\r\n", config->enabled ? "on" : "off");
    printf("\tfreq_min\t: %lu Hz\r\n", (unsigned long)config->freq_min);
    printf("\tfreq_max\t: %lu Hz\r\n", (unsigned long)config->freq_max);
    printf(
        "\tchannels\t: %u (spacing %lu Hz, sync channel %u)\r\n",
        config->channels,
        (unsigned long)spacing,
        fhss_sync_channel(config->channels));
    printf("\tseed\t\t: 0x%08lx\r\n", (unsigned long)config->seed);
    printf(
        "\thop_packets\t: %u (slot %lu ms: packet airtime + turn-around)\r\n",
        config->hop_packets,
        (unsigned long)state->slot_ms);
    printf("\tsequence\t: %u slots\r\n", state->sequence_length);

    if(!config->enabled) {
        return;
    }

    printf("\tstate\t\t: %s", state->running ? "running" : "idle");
    if(state->running) {
        printf(
            ", %s, slot %u/%u, channel %u @ %lu Hz, %lu hops\r\n",
            state->locked ? "locked" : "hunting",
            state->index,
            state->sequence_length,
            state->channel,
            (unsigned long)state->frequency,
            (unsigned long)state->hops);
    } else {
        printf(", starts on rx start or send\r\n");
    }
}

static const char* radio_cli_set_status_text(Sx1262Status status) {
    switch(status) {
    case Sx1262StatusOk:
        return "OK";
    case Sx1262StatusInvalidParameter:
        return "rejected: invalid hop schedule (freq_min < freq_max, spacing >= 5 kHz, "
               "channels 2..64, hop_packets 1..255)";
    case Sx1262StatusNotConfigured:
        return "rejected: radio not configured";
    default:
        return "rejected: radio error";
    }
}

/** Apply one parameter on top of the active schedule */
static void radio_cli_fhss_set(RadioService* radio, const char* param, FuriString* args, bool* handled) {
    FhssConfig config;
    radio_service_fhss_get_config(radio, &config);

    uint32_t value;
    if(!radio_cli_parse_u32(args, &value)) {
        printf("FHSS error: %s needs a number (decimal, 0x hex or 0b binary)\r\n", param);
        return;
    }

    if(strcmp(param, "freq_min") == 0) {
        config.freq_min = value;
    } else if(strcmp(param, "freq_max") == 0) {
        config.freq_max = value;
    } else if(strcmp(param, "channels") == 0) {
        config.channels = (uint8_t)value;
    } else if(strcmp(param, "seed") == 0) {
        config.seed = value;
    } else if(strcmp(param, "packets") == 0) {
        config.hop_packets = (uint8_t)value;
    } else {
        return;
    }

    *handled = true;
    Sx1262Status status = radio_service_fhss_configure(radio, &config);
    printf("FHSS %s = %lu: %s\r\n", param, (unsigned long)value, radio_cli_set_status_text(status));
}

static void radio_cli_fhss_switch(RadioService* radio, bool enabled) {
    FhssConfig config;
    radio_service_fhss_get_config(radio, &config);
    config.enabled = enabled;

    Sx1262Status status = radio_service_fhss_configure(radio, &config);
    printf("FHSS %s: %s\r\n", enabled ? "on" : "off", radio_cli_set_status_text(status));
}

static void radio_cli_fhss_usage(void) {
    printf("Usage:\r\n");
    printf("radio fhss\r\n");
    printf("  Print the hop schedule and the engine state\r\n");
    printf("radio fhss on | off\r\n");
    printf("  Enable hopping; it starts on the next rx start or send\r\n");
    printf("radio fhss freq_min|freq_max <hz>\r\n");
    printf("  Channel grid ends, %lu..%lu\r\n",
           (unsigned long)BOARD_RADIO_FREQ_MIN_HZ,
           (unsigned long)BOARD_RADIO_FREQ_MAX_HZ);
    printf("radio fhss channels <2..64>\r\n");
    printf("  Number of evenly spaced channels, the sequence uses each once per cycle\r\n");
    printf("radio fhss seed <n>\r\n");
    printf("  Hop sequence seed, the same value must be used on both ends\r\n");
    printf("radio fhss packets <1..255>\r\n");
    printf("  Packets sent on one channel before hopping, 1 = hop every packet\r\n");
}

void radio_cli_command_fhss(PipeSide* pipe, RadioService* radio, FuriString* args) {
    UNUSED(pipe);

    FuriString* word = furi_string_alloc();
    if(!args_read_string_and_trim(args, word)) {
        FhssConfig config;
        FhssState state;
        radio_service_fhss_get_config(radio, &config);
        radio_service_fhss_get_state(radio, &state);
        radio_cli_fhss_print_config(&config, &state);
        furi_string_free(word);
        return;
    }

    bool handled = false;
    const char* command = furi_string_get_cstr(word);

    if(strcmp(command, "on") == 0) {
        radio_cli_fhss_switch(radio, true);
        handled = true;
    } else if(strcmp(command, "off") == 0) {
        radio_cli_fhss_switch(radio, false);
        handled = true;
    } else {
        radio_cli_fhss_set(radio, command, args, &handled);
    }

    if(!handled) {
        radio_cli_fhss_usage();
    }

    furi_string_free(word);
}

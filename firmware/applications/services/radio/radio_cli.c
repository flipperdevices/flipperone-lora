/**
 * @file radio_cli.c
 * @brief `radio` CLI command: sub command dispatch, status output, send/rx/test
 *
 * Parameter handling lives in radio_cli_set.c, the numeric/hex/enum parsing in
 * radio_cli_parse.c.
 */
#include "radio_cli_i.h"
/* the noise window, so the command waits for the window it announced */
#include "radio_i.h"
#include "radio_bus.h"

#include <cli/cli_command.h>
#include <cli/cli_command_meshcore.h>
#include <meshcore/meshcore.h>

#include <string.h>

void radio_cli_print_usage(void) {
    printf("Usage:\r\n");
    printf("radio info\r\n");
    printf("  Counters, radio state and last packet metadata\r\n");
    printf("radio get\r\n");
    printf("  Print the active radio settings\r\n");
    printf("radio set <param> <value>\r\n");
    printf("  Change one setting, applied immediately. `radio set` alone lists them\r\n");
    printf("radio send <hex>\r\n");
    printf("  Transmit one packet, payload as hex (1..255 bytes)\r\n");
    printf("radio rx [start [timeout_ms] [single] | stop]\r\n");
    printf("  Print received packets; no arguments listens until Ctrl+C\r\n");
    printf("radio test <cw|preamble|stop>\r\n");
    printf("  Continuous unmodulated carrier or infinite preamble for RF tests\r\n");
    printf("radio fhss [on|off|freq_min|freq_max|channels|seed|packets ...]\r\n");
    printf("  Frequency hopping schedule; no arguments prints it\r\n");
    printf("radio noise\r\n");
    printf("  Measure the channel level (noise floor) and print it\r\n");
    printf("radio frontend [on|off|lna <on|off>|filter <auto|isolate|915|868|bypass>]\r\n");
    printf("  Receive front-end, LNA and band filters; no arguments prints the state\r\n");
    printf("radio regs read <addr> [len]\r\n");
    printf("  Read radio registers, address in decimal or 0x form\r\n");
    printf("radio regs write <addr> <hex>\r\n");
    printf("  Write radio registers\r\n");
    printf("radio reset\r\n");
    printf("  Hardware reset, active settings are re-applied\r\n");
    printf("radio sleep\r\n");
    printf("  Put the radio into sleep mode; any radio command wakes it up\r\n");
    printf("radio diag\r\n");
    printf("  Dump GPIO levels and the last 16 SPI transfers, then re-initialize\r\n");
    printf("radio meshcore on|off|status\r\n");
    printf("  Enable/disable the MeshCore companion (same as the `meshcore` command)\r\n");
    printf("Numbers accept decimal, 0x<hex> and 0b<binary> forms\r\n");
}

/* ---------------------------------------------------------------- */
/* Status output                                                    */
/* ---------------------------------------------------------------- */

static void radio_cli_print_config(const Sx1262Config* config) {
    printf("Radio settings:\r\n");
    printf("\tmodem\t\t: %s\r\n", (config->modulation == Sx1262ModulationLora) ? "lora" : "fsk");
    printf("\tfreq\t\t: %lu Hz\r\n", config->frequency);
    printf("\tpower\t\t: %d dBm\r\n", config->tx_power);
    printf("\tpreamble\t: %u\r\n", config->preamble_length);
    printf("\tfixed_length\t: %u\r\n", config->fixed_length);
    printf("\tpayload_len\t: %u\r\n", config->payload_length);
    printf("\ttx_ramp\t\t: %u\r\n", config->tx_ramp);
    printf("\trx_boosted_gain\t: %u\r\n", config->rx_boosted_gain);

    if(config->modulation == Sx1262ModulationLora) {
        printf("\tsf\t\t: %u\r\n", config->lora.spreading_factor);
        printf("\tbw\t\t: %lu Hz\r\n", config->lora.bandwidth_hz);
        printf("\tcr\t\t: 4/%u\r\n", config->lora.coding_rate + 5);
        printf("\tldro\t\t: %u\r\n", config->lora.low_data_rate_optimize);
        printf("\tsync_word\t: 0x%02x\r\n", config->lora.sync_word);
        printf("\tlcrc\t\t: %u\r\n", config->lora.crc_enabled);
        printf("\timplicit\t: %u\r\n", config->lora.implicit_header);
        printf("\tiq_inverted\t: %u\r\n", config->lora.iq_inverted);
        printf("\tsymb_timeout\t: %u\r\n", config->lora.symb_num_timeout);
    } else {
        printf("\tbitrate\t\t: %lu bps\r\n", config->fsk.bit_rate);
        printf("\tdev\t\t: %lu Hz\r\n", config->fsk.frequency_deviation);
        printf("\trxbw\t\t: %lu Hz\r\n", config->fsk.rx_bandwidth);
        printf("\tshaping\t\t: %u\r\n", config->fsk.shaping);
        printf("\tpreamble_det\t: %u\r\n", config->fsk.preamble_detect);
        printf("\tsync\t\t: ");
        radio_cli_print_hex(config->fsk.sync_word, config->fsk.sync_word_len);
        printf(" (%u bytes)\r\n", config->fsk.sync_word_len);
        printf(
            "\tcrc\t\t: %u (seed 0x%04x, poly 0x%04x)\r\n",
            config->fsk.crc,
            config->fsk.crc_seed,
            config->fsk.crc_poly);
        printf("\twhitening\t: %u (seed 0x%03x)\r\n", config->fsk.whitening, config->fsk.whitening_seed);
    }
}

static void radio_cli_print_stats(RadioService* radio) {
    RadioStats stats;
    radio_service_get_stats(radio, &stats);

    static const char* state_names[] = {"idle", "rx", "tx"};
    printf("Radio state\t: %s\r\n", state_names[stats.state]);
    printf("Uptime\t\t: %lu ms\r\n", stats.uptime_ms);
    printf("Tx packets\t: %lu (%lu bytes), errors %lu\r\n", stats.tx_packets, stats.tx_bytes, stats.tx_errors);
    printf(
        "Rx packets\t: %lu (%lu bytes), crc errors %lu, header errors %lu, timeouts %lu, dropped %lu\r\n",
        stats.rx_packets,
        stats.rx_bytes,
        stats.rx_crc_errors,
        stats.rx_header_errors,
        stats.rx_timeouts,
        stats.rx_dropped);
    printf("Tx queue\t: depth %lu, drops %lu\r\n", stats.tx_queue_depth, stats.tx_queue_drops);
    printf(
        "Last packet\t: rssi %.1f dBm, snr %.2f dB, ferr %ld Hz, %lu ms ago\r\n",
        (double)stats.rssi,
        (double)stats.snr,
        stats.frequency_error,
        (unsigned long)((stats.last_rx_timestamp > 0) ? (stats.uptime_ms - stats.last_rx_timestamp) : 0));
    if(stats.noise_floor_dbm != 0) {
        printf("Noise floor\t: %d dBm\r\n", stats.noise_floor_dbm);
    } else {
        printf("Noise floor\t: not measured (run `radio noise`)\r\n");
    }
}

/* ---------------------------------------------------------------- */
/* Sub commands                                                     */
/* ---------------------------------------------------------------- */

/**
 * Measure the channel level and print it.
 *
 * Every call measures again: one number from an hour ago says nothing about the
 * channel now. The service listens for the window when nobody else is, and
 * `radio info` keeps showing the last reading until this one replaces it.
 */
static void radio_cli_command_noise(PipeSide* pipe, RadioService* radio, FuriString* args) {
    UNUSED(pipe);

    FuriString* extra = furi_string_alloc();
    bool has_extra = args_read_string_and_trim(args, extra);
    furi_string_free(extra);
    if(has_extra) {
        printf("usage: radio noise\r\n");
        return;
    }

    RadioStats stats;
    radio_service_get_stats(radio, &stats);
    if(stats.state == RadioStateTx) {
        printf("The radio is transmitting, measure once it is done\r\n");
        return;
    }

    Sx1262Status status = radio_service_noise_calibrate(radio);
    if(status != Sx1262StatusOk) {
        printf("Failed: %d\r\n", status);
        return;
    }
    printf("Measuring the channel level, listening for %u ms...\r\n", RADIO_NOISE_WINDOW_MS);

    /* The window, plus a margin for the sample that lands on the boundary. */
    furi_delay_ms(RADIO_NOISE_WINDOW_MS + 600);
    radio_service_get_stats(radio, &stats);
    if(stats.noise_floor_dbm != 0) {
        printf("Noise floor: %d dBm\r\n", stats.noise_floor_dbm);
    } else {
        printf("No reading: the radio did not listen\r\n");
    }
}

static void radio_cli_command_info(PipeSide* pipe, RadioService* radio) {
    UNUSED(pipe);
    radio_cli_print_stats(radio);

    FhssConfig fhss;
    FhssState state;
    radio_service_fhss_get_config(radio, &fhss);
    radio_service_fhss_get_state(radio, &state);
    printf(
        "FHSS\t\t: %s%s, slot %u/%u, channel %u @ %lu Hz, %lu hops\r\n",
        fhss.enabled ? "on" : "off",
        (fhss.enabled && state.running) ? (state.locked ? ", locked" : ", hunting") : "",
        state.index,
        state.sequence_length,
        state.channel,
        (unsigned long)state.frequency,
        (unsigned long)state.hops);
}

static void radio_cli_command_get(PipeSide* pipe, RadioService* radio) {
    UNUSED(pipe);

    Sx1262Config config;
    if(radio_service_get_config(radio, &config) == Sx1262StatusOk) {
        radio_cli_print_config(&config);
    } else {
        printf("Failed to read radio settings\r\n");
    }
}

static void radio_cli_print_rx_event(const RadioEvent* event) {
    printf(
        "RX #%lu ch%u %luHz %uB rssi=%.1f dBm snr=%.2f dB ferr=%ld Hz crc=%s: ",
        event->rx.sequence,
        event->rx.channel,
        (unsigned long)event->rx.frequency,
        (unsigned int)event->rx.length,
        (double)event->rx.rssi,
        (double)event->rx.snr,
        event->rx.frequency_error,
        event->rx.crc_ok ? "ok" : "bad");
    radio_cli_print_hex(event->rx.data, event->rx.length);
    printf("\r\n");
}

static void radio_cli_monitor_callback(const void* message, void* context) {
    FuriMessageQueue* queue = context;
    furi_message_queue_put(queue, message, 0);
}

/** Listen until Ctrl+C, the timeout or (with single) the first packet */
static void radio_cli_command_rx_monitor(
    PipeSide* pipe,
    RadioService* radio,
    uint32_t timeout_ms,
    bool single) {
    FuriMessageQueue* queue = furi_message_queue_alloc(RADIO_CLI_MONITOR_QUEUE_LEN, sizeof(RadioEvent));
    FuriPubSub* pubsub = radio_service_get_event_pubsub(radio);
    FuriPubSubSubscription* subscription = furi_pubsub_subscribe(pubsub, radio_cli_monitor_callback, queue);

    if(radio_service_rx_start(radio, timeout_ms, single) != Sx1262StatusOk) {
        printf("Failed to start reception\r\n");
        furi_pubsub_unsubscribe(pubsub, subscription);
        furi_message_queue_free(queue);
        return;
    }

    if(timeout_ms > 0) {
        printf("Receiving for %lu ms, press Ctrl+C to stop\r\n", timeout_ms);
    } else {
        printf("Receiving, press Ctrl+C to stop\r\n");
    }

    const uint32_t start_time = furi_get_tick();
    bool packet_received = false;
    bool timed_out = false;

    RadioEvent event;
    while(!cli_is_pipe_broken_or_is_etx_next_char(pipe)) {
        if(furi_message_queue_get(queue, &event, 100) == FuriStatusOk) {
            if(event.type == RadioEventPacketReceived) {
                radio_cli_print_rx_event(&event);
                packet_received = true;
            }
        }

        if(single && packet_received) {
            break;
        }
        if(timeout_ms > 0 && (furi_get_tick() - start_time) >= timeout_ms) {
            timed_out = true;
            break;
        }
    }

    radio_service_rx_stop(radio);
    furi_pubsub_unsubscribe(pubsub, subscription);
    furi_message_queue_free(queue);

    if(timed_out) {
        printf("Reception timed out\r\n");
    }
    printf("Stopped\r\n");
}

static void radio_cli_command_rx(PipeSide* pipe, RadioService* radio, FuriString* args) {
    FuriString* subcommand = furi_string_alloc();

    if(!args_read_string_and_trim(args, subcommand)) {
        furi_string_free(subcommand);
        radio_cli_command_rx_monitor(pipe, radio, 0, false);
        return;
    }

    if(furi_string_equal_str(subcommand, "start")) {
        uint32_t timeout_ms = 0;
        bool single = false;
        FuriString* word = furi_string_alloc();
        while(args_read_string_and_trim(args, word)) {
            if(furi_string_equal_str(word, "single")) {
                single = true;
            } else {
                uint32_t value;
                if(radio_cli_parse_u32(word, &value)) {
                    timeout_ms = value;
                }
            }
        }
        furi_string_free(word);

        radio_cli_command_rx_monitor(pipe, radio, timeout_ms, single);
    } else if(furi_string_equal_str(subcommand, "stop")) {
        Sx1262Status status = radio_service_rx_stop(radio);
        printf((status == Sx1262StatusOk) ? "OK\r\n" : "Failed: %d\r\n", status);
    } else {
        radio_cli_print_usage();
    }

    furi_string_free(subcommand);
}

static void radio_cli_command_send(PipeSide* pipe, RadioService* radio, FuriString* args) {
    UNUSED(pipe);

    uint8_t data[SX1262_MAX_PAYLOAD];
    size_t len = 0;

    if(!radio_cli_parse_hex(args, data, sizeof(data), &len)) {
        printf("Usage: radio send <hex>\r\n");
        return;
    }

    FuriMessageQueue* queue = furi_message_queue_alloc(RADIO_CLI_MONITOR_QUEUE_LEN, sizeof(RadioEvent));
    FuriPubSub* pubsub = radio_service_get_event_pubsub(radio);
    FuriPubSubSubscription* subscription = furi_pubsub_subscribe(pubsub, radio_cli_monitor_callback, queue);

    uint32_t queue_depth = 0;
    Sx1262Status status = radio_service_send(radio, data, len, RADIO_CLI_TX_ID_AUTO, 0, &queue_depth);
    if(status != Sx1262StatusOk) {
        printf("Failed to send: %d\r\n", status);
        furi_pubsub_unsubscribe(pubsub, subscription);
        furi_message_queue_free(queue);
        return;
    }
    printf("Queued %u bytes (depth %lu)\r\n", (unsigned int)len, queue_depth);

    RadioEvent event;
    bool confirmed = false;
    while(furi_message_queue_get(queue, &event, 15000) == FuriStatusOk) {
        if(event.type == RadioEventPacketSent && event.tx.tx_id == RADIO_CLI_TX_ID_AUTO) {
            if(event.tx.status == Sx1262StatusOk) {
                printf("Tx done, airtime %lu us\r\n", event.tx.airtime_us);
            } else {
                printf("Tx failed: %d\r\n", event.tx.status);
            }
            confirmed = true;
            break;
        }
    }
    if(!confirmed) {
        printf("No Tx confirmation\r\n");
    }

    furi_pubsub_unsubscribe(pubsub, subscription);
    furi_message_queue_free(queue);
}

static void radio_cli_regs_read(RadioService* radio, uint32_t address, FuriString* args) {
    uint32_t length = 1;
    radio_cli_parse_u32(args, &length);

    if(length == 0 || length > 64) {
        printf("Length must be 1..64\r\n");
        return;
    }

    uint8_t data[64];
    Sx1262Status status = radio_service_register_read(radio, (uint16_t)address, data, length);
    if(status != Sx1262StatusOk) {
        printf("Failed: %d\r\n", status);
        return;
    }

    for(uint32_t i = 0; i < length; i++) {
        if((i % 16) == 0) printf("\r\n0x%04lx: ", address + i);
        printf("%02x ", data[i]);
    }
    printf("\r\n");
}

static void radio_cli_command_regs(RadioService* radio, FuriString* args) {
    FuriString* action = furi_string_alloc();
    uint32_t address;

    do {
        if(!args_read_string_and_trim(args, action)) break;
        if(!radio_cli_parse_u32(args, &address)) break;

        if(furi_string_equal_str(action, "read")) {
            radio_cli_regs_read(radio, address, args);
        } else if(furi_string_equal_str(action, "write")) {
            uint8_t data[64];
            size_t len = 0;
            if(!radio_cli_parse_hex(args, data, sizeof(data), &len)) {
                printf("Usage: radio regs write <addr> <hex>\r\n");
                break;
            }
            Sx1262Status status = radio_service_register_write(radio, (uint16_t)address, data, len);
            printf((status == Sx1262StatusOk) ? "OK\r\n" : "Failed: %d\r\n", status);
        } else {
            printf("Usage: radio regs read <addr> [len] | radio regs write <addr> <hex>\r\n");
        }
    } while(false);

    furi_string_free(action);
}

static void radio_cli_test_start(RadioService* radio, bool preamble) {
    Sx1262Status status =
        preamble ? radio_service_tx_test_preamble(radio) : radio_service_tx_test_wave(radio);

    if(status != Sx1262StatusOk) {
        printf("Failed: %d\r\n", status);
        return;
    }

    if(preamble) {
        printf("Infinite preamble on, `radio test stop` to end it\r\n");
    } else {
        printf("Unmodulated carrier on, `radio test stop` to end it\r\n");
    }
}

static void radio_cli_command_test(RadioService* radio, FuriString* args) {
    FuriString* action = furi_string_alloc();

    do {
        if(!args_read_string_and_trim(args, action)) {
            printf("Usage: radio test <cw|preamble|stop>\r\n");
            break;
        }

        if(furi_string_equal_str(action, "cw")) {
            radio_cli_test_start(radio, false);
        } else if(furi_string_equal_str(action, "preamble")) {
            radio_cli_test_start(radio, true);
        } else if(furi_string_equal_str(action, "stop")) {
            Sx1262Status status = radio_service_test_stop(radio);
            printf((status == Sx1262StatusOk) ? "Stopped\r\n" : "Failed: %d\r\n", status);
        } else {
            printf("Usage: radio test <cw|preamble|stop>\r\n");
        }
    } while(false);

    furi_string_free(action);
}

static void radio_cli_diag(RadioService* radio) {
    radio_bus_diag();
    /* the probe sequence uses raw SPI and leaves its own settings behind,
     * bring the chip back to the active configuration */
    Sx1262Status status = radio_service_reset(radio);
    printf("Diagnostics written to the log\r\n");
    printf("Radio re-initialized%s\r\n", (status == Sx1262StatusOk) ? "" : " with errors");
}

/* ---------------------------------------------------------------- */
/* Entry point                                                      */
/* ---------------------------------------------------------------- */

void radio_cli(PipeSide* pipe, FuriString* args, void* context) {
    UNUSED(context);

    RadioService* radio = furi_record_open(RECORD_RADIO);

    FuriString* subcommand = furi_string_alloc();
    do {
        if(!args_read_string_and_trim(args, subcommand)) {
            radio_cli_print_usage();
            break;
        }

        if(furi_string_equal_str(subcommand, "meshcore")) {
            cli_command_meshcore(pipe, args, NULL);
            break;
        }

        if(meshcore_is_enabled()) {
            printf("MeshCore is enabled; the modem is owned by MeshCore\r\n");
            printf("Run `meshcore off` in the main CLI to return to direct radio control\r\n");
            break;
        }

        if(furi_string_equal_str(subcommand, "info")) {
            radio_cli_command_info(pipe, radio);
        } else if(furi_string_equal_str(subcommand, "get")) {
            radio_cli_command_get(pipe, radio);
        } else if(furi_string_equal_str(subcommand, "set")) {
            radio_cli_command_set(pipe, radio, args);
        } else if(furi_string_equal_str(subcommand, "send")) {
            radio_cli_command_send(pipe, radio, args);
        } else if(furi_string_equal_str(subcommand, "rx")) {
            radio_cli_command_rx(pipe, radio, args);
        } else if(furi_string_equal_str(subcommand, "regs")) {
            radio_cli_command_regs(radio, args);
        } else if(furi_string_equal_str(subcommand, "test")) {
            radio_cli_command_test(radio, args);
        } else if(furi_string_equal_str(subcommand, "fhss")) {
            radio_cli_command_fhss(pipe, radio, args);
        } else if(furi_string_equal_str(subcommand, "noise")) {
            radio_cli_command_noise(pipe, radio, args);
        } else if(furi_string_equal_str(subcommand, "frontend")) {
            radio_cli_command_frontend(pipe, radio, args);
        } else if(furi_string_equal_str(subcommand, "reset")) {
            Sx1262Status status = radio_service_reset(radio);
            printf((status == Sx1262StatusOk) ? "OK\r\n" : "Failed: %d\r\n", status);
        } else if(furi_string_equal_str(subcommand, "sleep")) {
            Sx1262Status status = radio_service_sleep(radio);
            printf((status == Sx1262StatusOk) ? "OK\r\n" : "Failed: %d\r\n", status);
        } else if(furi_string_equal_str(subcommand, "diag")) {
            radio_cli_diag(radio);
        } else {
            radio_cli_print_usage();
        }
    } while(false);

    furi_string_free(subcommand);
    furi_record_close(RECORD_RADIO);
}

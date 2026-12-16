/**
 * @file radio.c
 * @brief Radio service: owns the SX1262, executes commands, publishes events
 *
 * The service is split into modules:
 *   radio.c        - service thread, command dispatch, interrupt entry point
 *   radio_config.c - board defaults
 *   radio_tx.c     - Tx queue and transmission results
 *   radio_rx.c     - reception and received packets
 */
#include "radio_i.h"

#include <furi_hal.h>
#include <furi_hal_gpio.h>

/* ---------------------------------------------------------------- */
/* Events and state                                                 */
/* ---------------------------------------------------------------- */

void radio_service_publish(RadioService* instance, RadioEvent* event) {
    furi_pubsub_publish(instance->pubsub, event);
}

void radio_service_set_state(RadioService* instance, RadioState state) {
    if(instance->state == state) {
        return;
    }

    instance->state = state;

    RadioEvent event = {
        .type = RadioEventStateChanged,
        .timestamp_ms = furi_get_tick(),
        .state = state,
    };
    radio_service_publish(instance, &event);
}

void radio_service_clear_activity(RadioService* instance) {
    radio_fhss_stop(instance);
    /* a new configuration is a new channel: measure the floor again */
    radio_noise_restart(&instance->noise);
    instance->noise_probe = false;

    instance->rx_enabled = false;
    instance->tx_count = 0;
    instance->tx_head = 0;
    instance->tx_tail = 0;
    instance->tx_active = false;
    instance->test_mode = false;
    radio_service_set_state(instance, RadioStateIdle);
    radio_frontend_set_tx(false);
    radio_frontend_set_rx(false);
}

/* ---------------------------------------------------------------- */
/* Command handlers                                                 */
/* ---------------------------------------------------------------- */

/** Program the chip: board options and the antenna-to-chip power mapping, one place */
static Sx1262Status radio_service_apply_to_chip(RadioService* instance, const Sx1262Config* config) {
    Sx1262Config chip;
    radio_service_config_to_chip(config, &chip);
    return sx1262_apply_config(instance->radio, &chip);
}

static void radio_service_cmd_configure(RadioService* instance, RadioCommand* command) {
    radio_service_clear_activity(instance);

    radio_service_apply_board_config(&command->config);
    if(!radio_service_config_within_board_limits(&command->config)) {
        command->status = Sx1262StatusInvalidParameter;
        return;
    }
    command->status = radio_service_apply_to_chip(instance, &command->config);
    if(command->status == Sx1262StatusOk) {
        instance->config = command->config;
        /* the board filters follow the carrier */
        radio_frontend_set_frequency(command->config.frequency);
    }
}

static void radio_service_cmd_send(RadioService* instance, RadioCommand* command) {
    if(instance->test_mode) {
        /* a test transmission owns the PA, sending would restart the chip */
        command->status = Sx1262StatusBusy;
        return;
    }

    radio_service_tx_queue_push(instance, command);
    command->send.queue_depth = instance->tx_count;
    command->status = Sx1262StatusOk;

    if(instance->fhss_config.enabled) {
        /* the hop engine transmits the queue, one packet per slot */
        radio_fhss_start(instance);
    } else if(!instance->tx_active) {
        radio_service_start_next_tx(instance);
    }
}

static void radio_service_cmd_rx_start(RadioService* instance, RadioCommand* command) {
    if(instance->test_mode) {
        command->status = Sx1262StatusBusy;
        return;
    }

    instance->rx_enabled = true;
    instance->rx_single = command->rx_start.single;
    instance->rx_timeout_ms = command->rx_start.timeout_ms;
    command->status = Sx1262StatusOk;

    if(instance->fhss_config.enabled) {
        /* hopping owns the timing: the receiver listens continuously and the
         * hops are driven by the packets, so no chip timeout is armed */
        instance->rx_timeout_ms = 0;
        instance->rx_single = false;
        radio_fhss_start(instance);
        radio_service_set_state(instance, RadioStateRx);
        return;
    }

    if(instance->state != RadioStateTx) {
        command->status = radio_service_start_rx(instance);
    }
}

static void radio_service_cmd_rx_stop(RadioService* instance, RadioCommand* command) {
    instance->rx_enabled = false;
    radio_fhss_stop(instance);

    if(instance->state == RadioStateRx) {
        command->status = sx1262_standby(instance->radio);
        radio_service_set_state(instance, RadioStateIdle);
    } else {
        command->status = Sx1262StatusOk;
    }
}

static void radio_service_cmd_reset(RadioService* instance, RadioCommand* command) {
    command->status = sx1262_init(instance->radio);
    if(command->status == Sx1262StatusOk) {
        command->status = radio_service_apply_to_chip(instance, &instance->config);
        if(command->status == Sx1262StatusOk) {
            radio_frontend_set_frequency(instance->config.frequency);
        }
    }
    radio_service_clear_activity(instance);
}

static void radio_service_cmd_sleep(RadioService* instance, RadioCommand* command) {
    radio_service_clear_activity(instance);
    command->status = sx1262_sleep(instance->radio);
}

static void radio_service_cmd_test_start(RadioService* instance, RadioCommand* command) {
    radio_service_clear_activity(instance);

    /* A test transmission goes out through the front-end like any other */
    radio_frontend_set_tx(true);
    command->status = command->test.preamble ? sx1262_set_tx_infinite_preamble(instance->radio) :
                                               sx1262_set_tx_continuous_wave(instance->radio);
    if(command->status == Sx1262StatusOk) {
        instance->test_mode = true;
        radio_service_set_state(instance, RadioStateTx);
    } else {
        radio_frontend_set_tx(false);
        FURI_LOG_E(RADIO_TAG, "Test transmission start failed: %d", command->status);
        radio_service_set_state(instance, RadioStateIdle);
    }
}

static void radio_service_cmd_test_stop(RadioService* instance, RadioCommand* command) {
    instance->test_mode = false;
    radio_service_set_state(instance, RadioStateIdle);
    radio_frontend_set_tx(false);
    command->status = sx1262_standby(instance->radio);
}

static void radio_service_cmd_register_access(RadioService* instance, RadioCommand* command) {
    if(command->type == RadioCommandTypeRegisterRead) {
        command->status =
            sx1262_read_register(instance->radio, command->reg.address, command->reg.data, command->reg.len);
    } else {
        command->status =
            sx1262_write_register(instance->radio, command->reg.address, command->reg.data, command->reg.len);
    }
}

static void radio_service_cmd_external_enter(RadioService* instance, RadioCommand* command) {
    if(instance->external_mode) {
        command->status = Sx1262StatusOk;
        return;
    }

    /* stop every radio-service activity before handing the chip over: the
     * companion reinitializes it through the reset line and uses the shared
     * radio_frontend owner for the receive front-end */
    radio_service_clear_activity(instance);
    furi_timer_stop(instance->noise_timer);
    sx1262_standby(instance->radio);
    furi_hal_gpio_write(&gpio_led_tx, false);

    instance->dio1_hook = command->external.hook;
    instance->dio1_hook_context = command->external.context;
    instance->external_mode = true;
    /* DIO1 stays owned by the core 0 radio service; in external mode its
     * callback forwards the edge to the mesh radio server hook, which pushes
     * a radio event token into the core 0 -> core 1 SIO FIFO. */
    command->status = Sx1262StatusOk;
}

static void radio_service_cmd_external_exit(RadioService* instance, RadioCommand* command) {
    if(!instance->external_mode) {
        command->status = Sx1262StatusOk;
        return;
    }

    instance->external_mode = false;
    instance->dio1_hook = NULL;
    instance->dio1_hook_context = NULL;

    radio_service_clear_activity(instance);
    furi_hal_gpio_write(&gpio_led_tx, false);

    Sx1262Status status = sx1262_init(instance->radio);
    if(status == Sx1262StatusOk) {
        status = radio_service_apply_to_chip(instance, &instance->config);
        if(status == Sx1262StatusOk) {
            radio_frontend_set_frequency(instance->config.frequency);
            /* External mode uses the same radio_frontend owner; re-apply the
             * cached modes and clear activity so the lines return to idle. */
            RadioFrontendState state;
            radio_frontend_get_state(&state);
            radio_frontend_set_fe_mode(state.fe_mode);
            radio_frontend_set_lna_mode(state.lna_mode);
            radio_frontend_set_rx(false);
            radio_frontend_set_tx(false);
        }
    }

    radio_noise_restart(&instance->noise);
    furi_timer_start(instance->noise_timer, furi_ms_to_ticks(RADIO_NOISE_PERIOD_MS));
    command->status = status;
}

static void radio_service_cmd_get_stats(RadioService* instance, RadioCommand* command) {
    instance->stats.state = instance->state;
    instance->stats.uptime_ms = furi_get_tick();
    instance->stats.tx_queue_depth = instance->tx_count;
    if(instance->fhss_running || instance->fhss_config.enabled) {
        instance->stats.fhss_index = instance->fhss_index;
        instance->stats.fhss_channel = instance->fhss_channel;
        instance->stats.fhss_frequency = instance->fhss_frequency;
        instance->stats.fhss_hops = instance->fhss_hops;
        instance->stats.fhss_locked = instance->fhss_locked;
    } else {
        instance->stats.fhss_index = 0;
        instance->stats.fhss_channel = 0xFF;
        instance->stats.fhss_frequency = sx1262_get_config(instance->radio)->frequency;
        instance->stats.fhss_hops = 0;
        instance->stats.fhss_locked = false;
    }
    command->stats = instance->stats;
    command->status = Sx1262StatusOk;
}

/* ---------------------------------------------------------------- */
/* Command dispatch                                                 */
/* ---------------------------------------------------------------- */

static Sx1262Status radio_service_command_execute(RadioService* instance, RadioCommand* command) {
    switch(command->type) {
    case RadioCommandTypeConfigure:
        radio_service_cmd_configure(instance, command);
        break;

    case RadioCommandTypeGetConfig:
        command->config = instance->config;
        command->status = Sx1262StatusOk;
        break;

    case RadioCommandTypeSend:
        radio_service_cmd_send(instance, command);
        break;

    case RadioCommandTypeRxStart:
        radio_service_cmd_rx_start(instance, command);
        break;

    case RadioCommandTypeRxStop:
        radio_service_cmd_rx_stop(instance, command);
        break;

    case RadioCommandTypeReset:
        radio_service_cmd_reset(instance, command);
        break;

    case RadioCommandTypeSleep:
        radio_service_cmd_sleep(instance, command);
        break;

    case RadioCommandTypeTestStart:
        radio_service_cmd_test_start(instance, command);
        break;

    case RadioCommandTypeTestStop:
        radio_service_cmd_test_stop(instance, command);
        break;

    case RadioCommandTypeRegisterRead:
    case RadioCommandTypeRegisterWrite:
        radio_service_cmd_register_access(instance, command);
        break;

    case RadioCommandTypeGetStats:
        radio_service_cmd_get_stats(instance, command);
        break;

    case RadioCommandTypeNoiseCalibrate:
        /* The last reading stays visible until the new window replaces it */
        radio_noise_restart(&instance->noise);
        command->status = Sx1262StatusOk;
        /* With nobody listening the floor would never be measured, so the probe
         * listens for itself and puts the radio back when the window is done. */
        if(!instance->rx_enabled && instance->state != RadioStateRx && !instance->tx_active &&
           !instance->test_mode) {
            instance->rx_enabled = true;
            instance->rx_timeout_ms = 0;
            instance->rx_single = false;
            if(radio_service_start_rx(instance) == Sx1262StatusOk) {
                instance->noise_probe = true;
                instance->noise_probe_deadline_ms = furi_get_tick() + RADIO_NOISE_PROBE_MS;
            } else {
                instance->rx_enabled = false;
            }
        }
        break;

    case RadioCommandTypeFhssConfigure:
        command->status = radio_fhss_configure(instance, &command->fhss);
        if(command->status == Sx1262StatusOk && (instance->rx_enabled || instance->tx_count > 0)) {
            /* the schedule changed while the radio was in use: restart the
             * engine on the new one instead of leaving the radio parked */
            radio_fhss_start(instance);
        }
        break;

    case RadioCommandTypeFhssGetConfig:
        command->fhss = instance->fhss_config;
        command->status = Sx1262StatusOk;
        break;

    case RadioCommandTypeResetStats:
        memset(&instance->stats, 0, sizeof(instance->stats));
        command->status = Sx1262StatusOk;
        break;

    case RadioCommandTypeExternalEnter:
        radio_service_cmd_external_enter(instance, command);
        break;

    case RadioCommandTypeExternalExit:
        radio_service_cmd_external_exit(instance, command);
        break;

    default:
        command->status = Sx1262StatusError;
        break;
    }

    return command->status;
}

static void radio_service_command_handler(FuriEventLoopObject* object, void* context) {
    RadioService* instance = context;
    RadioCommand* command;

    if(furi_message_queue_get(object, &command, 0) != FuriStatusOk) {
        return;
    }

    /* the command lives in the caller's stack frame, results are written back */
    radio_service_command_execute(instance, command);
    api_lock_unlock(command->api_lock);
}

/* ---------------------------------------------------------------- */
/* DIO1 interrupt                                                   */
/* ---------------------------------------------------------------- */

static void radio_service_irq_callback(void* context) {
    RadioService* instance = context;
    if(instance->external_mode) {
        if(instance->dio1_hook != NULL) {
            instance->dio1_hook(instance->dio1_hook_context);
        }
        return;
    }
    furi_event_flag_set(instance->irq_flag, RADIO_EVENT_FLAG_IRQ);
}

/** Acknowledge the interrupt flags that are not part of a reception and return
 * the Rx flags that still have to be handled.
 *
 * The Rx flags stay set while the packet and its status are read: the SX1262
 * drops the packet status as soon as RX_DONE is cleared. */
static uint16_t radio_service_ack_early_flags(RadioService* instance, uint16_t irq) {
    const uint16_t early_flags = irq & (uint16_t)~RADIO_RX_IRQ_FLAGS;
    if(early_flags != 0) {
        sx1262_clear_irq_status(instance->radio, early_flags);
    }
    return irq & RADIO_RX_IRQ_FLAGS;
}

static void radio_service_irq_handler(FuriEventLoopObject* object, void* context) {
    UNUSED(object);
    RadioService* instance = context;

    furi_event_flag_clear(instance->irq_flag, RADIO_EVENT_FLAG_IRQ);
    if(instance->external_mode) {
        return;
    }

    uint16_t irq = sx1262_get_irq_status(instance->radio);
    if(irq == SX1262_IRQ_NONE) {
        return;
    }

    const uint16_t rx_flags = radio_service_ack_early_flags(instance, irq);

    if(irq & SX1262_IRQ_TX_DONE) {
        radio_service_tx_done(instance);
    } else if(irq & SX1262_IRQ_TIMEOUT) {
        radio_service_radio_timeout(instance);
        return;
    } else if(rx_flags != 0) {
        radio_service_rx_event(instance, irq);
    }

    if(rx_flags != 0) {
        sx1262_clear_irq_status(instance->radio, rx_flags);
    }
}

/** The hop timer and the received packets only wake the loop, the hop itself
 *  runs in this thread so that SPI stays serialized with the command queue and
 *  the DIO1 handler */
static void radio_service_hop_handler(FuriEventLoopObject* object, void* context) {
    UNUSED(object);
    RadioService* instance = context;

    uint32_t flags = furi_event_flag_get(instance->hop_flag);
    furi_event_flag_clear(instance->hop_flag, flags);

    if((flags & RADIO_EVENT_FLAG_HOP) != 0) {
        /* a packet arrived: the receiver follows it one hop later */
        radio_fhss_packet_hop(instance);
    } else if((flags & RADIO_EVENT_FLAG_SLOT) != 0) {
        radio_fhss_slot(instance);
    }
}

/* ---------------------------------------------------------------- */
/* Service thread                                                   */
/* ---------------------------------------------------------------- */

static RadioService* radio_service_alloc(void) {
    RadioService* instance = malloc(sizeof(RadioService));
    furi_check(instance);
    memset(instance, 0, sizeof(RadioService));

    instance->event_loop = furi_event_loop_alloc();

    instance->cmd_queue = furi_message_queue_alloc(RADIO_CMD_QUEUE_LEN, sizeof(RadioCommand*));
    furi_event_loop_subscribe_message_queue(
        instance->event_loop,
        instance->cmd_queue,
        FuriEventLoopEventIn,
        radio_service_command_handler,
        instance);

    instance->irq_flag = furi_event_flag_alloc();
    furi_event_loop_subscribe_event_flag(
        instance->event_loop,
        instance->irq_flag,
        FuriEventLoopEventIn | FuriEventLoopEventFlagEdge,
        radio_service_irq_handler,
        instance);

    instance->pubsub = furi_pubsub_alloc();

    instance->radio = sx1262_alloc(radio_bus_get());
    furi_check(instance->radio);

    radio_fhss_init(instance);
    radio_noise_init(instance);
    furi_event_loop_subscribe_event_flag(
        instance->event_loop,
        instance->hop_flag,
        FuriEventLoopEventIn | FuriEventLoopEventFlagEdge,
        radio_service_hop_handler,
        instance);

    radio_service_get_default_config(&instance->config, Sx1262ModulationLora);

    return instance;
}

static void radio_service_bringup(RadioService* instance) {
    Sx1262Status init_status = sx1262_init(instance->radio);
    if(init_status != Sx1262StatusOk) {
        FURI_LOG_E(RADIO_TAG, "SX1262 init failed: %d", init_status);
        radio_bus_diag();
        return;
    }

    if(radio_service_apply_to_chip(instance, &instance->config) == Sx1262StatusOk) {
        FURI_LOG_I(RADIO_TAG, "SX1262 initialized");
        radio_frontend_set_frequency(instance->config.frequency);
    } else {
        FURI_LOG_E(RADIO_TAG, "Default configuration failed");
        radio_bus_diag();
    }
}

int32_t radio_srv(void* context) {
    UNUSED(context);

    RadioService* instance = radio_service_alloc();

    radio_frontend_init();
    radio_service_bringup(instance);

    furi_hal_gpio_add_int_callback(&gpio_sx1262_dio1, GpioConditionRise, radio_service_irq_callback, instance);
    furi_hal_gpio_enable_int_callback(&gpio_sx1262_dio1);

    furi_record_create(RECORD_RADIO, instance);
    furi_event_loop_run(instance->event_loop);

    furi_crash("Radio service thread exited unexpectedly");
}

/* ---------------------------------------------------------------- */
/* Public API                                                       */
/* ---------------------------------------------------------------- */

static Sx1262Status radio_service_request(RadioService* instance, RadioCommand* command) {
    furi_check(instance);
    furi_check(!furi_kernel_is_irq_or_masked());

    if(instance->external_mode && command->type != RadioCommandTypeExternalEnter &&
       command->type != RadioCommandTypeExternalExit) {
        return Sx1262StatusBusy;
    }

    command->api_lock = api_lock_alloc_locked();
    RadioCommand* command_ptr = command;
    furi_check(furi_message_queue_put(instance->cmd_queue, &command_ptr, FuriWaitForever) == FuriStatusOk);
    api_lock_wait_unlock_and_free(command->api_lock);
    return command->status;
}

FuriPubSub* radio_service_get_event_pubsub(RadioService* instance) {
    furi_check(instance);
    return instance->pubsub;
}

Sx1262Status radio_service_configure(RadioService* instance, const Sx1262Config* config) {
    furi_check(config);

    RadioCommand command = {
        .type = RadioCommandTypeConfigure,
    };
    command.config = *config;
    return radio_service_request(instance, &command);
}

Sx1262Status radio_service_get_config(RadioService* instance, Sx1262Config* config) {
    furi_check(config);

    RadioCommand command = {
        .type = RadioCommandTypeGetConfig,
    };
    Sx1262Status status = radio_service_request(instance, &command);
    if(status == Sx1262StatusOk) {
        *config = command.config;
    }
    return status;
}

Sx1262Status radio_service_send(
    RadioService* instance,
    const uint8_t* data,
    size_t len,
    uint32_t tx_id,
    uint32_t timeout_ms,
    uint32_t* queue_depth) {
    furi_check(data);
    if(len == 0 || len > SX1262_MAX_PAYLOAD) {
        return Sx1262StatusInvalidParameter;
    }

    RadioCommand command = {
        .type = RadioCommandTypeSend,
    };
    command.send.len = len;
    memcpy(command.send.data, data, len);
    command.send.tx_id = tx_id;
    command.send.timeout_ms = (timeout_ms > 0) ? timeout_ms : RADIO_TX_DEFAULT_TIMEOUT_MS;

    Sx1262Status status = radio_service_request(instance, &command);
    if(status == Sx1262StatusOk && queue_depth != NULL) {
        *queue_depth = command.send.queue_depth;
    }
    return status;
}

Sx1262Status radio_service_rx_start(RadioService* instance, uint32_t timeout_ms, bool single) {
    RadioCommand command = {
        .type = RadioCommandTypeRxStart,
    };
    command.rx_start.timeout_ms = timeout_ms;
    command.rx_start.single = single;
    return radio_service_request(instance, &command);
}

Sx1262Status radio_service_rx_stop(RadioService* instance) {
    RadioCommand command = {
        .type = RadioCommandTypeRxStop,
    };
    return radio_service_request(instance, &command);
}

Sx1262Status radio_service_reset(RadioService* instance) {
    RadioCommand command = {
        .type = RadioCommandTypeReset,
    };
    return radio_service_request(instance, &command);
}

Sx1262Status radio_service_sleep(RadioService* instance) {
    RadioCommand command = {
        .type = RadioCommandTypeSleep,
    };
    return radio_service_request(instance, &command);
}

static Sx1262Status radio_service_test_start(RadioService* instance, bool preamble) {
    RadioCommand command = {
        .type = RadioCommandTypeTestStart,
        .test = {.preamble = preamble},
    };
    return radio_service_request(instance, &command);
}

Sx1262Status radio_service_tx_test_wave(RadioService* instance) {
    return radio_service_test_start(instance, false);
}

Sx1262Status radio_service_tx_test_preamble(RadioService* instance) {
    return radio_service_test_start(instance, true);
}

Sx1262Status radio_service_test_stop(RadioService* instance) {
    RadioCommand command = {
        .type = RadioCommandTypeTestStop,
    };
    return radio_service_request(instance, &command);
}

Sx1262Status radio_service_register_read(RadioService* instance, uint16_t address, uint8_t* data, size_t len) {
    furi_check(data);
    if(len == 0 || len > SX1262_MAX_PAYLOAD) {
        return Sx1262StatusInvalidParameter;
    }

    RadioCommand command = {
        .type = RadioCommandTypeRegisterRead,
    };
    command.reg.address = address;
    command.reg.len = len;

    Sx1262Status status = radio_service_request(instance, &command);
    if(status == Sx1262StatusOk) {
        memcpy(data, command.reg.data, len);
    }
    return status;
}

Sx1262Status
    radio_service_register_write(RadioService* instance, uint16_t address, const uint8_t* data, size_t len) {
    furi_check(data);
    if(len == 0 || len > SX1262_MAX_PAYLOAD) {
        return Sx1262StatusInvalidParameter;
    }

    RadioCommand command = {
        .type = RadioCommandTypeRegisterWrite,
    };
    command.reg.address = address;
    command.reg.len = len;
    memcpy(command.reg.data, data, len);
    return radio_service_request(instance, &command);
}

Sx1262Status radio_service_noise_calibrate(RadioService* instance) {
    RadioCommand command = {
        .type = RadioCommandTypeNoiseCalibrate,
    };
    return radio_service_request(instance, &command);
}

void radio_service_get_stats(RadioService* instance, RadioStats* stats) {
    furi_check(stats);

    RadioCommand command = {
        .type = RadioCommandTypeGetStats,
    };
    if(radio_service_request(instance, &command) == Sx1262StatusOk) {
        *stats = command.stats;
    } else {
        memset(stats, 0, sizeof(*stats));
    }
}

void radio_service_reset_stats(RadioService* instance) {
    RadioCommand command = {
        .type = RadioCommandTypeResetStats,
    };
    radio_service_request(instance, &command);
}

Sx1262Status radio_service_fhss_configure(RadioService* instance, const FhssConfig* config) {
    furi_check(instance);
    furi_check(config);

    RadioCommand command = {
        .type = RadioCommandTypeFhssConfigure,
    };
    command.fhss = *config;
    return radio_service_request(instance, &command);
}

void radio_service_fhss_get_config(RadioService* instance, FhssConfig* config) {
    furi_check(instance);
    furi_check(config);

    RadioCommand command = {
        .type = RadioCommandTypeFhssGetConfig,
    };
    if(radio_service_request(instance, &command) == Sx1262StatusOk) {
        *config = command.fhss;
    } else {
        fhss_config_defaults(config);
    }
}

Sx1262Status radio_service_external_enter(RadioService* instance, RadioServiceDio1Hook hook, void* context) {
    furi_check(instance);
    furi_check(hook);

    RadioCommand command = {
        .type = RadioCommandTypeExternalEnter,
    };
    command.external.hook = hook;
    command.external.context = context;
    return radio_service_request(instance, &command);
}

Sx1262Status radio_service_external_exit(RadioService* instance) {
    furi_check(instance);

    RadioCommand command = {
        .type = RadioCommandTypeExternalExit,
    };
    return radio_service_request(instance, &command);
}

bool radio_service_is_external(RadioService* instance) {
    furi_check(instance);
    return instance->external_mode;
}

void radio_service_fhss_get_state(RadioService* instance, FhssState* state) {
    furi_check(instance);
    furi_check(state);

    RadioStats stats;
    radio_service_get_stats(instance, &stats);

    state->running = instance->fhss_running;
    state->locked = stats.fhss_locked;
    state->index = stats.fhss_index;
    state->sequence_length = instance->fhss_length;
    state->channel = stats.fhss_channel;
    state->frequency = stats.fhss_frequency;
    state->hops = stats.fhss_hops;
    state->slot_ms = instance->fhss_slot_ms;
}

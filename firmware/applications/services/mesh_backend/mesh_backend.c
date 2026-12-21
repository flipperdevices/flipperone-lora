/**
 * @file mesh_backend.c
 * @brief Core 0 mesh backend service
 *
 * Owns the generic IPC mailbox handler, the third USB CDC console, the radio
 * ownership handoff, flash safety and the core 1 Arduino runtime lifecycle.
 * Protocol-specific work lives in the registered MeshBackendApp (mesh protocol,
 * later Meshtastic): prepare on core 0, run on core 1, cleanup on core 0.
 */
#include "mesh_backend.h"
#include "mesh_ipc.h"
#include "mesh_core1.h"

#include <furi.h>
#include <furi_hal.h>
#include <furi_hal_interrupt.h>
#include <furi_hal_usb_cdc.h>
#include <furi_hal_power.h>
#include <radio/radio.h>
#include <api_lock.h>

#include <string.h>

#include <hardware/structs/sio.h>
#include <hardware/sync.h>
#include <hardware/watchdog.h>
#include <pico/multicore.h>
#include <tusb.h>

#define MESH_BACKEND_TAG "MeshBackend"

#define MESH_BACKEND_CMD_QUEUE_LEN (4U)
#define MESH_BACKEND_EVENT_IPC     (1U << 0)
#define MESH_BACKEND_EVENT_CDC_RX  (1U << 1)
#define MESH_BACKEND_EVENT_CDC_TX  (1U << 2)
#define MESH_BACKEND_EVENT_CDC_PUMP (1U << 3)
#define MESH_BACKEND_EVENT_CDC_STATE (1U << 4)

#define MESH_BACKEND_CDC_TX_CHUNK_MAX (256U)

/* Core 0 IPC handlers */
extern void mesh_radio_server_dio1_hook(void* context);
extern bool mesh_radio_server_init(void);
extern void mesh_radio_server_deinit(void);
extern void mesh_radio_server_execute(MeshIpcMailbox* mailbox);

extern void mesh_fs_server_execute(MeshIpcMailbox* mailbox);
extern void mesh_fs_server_init(void);
extern void mesh_fs_server_reset(void);
extern bool mesh_fs_server_set_root(const char* root);
extern void mesh_arduino_reset_state(void);

typedef enum {
    MeshBackendCommandTypeStart,
    MeshBackendCommandTypeStop,
} MeshBackendCommandType;

typedef struct {
    MeshBackendCommandType type;
    const MeshBackendApp* app;
    FuriApiLock api_lock;
    bool ok;
} MeshBackendCommand;

struct MeshBackend {
    FuriEventLoop* event_loop;
    FuriMessageQueue* cmd_queue;
    FuriEventFlag* ipc_flag;
    FuriEventFlag* cdc_flag;
    FuriEventLoopTimer* cdc_timer;
    RadioService* radio;

    const MeshBackendApp* active_app;
    volatile bool active;
    volatile bool core1_ready;
    volatile bool core1_error;
    char error[64];

    uint32_t served_seq;
};

static volatile bool mesh_backend_global_active;

bool mesh_backend_is_active(void) {
    return mesh_backend_global_active;
}

bool mesh_backend_service_is_active(MeshBackend* instance) {
    furi_check(instance);
    return instance->active;
}

const MeshBackendApp* mesh_backend_service_active_app(MeshBackend* instance) {
    furi_check(instance);
    return instance->active_app;
}

bool mesh_backend_service_is_ready(MeshBackend* instance) {
    furi_check(instance);
    return instance->core1_ready;
}

bool mesh_backend_service_has_error(MeshBackend* instance) {
    furi_check(instance);
    return instance->core1_error;
}

const char* mesh_backend_service_get_error(MeshBackend* instance) {
    furi_check(instance);
    return instance->error;
}

/* ------------------------------------------------------------------------- *
 * CDC console pump
 * ------------------------------------------------------------------------- */

static void mesh_backend_cdc_pump(MeshBackend* instance) {
    if(!instance->active) {
        return;
    }

    const bool usb_ready = tud_ready();
    const bool host = usb_ready && tud_cdc_n_connected(MESH_CDC_IF_NUM);
    mesh_ipc_shared.host_connected = host ? 1U : 0U;
    mesh_ipc_shared.idle_mode = (uint32_t)furi_hal_power_get_idle_now();
    static uint32_t wake_divider;
    bool wake = (++wake_divider % 5U) == 0U;

    /* host -> core 1 console ring */
    if(usb_ready) {
        uint8_t rx_buf[64];
        for(unsigned int i = 0; i < 8U; i++) {
            int32_t length = furi_hal_cdc_receive(MESH_CDC_IF_NUM, rx_buf, sizeof(rx_buf));
            if(length <= 0) {
                break;
            }
            (void)mesh_ipc_ring_write(&mesh_ipc_shared.h2m, rx_buf, (uint32_t)length);
            wake = true;
        }
    }
    if(wake) {
        mesh_ipc_wake_core1();
    }

    /* core 1 console ring -> host (discard when no host is reading) */
    uint8_t tx_buf[MESH_BACKEND_CDC_TX_CHUNK_MAX];
    for(unsigned int i = 0; i < 8U; i++) {
        uint32_t available = mesh_ipc_ring_available(&mesh_ipc_shared.m2h);
        if(available == 0U) {
            break;
        }
        if(!host || !usb_ready) {
            uint8_t discard[64];
            while(mesh_ipc_ring_available(&mesh_ipc_shared.m2h) > 0U) {
                (void)mesh_ipc_ring_read(&mesh_ipc_shared.m2h, discard, sizeof(discard));
            }
            break;
        }

        uint32_t space = (uint32_t)tud_cdc_n_write_available(MESH_CDC_IF_NUM);
        if(space == 0U) {
            break;
        }
        uint32_t chunk = available;
        if(chunk > sizeof(tx_buf)) {
            chunk = sizeof(tx_buf);
        }
        if(chunk > space) {
            chunk = space;
        }
        chunk = mesh_ipc_ring_read(&mesh_ipc_shared.m2h, tx_buf, chunk);
        if(chunk == 0U) {
            break;
        }
        furi_hal_cdc_send(MESH_CDC_IF_NUM, tx_buf, (uint16_t)chunk);
    }
}

static void mesh_backend_cdc_timer_callback(void* context) {
    MeshBackend* instance = context;
    furi_event_flag_set(instance->cdc_flag, MESH_BACKEND_EVENT_CDC_PUMP);
}

static void mesh_backend_cdc_tx_done(void* context) {
    MeshBackend* instance = context;
    furi_event_flag_set(instance->cdc_flag, MESH_BACKEND_EVENT_CDC_TX | MESH_BACKEND_EVENT_CDC_PUMP);
}

static void mesh_backend_cdc_rx(void* context) {
    MeshBackend* instance = context;
    furi_event_flag_set(instance->cdc_flag, MESH_BACKEND_EVENT_CDC_RX | MESH_BACKEND_EVENT_CDC_PUMP);
}

static void mesh_backend_cdc_state(void* context, uint8_t state) {
    MeshBackend* instance = context;
    furi_event_flag_set(
        instance->cdc_flag, MESH_BACKEND_EVENT_CDC_STATE | MESH_BACKEND_EVENT_CDC_PUMP);
}

static void mesh_backend_cdc_ctrl_line(void* context, uint8_t ctrl_lines) {
    (void)ctrl_lines;
    MeshBackend* instance = context;
    furi_event_flag_set(
        instance->cdc_flag, MESH_BACKEND_EVENT_CDC_STATE | MESH_BACKEND_EVENT_CDC_PUMP);
}

static CdcCallbacks mesh_backend_cdc_callbacks = {
    mesh_backend_cdc_tx_done,
    mesh_backend_cdc_rx,
    mesh_backend_cdc_state,
    mesh_backend_cdc_ctrl_line,
    NULL,
};

static void mesh_backend_cdc_event_handler(FuriEventLoopObject* object, void* context) {
    MeshBackend* instance = context;
    (void)furi_event_flag_clear(object, 0x1FU);
    mesh_backend_cdc_pump(instance);
}

/* ------------------------------------------------------------------------- *
 * IPC mailbox processing
 * ------------------------------------------------------------------------- */

static void mesh_backend_ipc_isr(void* context) {
    MeshBackend* instance = context;

    while(multicore_fifo_rvalid()) {
        (void)sio_hw->fifo_rd;
    }
    multicore_fifo_clear_irq();
    furi_event_flag_set(instance->ipc_flag, MESH_BACKEND_EVENT_IPC);
}

static void mesh_backend_handle_mailbox(MeshBackend* instance) {
    MeshIpcMailbox* mailbox = &mesh_ipc_shared.mailbox;
    uint32_t seq = mailbox->req_seq;
    if(seq == instance->served_seq || seq == 0U) {
        return;
    }
    __dmb();
    instance->served_seq = seq;

    uint32_t op = mailbox->op;
    bool reboot_after = false;
    bool custom_response = false;
    int32_t result = 0;
    uint32_t response_len = 0;

    switch(op) {
    case MeshIpcOpPing:
        result = 0;
        break;

    case MeshIpcOpRadio:
        mesh_radio_server_execute(mailbox);
        custom_response = true;
        break;

    case MeshIpcOpFs:
        mesh_fs_server_execute(mailbox);
        custom_response = true;
        break;

    case MeshIpcOpCore1Ready:
        instance->core1_ready = true;
        instance->core1_error = false;
        instance->error[0] = '\0';
        result = 0;
        break;

    case MeshIpcOpCore1Error:
        instance->core1_ready = false;
        instance->core1_error = true;
        /* core 1 idles in WFI after reporting the failure; it no longer
         * fetches from flash, so flash safety must not wait for it to park */
        mesh_ipc_shared.core1_running = 0U;
        if(mesh_ipc_shared.core1_message[0] != '\0') {
            strncpy(instance->error, mesh_ipc_shared.core1_message, sizeof(instance->error) - 1);
            instance->error[sizeof(instance->error) - 1] = '\0';
        } else {
            strncpy(instance->error, mailbox->path, sizeof(instance->error) - 1);
            instance->error[sizeof(instance->error) - 1] = '\0';
        }
        result = 0;
        break;

    case MeshIpcOpSystemReboot:
        result = 0;
        reboot_after = true;
        break;

    default:
        result = -1;
        break;
    }

    if(!custom_response) {
        mailbox->result = result;
        mailbox->resp_len = response_len;
    }
    __dmb();
    mailbox->resp_seq = seq;
    __sev();

    if(reboot_after) {
        FURI_LOG_I(MESH_BACKEND_TAG, "Mesh backend requested reboot");
        watchdog_reboot(0, 0, 100);
        while(1) {
            tight_loop_contents();
        }
    }
}

static void mesh_backend_ipc_event_handler(FuriEventLoopObject* object, void* context) {
    MeshBackend* instance = context;
    (void)furi_event_flag_clear(object, MESH_BACKEND_EVENT_IPC);
    if(!instance->active) {
        return;
    }
    mesh_backend_handle_mailbox(instance);
}

/* ------------------------------------------------------------------------- *
 * Service commands
 * ------------------------------------------------------------------------- */

static void mesh_backend_service_cmd_start(MeshBackend* instance, const MeshBackendApp* app) {
    if(instance->active) {
        return;
    }

    instance->core1_error = false;
    instance->error[0] = '\0';
    if((app == NULL) || (app->run == NULL) || (app->name == NULL)) {
        strncpy(instance->error, "invalid mesh app", sizeof(instance->error) - 1);
        instance->core1_error = true;
        return;
    }

    mesh_ipc_reset();
    mesh_fs_server_init();
    if(!mesh_fs_server_set_root(app->fs_root)) {
        FURI_LOG_E(MESH_BACKEND_TAG, "%s has an invalid filesystem root", app->name);
        snprintf(instance->error, sizeof(instance->error), "%s invalid fs root", app->name);
        instance->core1_error = true;
        return;
    }
    instance->served_seq = 0;
    instance->core1_ready = false;

    if(app->uses_radio) {
        Sx1262Status radio_status =
            radio_service_external_enter(instance->radio, mesh_radio_server_dio1_hook, instance);
        if(radio_status != Sx1262StatusOk) {
            FURI_LOG_E(MESH_BACKEND_TAG, "Radio handoff failed: %d", radio_status);
            strncpy(instance->error, "radio handoff failed", sizeof(instance->error) - 1);
            instance->core1_error = true;
            (void)mesh_fs_server_set_root(NULL);
            return;
        }

        if(!mesh_radio_server_init()) {
            FURI_LOG_E(MESH_BACKEND_TAG, "Radio driver allocation failed");
            strncpy(instance->error, "radio driver allocation failed", sizeof(instance->error) - 1);
            instance->core1_error = true;
            (void)radio_service_external_exit(instance->radio);
            (void)mesh_fs_server_set_root(NULL);
            return;
        }
    }

    if((app->prepare != NULL) && !app->prepare()) {
        FURI_LOG_E(MESH_BACKEND_TAG, "%s prepare failed", app->name);
        snprintf(instance->error, sizeof(instance->error), "%s prepare failed", app->name);
        instance->core1_error = true;
        if(app->uses_radio) {
            mesh_radio_server_deinit();
            (void)radio_service_external_exit(instance->radio);
        }
        (void)mesh_fs_server_set_root(NULL);
        return;
    }

    /* Drop stale bytes from a previous session before core 1 starts */
    uint8_t discard[64];
    while(furi_hal_cdc_receive(MESH_CDC_IF_NUM, discard, sizeof(discard)) > 0) {
    }

    /* Enable before launching core 1: its first IPC requests arrive while
     * this command handler is still returning to the event loop. */
    instance->active_app = app;
    instance->active = true;
    mesh_backend_global_active = true;
    mesh_arduino_reset_state();
    mesh_core1_launch(app->run);

    furi_event_loop_timer_start(instance->cdc_timer, 1);
}

static void mesh_backend_service_cmd_stop(MeshBackend* instance) {
    if(!instance->active) {
        return;
    }

    mesh_backend_global_active = false;
    instance->active = false;
    furi_event_loop_timer_stop(instance->cdc_timer);

    mesh_core1_reset();
    mesh_fs_server_reset();

    const MeshBackendApp* app = instance->active_app;
    if((app != NULL) && (app->cleanup != NULL)) {
        app->cleanup();
    }

    if((app != NULL) && app->uses_radio) {
        mesh_radio_server_deinit();
        Sx1262Status status = radio_service_external_exit(instance->radio);
        if(status != Sx1262StatusOk) {
            FURI_LOG_E(MESH_BACKEND_TAG, "Radio restore failed: %d", status);
            strncpy(instance->error, "radio restore failed", sizeof(instance->error) - 1);
            instance->core1_error = true;
        }
    }

    mesh_ipc_reset();
    instance->served_seq = 0;
    instance->core1_ready = false;
    instance->active_app = NULL;
}

static void mesh_backend_service_command_handler(FuriEventLoopObject* object, void* context) {
    MeshBackend* instance = context;
    MeshBackendCommand* command = NULL;
    if(furi_message_queue_get(object, &command, 0) != FuriStatusOk) {
        return;
    }

    switch(command->type) {
    case MeshBackendCommandTypeStart:
        mesh_backend_service_cmd_start(instance, command->app);
        command->ok = instance->active && (instance->active_app == command->app);
        break;
    case MeshBackendCommandTypeStop:
        mesh_backend_service_cmd_stop(instance);
        command->ok = !instance->active;
        break;
    default:
        command->ok = false;
        break;
    }

    api_lock_unlock(command->api_lock);
}

static bool mesh_backend_service_request(
    MeshBackend* instance,
    MeshBackendCommandType type,
    const MeshBackendApp* app) {
    MeshBackendCommand local = {
        .type = type,
        .app = app,
        .api_lock = api_lock_alloc_locked(),
        .ok = false,
    };
    /* The queue stores a pointer to this request so the handler can write the
     * result back before unlocking the API lock.  The stack frame stays alive
     * until api_lock_wait_unlock_and_free() returns. */
    MeshBackendCommand* command = &local;
    furi_check(
        furi_message_queue_put(instance->cmd_queue, &command, FuriWaitForever) == FuriStatusOk);
    api_lock_wait_unlock_and_free(local.api_lock);
    return local.ok;
}

bool mesh_backend_service_start(MeshBackend* instance, const MeshBackendApp* app) {
    furi_check(instance);
    if(!mesh_backend_service_request(instance, MeshBackendCommandTypeStart, app)) {
        return false;
    }
    /* a stop during the protocol setup leaks what the setup allocated: return once core 1 is up */
    const uint32_t start = furi_get_tick();
    while(!instance->core1_ready && !instance->core1_error && (furi_get_tick() - start < 30000U)) {
        furi_delay_ms(10);
    }
    return true;
}

bool mesh_backend_service_stop(MeshBackend* instance) {
    furi_check(instance);
    return mesh_backend_service_request(instance, MeshBackendCommandTypeStop, NULL);
}

/* ------------------------------------------------------------------------- *
 * Service thread
 * ------------------------------------------------------------------------- */

static MeshBackend* mesh_backend_service_alloc(void) {
    MeshBackend* instance = malloc(sizeof(MeshBackend));
    furi_check(instance);
    memset(instance, 0, sizeof(MeshBackend));

    instance->event_loop = furi_event_loop_alloc();

    instance->cmd_queue = furi_message_queue_alloc(MESH_BACKEND_CMD_QUEUE_LEN, sizeof(MeshBackendCommand*));
    furi_event_loop_subscribe_message_queue(
        instance->event_loop,
        instance->cmd_queue,
        FuriEventLoopEventIn,
        mesh_backend_service_command_handler,
        instance);

    instance->ipc_flag = furi_event_flag_alloc();
    furi_event_loop_subscribe_event_flag(
        instance->event_loop,
        instance->ipc_flag,
        FuriEventLoopEventIn | FuriEventLoopEventFlagEdge,
        mesh_backend_ipc_event_handler,
        instance);

    instance->cdc_flag = furi_event_flag_alloc();
    furi_event_loop_subscribe_event_flag(
        instance->event_loop,
        instance->cdc_flag,
        FuriEventLoopEventIn | FuriEventLoopEventFlagEdge,
        mesh_backend_cdc_event_handler,
        instance);

    instance->cdc_timer = furi_event_loop_timer_alloc(
        instance->event_loop, mesh_backend_cdc_timer_callback, FuriEventLoopTimerTypePeriodic, instance);

    return instance;
}

int32_t mesh_backend_srv(void* context) {
    UNUSED(context);

    MeshBackend* instance = mesh_backend_service_alloc();

    /* The radio service owns the chip until a mesh protocol starts */
    instance->radio = furi_record_open(RECORD_RADIO);

    furi_hal_interrupt_set_isr_ex(
        FuriHalInterruptIdSioFifo, FuriHalInterruptPriorityNormal, mesh_backend_ipc_isr, instance);

    furi_hal_usb_cdc_init();
    furi_hal_cdc_set_callbacks(MESH_CDC_IF_NUM, &mesh_backend_cdc_callbacks, instance);

    furi_record_create(RECORD_MESH_BACKEND, instance);
    furi_event_loop_run(instance->event_loop);

    furi_crash("Mesh backend service thread exited unexpectedly");
}

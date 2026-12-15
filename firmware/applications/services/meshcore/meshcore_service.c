/**
 * @file meshcore_service.c
 * @brief Core 0 service for the MeshCore companion
 *
 * Owns the MeshCore USB CDC interface, the IPC mailbox handler, the radio
 * ownership handoff and the core 1 lifecycle.  All hardware operations the
 * companion needs (SPI/GPIO/radio front-end, filesystem on flash, reboot) are
 * executed here on core 0 from the IPC mailbox.
 */
#include "meshcore.h"
#include "meshcore_ipc.h"

#include <furi.h>
#include <furi_hal.h>
#include <furi_hal_interrupt.h>
#include <furi_hal_usb_cdc.h>
#include <radio/radio.h>
#include <api_lock.h>

#include <string.h>

#include <hardware/structs/sio.h>
#include <hardware/sync.h>
#include <hardware/watchdog.h>
#include <pico/multicore.h>
#include <tusb.h>

#define MESHCORE_TAG "MeshcoreSrv"

#define MESHCORE_CMD_QUEUE_LEN (4U)
#define MESHCORE_EVENT_IPC     (1U << 0)
#define MESHCORE_EVENT_CDC_RX  (1U << 1)
#define MESHCORE_EVENT_CDC_TX  (1U << 2)
#define MESHCORE_EVENT_CDC_PUMP (1U << 3)
#define MESHCORE_EVENT_CDC_STATE (1U << 4)

#define MESHCORE_CDC_TX_CHUNK_MAX (256U)

/* Core 1 app / bootstrap */
extern bool meshcore_app_prepare(void);
extern void meshcore_app_cleanup(void);
extern void meshcore_core1_launch(void);
extern void meshcore_core1_reset(void);

/* Core 0 IPC handlers */
extern void meshcore_radio_server_gpio_mode(int32_t pin, int32_t mode);
extern void meshcore_radio_server_gpio_write(int32_t pin, int32_t value);
extern int32_t meshcore_radio_server_gpio_read(int32_t pin);
extern void meshcore_radio_server_dio1_hook(void* context);
extern bool meshcore_radio_server_init(void);
extern void meshcore_radio_server_deinit(void);
extern void meshcore_radio_server_execute(MeshcoreIpcMailbox* mailbox);

extern void meshcore_fs_server_execute(MeshcoreIpcMailbox* mailbox);
extern void meshcore_fs_server_init(void);
extern void meshcore_fs_server_reset(void);

typedef enum {
    MeshcoreCommandTypeEnable,
    MeshcoreCommandTypeDisable,
} MeshcoreCommandType;

typedef struct {
    MeshcoreCommandType type;
    FuriApiLock api_lock;
    bool ok;
} MeshcoreCommand;

struct MeshcoreService {
    FuriEventLoop* event_loop;
    FuriMessageQueue* cmd_queue;
    FuriEventFlag* ipc_flag;
    FuriEventFlag* cdc_flag;
    FuriEventLoopTimer* cdc_timer;
    RadioService* radio;

    volatile bool enabled;
    volatile bool core1_ready;
    volatile bool core1_error;
    char error[64];

    uint32_t served_seq;
};

static volatile bool meshcore_global_enabled;

bool meshcore_is_enabled(void) {
    return meshcore_global_enabled;
}

bool meshcore_service_is_enabled(MeshcoreService* instance) {
    furi_check(instance);
    return instance->enabled;
}

bool meshcore_service_is_ready(MeshcoreService* instance) {
    furi_check(instance);
    return instance->core1_ready;
}

bool meshcore_service_has_error(MeshcoreService* instance) {
    furi_check(instance);
    return instance->core1_error;
}

const char* meshcore_service_get_error(MeshcoreService* instance) {
    furi_check(instance);
    return instance->error;
}

/* ------------------------------------------------------------------------- *
 * CDC console pump
 * ------------------------------------------------------------------------- */

static void meshcore_cdc_pump(MeshcoreService* instance) {
    if(!instance->enabled) {
        return;
    }

    const bool usb_ready = tud_ready();
    const bool host = usb_ready && tud_cdc_n_connected(MESHCORE_CDC_IF_NUM);

    /* host -> MeshCore ring */
    if(usb_ready) {
        uint8_t rx_buf[64];
        for(unsigned int i = 0; i < 8U; i++) {
            int32_t length = furi_hal_cdc_receive(MESHCORE_CDC_IF_NUM, rx_buf, sizeof(rx_buf));
            if(length <= 0) {
                break;
            }
            (void)meshcore_ring_write(&meshcore_ipc_shared.h2m, rx_buf, (uint32_t)length);
        }
    }

    /* MeshCore ring -> host (discard when no host is reading) */
    uint8_t tx_buf[MESHCORE_CDC_TX_CHUNK_MAX];
    for(unsigned int i = 0; i < 8U; i++) {
        uint32_t available = meshcore_ring_available(&meshcore_ipc_shared.m2h);
        if(available == 0U) {
            break;
        }
        if(!host || !usb_ready) {
            uint8_t discard[64];
            while(meshcore_ring_available(&meshcore_ipc_shared.m2h) > 0U) {
                (void)meshcore_ring_read(&meshcore_ipc_shared.m2h, discard, sizeof(discard));
            }
            break;
        }

        uint32_t space = (uint32_t)tud_cdc_n_write_available(MESHCORE_CDC_IF_NUM);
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
        chunk = meshcore_ring_read(&meshcore_ipc_shared.m2h, tx_buf, chunk);
        if(chunk == 0U) {
            break;
        }
        furi_hal_cdc_send(MESHCORE_CDC_IF_NUM, tx_buf, (uint16_t)chunk);
    }
}

static void meshcore_cdc_timer_callback(void* context) {
    MeshcoreService* instance = context;
    furi_event_flag_set(instance->cdc_flag, MESHCORE_EVENT_CDC_PUMP);
}

static void meshcore_cdc_tx_done(void* context) {
    MeshcoreService* instance = context;
    furi_event_flag_set(instance->cdc_flag, MESHCORE_EVENT_CDC_TX | MESHCORE_EVENT_CDC_PUMP);
}

static void meshcore_cdc_rx(void* context) {
    MeshcoreService* instance = context;
    furi_event_flag_set(instance->cdc_flag, MESHCORE_EVENT_CDC_RX | MESHCORE_EVENT_CDC_PUMP);
}

static void meshcore_cdc_state(void* context, uint8_t state) {
    MeshcoreService* instance = context;
    furi_event_flag_set(instance->cdc_flag, MESHCORE_EVENT_CDC_STATE | MESHCORE_EVENT_CDC_PUMP);
}

static void meshcore_cdc_ctrl_line(void* context, uint8_t ctrl_lines) {
    (void)ctrl_lines;
    MeshcoreService* instance = context;
    furi_event_flag_set(instance->cdc_flag, MESHCORE_EVENT_CDC_STATE | MESHCORE_EVENT_CDC_PUMP);
}

static CdcCallbacks meshcore_cdc_callbacks = {
    meshcore_cdc_tx_done,
    meshcore_cdc_rx,
    meshcore_cdc_state,
    meshcore_cdc_ctrl_line,
    NULL,
};

static void meshcore_cdc_event_handler(FuriEventLoopObject* object, void* context) {
    MeshcoreService* instance = context;
    (void)furi_event_flag_clear(object, 0x1FU);
    meshcore_cdc_pump(instance);
}

/* ------------------------------------------------------------------------- *
 * IPC mailbox processing
 * ------------------------------------------------------------------------- */

static void meshcore_ipc_isr(void* context) {
    MeshcoreService* instance = context;

    while(multicore_fifo_rvalid()) {
        (void)sio_hw->fifo_rd;
    }
    multicore_fifo_clear_irq();
    furi_event_flag_set(instance->ipc_flag, MESHCORE_EVENT_IPC);
}

static void meshcore_handle_mailbox(MeshcoreService* instance) {
    MeshcoreIpcMailbox* mailbox = &meshcore_ipc_shared.mailbox;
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
    case MeshcoreIpcOpPing:
        result = 0;
        break;

    case MeshcoreIpcOpGpioMode:
        meshcore_radio_server_gpio_mode(mailbox->arg0, mailbox->arg1);
        result = 0;
        break;

    case MeshcoreIpcOpGpioWrite:
        meshcore_radio_server_gpio_write(mailbox->arg0, mailbox->arg1);
        result = 0;
        break;

    case MeshcoreIpcOpGpioRead:
        result = meshcore_radio_server_gpio_read(mailbox->arg0);
        break;

    case MeshcoreIpcOpRadio:
        meshcore_radio_server_execute(mailbox);
        custom_response = true;
        break;

    case MeshcoreIpcOpFs:
        meshcore_fs_server_execute(mailbox);
        custom_response = true;
        break;

    case MeshcoreIpcOpCore1Ready:
        instance->core1_ready = true;
        instance->core1_error = false;
        instance->error[0] = '\0';
        result = 0;
        break;

    case MeshcoreIpcOpCore1Error:
        instance->core1_ready = false;
        instance->core1_error = true;
        /* core 1 idles in WFI after reporting the failure; it no longer
         * fetches from flash, so flash safety must not wait for it to park */
        meshcore_ipc_shared.core1_running = 0U;
        if(meshcore_ipc_shared.core1_message[0] != '\0') {
            strncpy(instance->error, meshcore_ipc_shared.core1_message, sizeof(instance->error) - 1);
            instance->error[sizeof(instance->error) - 1] = '\0';
        } else {
            strncpy(instance->error, mailbox->path, sizeof(instance->error) - 1);
            instance->error[sizeof(instance->error) - 1] = '\0';
        }
        result = 0;
        break;

    case MeshcoreIpcOpSystemReboot:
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
        FURI_LOG_I(MESHCORE_TAG, "MeshCore requested reboot");
        watchdog_reboot(0, 0, 100);
        while(1) {
            tight_loop_contents();
        }
    }
}

static void meshcore_ipc_event_handler(FuriEventLoopObject* object, void* context) {
    MeshcoreService* instance = context;
    (void)furi_event_flag_clear(object, MESHCORE_EVENT_IPC);
    if(!instance->enabled) {
        return;
    }
    meshcore_handle_mailbox(instance);
}

/* ------------------------------------------------------------------------- *
 * Service commands
 * ------------------------------------------------------------------------- */

static void meshcore_service_cmd_enable(MeshcoreService* instance) {
    if(instance->enabled) {
        return;
    }

    meshcore_ipc_reset();
    meshcore_fs_server_init();
    instance->served_seq = 0;
    instance->core1_ready = false;
    instance->core1_error = false;
    instance->error[0] = '\0';

    Sx1262Status radio_status =
        radio_service_meshcore_enter(instance->radio, meshcore_radio_server_dio1_hook, instance);
    if(radio_status != Sx1262StatusOk) {
        FURI_LOG_E(MESHCORE_TAG, "Radio handoff failed: %d", radio_status);
        strncpy(instance->error, "radio handoff failed", sizeof(instance->error) - 1);
        instance->core1_error = true;
        return;
    }

    if(!meshcore_radio_server_init()) {
        FURI_LOG_E(MESHCORE_TAG, "MeshCore radio driver allocation failed");
        strncpy(instance->error, "radio driver allocation failed", sizeof(instance->error) - 1);
        instance->core1_error = true;
        (void)radio_service_meshcore_exit(instance->radio);
        return;
    }

    if(!meshcore_app_prepare()) {
        FURI_LOG_E(MESHCORE_TAG, "MeshCore app allocation failed");
        strncpy(instance->error, "MeshCore app allocation failed", sizeof(instance->error) - 1);
        instance->core1_error = true;
        meshcore_radio_server_deinit();
        (void)radio_service_meshcore_exit(instance->radio);
        return;
    }

    /* Drop stale bytes from a previous session before core 1 starts */
    uint8_t discard[64];
    while(furi_hal_cdc_receive(MESHCORE_CDC_IF_NUM, discard, sizeof(discard)) > 0) {
    }

    /* Enable before launching core 1: its first IPC requests arrive while
     * this command handler is still returning to the event loop. */
    instance->enabled = true;
    meshcore_global_enabled = true;
    meshcore_core1_launch();

    furi_event_loop_timer_start(instance->cdc_timer, 1);
}

static void meshcore_service_cmd_disable(MeshcoreService* instance) {
    if(!instance->enabled) {
        return;
    }

    meshcore_global_enabled = false;
    instance->enabled = false;
    furi_event_loop_timer_stop(instance->cdc_timer);

    meshcore_core1_reset();
    meshcore_fs_server_reset();
    meshcore_app_cleanup();
    meshcore_radio_server_deinit();

    Sx1262Status status = radio_service_meshcore_exit(instance->radio);
    if(status != Sx1262StatusOk) {
        FURI_LOG_E(MESHCORE_TAG, "Radio restore failed: %d", status);
        strncpy(instance->error, "radio restore failed", sizeof(instance->error) - 1);
        instance->core1_error = true;
    }

    meshcore_ipc_reset();
    instance->served_seq = 0;
    instance->core1_ready = false;
}

static void meshcore_service_command_handler(FuriEventLoopObject* object, void* context) {
    MeshcoreService* instance = context;
    MeshcoreCommand* command = NULL;
    if(furi_message_queue_get(object, &command, 0) != FuriStatusOk) {
        return;
    }

    switch(command->type) {
    case MeshcoreCommandTypeEnable:
        meshcore_service_cmd_enable(instance);
        command->ok = instance->enabled;
        break;
    case MeshcoreCommandTypeDisable:
        meshcore_service_cmd_disable(instance);
        command->ok = !instance->enabled;
        break;
    default:
        command->ok = false;
        break;
    }

    api_lock_unlock(command->api_lock);
}

static bool meshcore_service_request(MeshcoreService* instance, MeshcoreCommandType type) {
    MeshcoreCommand local = {
        .type = type,
        .api_lock = api_lock_alloc_locked(),
        .ok = false,
    };
    /* The queue stores a pointer to this request so the handler can write the
     * result back before unlocking the API lock.  The stack frame stays alive
     * until api_lock_wait_unlock_and_free() returns. */
    MeshcoreCommand* command = &local;
    furi_check(
        furi_message_queue_put(instance->cmd_queue, &command, FuriWaitForever) == FuriStatusOk);
    api_lock_wait_unlock_and_free(local.api_lock);
    return local.ok;
}

bool meshcore_service_enable(MeshcoreService* instance) {
    furi_check(instance);
    return meshcore_service_request(instance, MeshcoreCommandTypeEnable);
}

bool meshcore_service_disable(MeshcoreService* instance) {
    furi_check(instance);
    return meshcore_service_request(instance, MeshcoreCommandTypeDisable);
}

/* ------------------------------------------------------------------------- *
 * Service thread
 * ------------------------------------------------------------------------- */

static MeshcoreService* meshcore_service_alloc(void) {
    MeshcoreService* instance = malloc(sizeof(MeshcoreService));
    furi_check(instance);
    memset(instance, 0, sizeof(MeshcoreService));

    instance->event_loop = furi_event_loop_alloc();

    instance->cmd_queue = furi_message_queue_alloc(MESHCORE_CMD_QUEUE_LEN, sizeof(MeshcoreCommand*));
    furi_event_loop_subscribe_message_queue(
        instance->event_loop,
        instance->cmd_queue,
        FuriEventLoopEventIn,
        meshcore_service_command_handler,
        instance);

    instance->ipc_flag = furi_event_flag_alloc();
    furi_event_loop_subscribe_event_flag(
        instance->event_loop,
        instance->ipc_flag,
        FuriEventLoopEventIn | FuriEventLoopEventFlagEdge,
        meshcore_ipc_event_handler,
        instance);

    instance->cdc_flag = furi_event_flag_alloc();
    furi_event_loop_subscribe_event_flag(
        instance->event_loop,
        instance->cdc_flag,
        FuriEventLoopEventIn | FuriEventLoopEventFlagEdge,
        meshcore_cdc_event_handler,
        instance);

    instance->cdc_timer = furi_event_loop_timer_alloc(
        instance->event_loop, meshcore_cdc_timer_callback, FuriEventLoopTimerTypePeriodic, instance);

    return instance;
}

int32_t meshcore_srv(void* context) {
    UNUSED(context);

    MeshcoreService* instance = meshcore_service_alloc();

    /* The radio service owns the chip until the companion is enabled */
    instance->radio = furi_record_open(RECORD_RADIO);

    furi_hal_interrupt_set_isr_ex(
        FuriHalInterruptIdSioFifo, FuriHalInterruptPriorityNormal, meshcore_ipc_isr, instance);

    furi_hal_usb_cdc_init();
    furi_hal_cdc_set_callbacks(MESHCORE_CDC_IF_NUM, &meshcore_cdc_callbacks, instance);

    furi_record_create(RECORD_MESHCORE, instance);
    furi_event_loop_run(instance->event_loop);

    furi_crash("MeshCore service thread exited unexpectedly");
}

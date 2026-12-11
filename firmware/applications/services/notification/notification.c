#include <furi.h>
#include <furi_hal.h>
#include <radio/radio.h>

#include <string.h>

#define TAG "NotificationSrv"

#define NOTIFICATION_QUEUE_LEN (8U)
#define NOTIFICATION_RX_LED_TIME_MS (50U)

typedef struct {
    FuriEventLoop* event_loop;
    FuriMessageQueue* message_queue;
    FuriEventLoopTimer* rx_timer;
    FuriPubSubSubscription* radio_subscription;
    RadioService* radio;

    bool tx_active;
    bool rx_active;

    RadioEvent event;
} Notification;

static void notification_led_update(Notification* instance) {
    furi_hal_gpio_write(&gpio_led_tx, instance->tx_active || instance->rx_active);
}

static void notification_rx_led_done(void* context) {
    Notification* instance = context;
    instance->rx_active = false;
    notification_led_update(instance);
}

static void notification_message_received(FuriEventLoopObject* object, void* context) {
    Notification* instance = context;
    RadioEvent* event = &instance->event;

    if(furi_message_queue_get(object, event, 0) != FuriStatusOk) {
        return;
    }

    if(event->type == RadioEventPacketReceived) {
        instance->rx_active = true;
        furi_event_loop_timer_start(instance->rx_timer, NOTIFICATION_RX_LED_TIME_MS);
    } else if(event->type == RadioEventStateChanged) {
        instance->tx_active = (event->state == RadioStateTx);
    }

    notification_led_update(instance);
}

static void notification_radio_event(const void* message, void* context) {
    Notification* instance = context;
    furi_message_queue_put(instance->message_queue, message, 0);
}

int32_t notification_srv(void* p) {
    UNUSED(p);

    Notification* instance = malloc(sizeof(Notification));
    furi_check(instance);
    memset(instance, 0, sizeof(Notification));

    instance->event_loop = furi_event_loop_alloc();

    instance->message_queue = furi_message_queue_alloc(NOTIFICATION_QUEUE_LEN, sizeof(RadioEvent));
    furi_event_loop_subscribe_message_queue(
        instance->event_loop,
        instance->message_queue,
        FuriEventLoopEventIn,
        notification_message_received,
        instance);

    instance->rx_timer = furi_event_loop_timer_alloc(
        instance->event_loop, notification_rx_led_done, FuriEventLoopTimerTypeOnce, instance);

    /* held for the lifetime of the service: the LED polls the state */
    instance->radio = furi_record_open(RECORD_RADIO);
    instance->radio_subscription = furi_pubsub_subscribe(
        radio_service_get_event_pubsub(instance->radio), notification_radio_event, instance);

    furi_event_loop_run(instance->event_loop);

    furi_crash("Notification service thread exited unexpectedly");
}

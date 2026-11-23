#include <furi.h>
#include <furi_hal.h>
#include <radio/radio.h>

#include <string.h>

#define TAG "NotificationSrv"

#define NOTIFICATION_QUEUE_LEN (8U)
#define NOTIFICATION_RX_LED_TIME_MS (50U)
#define NOTIFICATION_POLL_PERIOD_MS (20U)

typedef struct {
    FuriEventLoop* event_loop;
    FuriMessageQueue* message_queue;
    FuriEventLoopTimer* timer;
    FuriPubSubSubscription* radio_subscription;

    bool tx_active;
    uint32_t rx_led_until_ms;
} Notification;

static void notification_led_update(Notification* instance) {
    bool led = instance->tx_active || (furi_get_tick() < instance->rx_led_until_ms);
    furi_hal_gpio_write(&gpio_led_tx, led);
}

static void notification_message_received(FuriEventLoopObject* object, void* context) {
    Notification* instance = context;
    RadioEvent event;

    if(furi_message_queue_get(object, &event, 0) != FuriStatusOk) {
        return;
    }

    if(event.type == RadioEventPacketSent) {
        instance->tx_active = (event.tx.queue_depth > 0);
    } else if(event.type == RadioEventPacketReceived) {
        instance->rx_led_until_ms = furi_get_tick() + NOTIFICATION_RX_LED_TIME_MS;
    }

    notification_led_update(instance);
}

static void notification_timer_callback(void* context) {
    Notification* instance = context;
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

    instance->timer = furi_event_loop_timer_alloc(
        instance->event_loop, notification_timer_callback, FuriEventLoopTimerTypePeriodic, instance);
    furi_event_loop_timer_start(instance->timer, NOTIFICATION_POLL_PERIOD_MS);

    RadioService* radio = furi_record_open(RECORD_RADIO);
    instance->radio_subscription = furi_pubsub_subscribe(
        radio_service_get_event_pubsub(radio), notification_radio_event, instance);
    furi_record_close(RECORD_RADIO);

    furi_event_loop_run(instance->event_loop);

    furi_crash("Notification service thread exited unexpectedly");
}

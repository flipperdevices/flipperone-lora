#include <furi.h>
#include <furi_hal.h>
#include <furi_bsp.h>
#include <flipper.h>

#include "pico/multicore.h"
#include "pico/runtime.h"

#define TAG "Main"

/* C++ global constructors (libstdc++'s emergency exception pool) call malloc
 * before main().  The Furi heap size comes from furi_hal_memory_init(), which
 * normally runs at the top of main(); run it as a PICO runtime pre-initializer
 * so the first constructor allocation sees the real heap instead of crashing
 * with "out of memory". */
PICO_RUNTIME_INIT_FUNC(furi_hal_memory_init, "90000");

int32_t init_task(void* context) {
    UNUSED(context);

    // Flipper FURI HAL
    furi_hal_init();

    // Debug console: a PIO UART on io17, so the hardware UART stays free
    furi_hal_serial_control_set_logging_config(FuriHalSerialIdUartPio, 230400);
    // ToDo: set debug mode
    furi_log_set_level(FuriLogLevelInfo);

    // Flipper BSP init
    furi_bsp_init();

    FURI_LOG_I(TAG, "Init task started");

    // Init flipper
    flipper_init();

    furi_background();

    return 0;
}

int main(void) {
    //Todo: FIX .LD file
    furi_hal_memory_init();
    
    //Initialize FURI layer
    furi_init();

    // Critical FURI HAL
    furi_hal_init_early();

    FuriThread* main_thread = furi_thread_alloc_ex("Init", 4096, init_task, NULL);
    furi_thread_set_priority(main_thread, FuriThreadPriorityInit);
    furi_thread_start(main_thread);

    /* Keep core 1 in a known reset state until MeshCore asks for it. */
    multicore_reset_core1();

    // Run Kernel
    furi_run();

    furi_crash("Kernel is Dead");
}

void abort(void) {
    furi_crash("AbortHandler");
}

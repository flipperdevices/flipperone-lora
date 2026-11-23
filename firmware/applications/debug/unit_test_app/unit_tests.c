/**
 * @file unit_tests.c
 * @brief CLI command that runs the unit test suites on the device
 */

#include "unit_tests.h"

#include <furi.h>
#include <cli/cli_ansi.h>
#include <FreeRTOSConfig.h>

#include "minunit_vars.h"
#include "test_list.h"

void unit_tests_cli_command(PipeSide* pipe, FuriString* args, void* context) {
    UNUSED(pipe);
    UNUSED(args);
    UNUSED(context);

    minunit_run = 0;
    minunit_assert = 0;
    minunit_fail = 0;
    minunit_status = 0;
    minunit_real_timer = 0;
    minunit_proc_timer = 0;

    const int32_t heap_before = memmgr_get_free_heap();
    const uint32_t time_before = furi_get_tick();

    for(size_t i = 0; i < UNIT_TEST_COUNT; i++) {
        unit_test_callbacks[i]();
    }

    const uint32_t time_delta = furi_get_tick() - time_before;

    /* give the freed allocations a moment to be accounted for */
    furi_delay_ms(200);
    const int32_t heap_delta = memmgr_get_free_heap() - heap_before;
    const uint32_t heap_leaked = (heap_delta < 0) ? (uint32_t)(-heap_delta) : 0;

    _Static_assert(configTICK_RATE_HZ_RAW == 1000, "furi ticks must be milliseconds");
    printf("Consumed: %lu ms\r\n", (unsigned long)time_delta);

    if(heap_leaked) {
        printf("Leaked: %lu bytes\r\n", (unsigned long)heap_leaked);
    }

    printf("Status: ");
    if(minunit_fail || heap_leaked) {
        printf(ANSI_FG_BR_RED "FAILED" ANSI_RESET "\r\n");
    } else {
        printf(ANSI_FG_BR_GREEN "PASSED" ANSI_RESET "\r\n");
    }
}

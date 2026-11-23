/**
 * @file minunit_glue.c
 * @brief Backend for the minunit macros on the device
 *
 * minunit.h is header-only and calls these three functions, which the test
 * runner has to provide. The progress spinner of the upstream version is
 * deliberately not implemented: the suites run in milliseconds and the ANSI
 * escape codes only clutter a CLI capture.
 */

#include "minunit_vars_ex.h"

#include <furi.h>
#include <cli/cli_ansi.h>

void minunit_print_progress(void) {
    /* no progress output, every test prints its own name instead */
}

void minunit_print_fail(const char* str) {
    printf(ANSI_FG_BR_RED "%s" ANSI_RESET "\r\n", str);
}

void minunit_printf_warning(const char* format, ...) {
    FuriString* str = furi_string_alloc();
    va_list args;
    va_start(args, format);
    furi_string_vprintf(str, format, args);
    va_end(args);
    printf(ANSI_FG_BR_YELLOW "%s" ANSI_RESET "\r\n", furi_string_get_cstr(str));
    furi_string_free(str);
}

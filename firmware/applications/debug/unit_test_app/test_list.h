/**
 * @file test_list.h
 * @brief Registry of the unit test suites
 *
 * Every suite header declares `run_<name>_test()` under TEST_FUNCTION_DECLS
 * and adds itself to the callback array under TEST_FUNCTION_REFS. Adding a
 * suite is one line in both blocks.
 */

#pragma once

#include <furi.h>

#ifdef __cplusplus
extern "C" {
#endif

#define TEST_FUNCTION_DECLS
#include "cobs_test/cobs_test.h"
#include "crc16_test/crc16_test.h"
#include "framing_test/framing_test.h"
#include "fhss_test/fhss_test.h"
#include "sx1262_test/sx1262_test.h"
#include "pb_test/pb_test.h"
#include "radio_limits_test/radio_limits_test.h"
#include "frontend_test/frontend_test.h"
#include "radio_noise_test/radio_noise_test.h"
#include "ipc_test/ipc_test.h"
#include "arduino_test/arduino_test.h"
#include "mesh_core1_test/mesh_core1_test.h"
#include "meshtastic_test/meshtastic_test.h"
#undef TEST_FUNCTION_DECLS

typedef int (*TestCallback)(void);

static TestCallback unit_test_callbacks[] = {
#define TEST_FUNCTION_REFS
#include "cobs_test/cobs_test.h"
#include "crc16_test/crc16_test.h"
#include "framing_test/framing_test.h"
#include "fhss_test/fhss_test.h"
#include "sx1262_test/sx1262_test.h"
#include "pb_test/pb_test.h"
#include "radio_limits_test/radio_limits_test.h"
#include "frontend_test/frontend_test.h"
#include "radio_noise_test/radio_noise_test.h"
#include "ipc_test/ipc_test.h"
#include "arduino_test/arduino_test.h"
#include "mesh_core1_test/mesh_core1_test.h"
#include "meshtastic_test/meshtastic_test.h"
#undef TEST_FUNCTION_REFS
};

#define UNIT_TEST_COUNT COUNT_OF(unit_test_callbacks)

#ifdef __cplusplus
}
#endif

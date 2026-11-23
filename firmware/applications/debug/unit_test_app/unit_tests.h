/**
 * @file unit_tests.h
 * @brief On-device unit test runner
 */
#pragma once

#include <cli/cli_command.h>
#include "minunit.h"

#ifdef __cplusplus
extern "C" {
#endif

/**
 * CLI command `unit_tests`: runs every registered suite and prints a summary.
 *
 * The suites are the ones that used to live under tests/host: they exercise
 * the pure logic of lib/framing, lib/drivers/sx1262 and the protobuf code.
 * The SX1262 driver runs against a mock SPI bus, so nothing touches the real
 * radio and the command is safe to run on a live device.
 */
void unit_tests_cli_command(PipeSide* pipe, FuriString* args, void* context);

#ifdef __cplusplus
}
#endif

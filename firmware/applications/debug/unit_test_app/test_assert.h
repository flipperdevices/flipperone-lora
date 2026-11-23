/**
 * @file test_assert.h
 * @brief Assertion names of the test suites mapped onto minunit
 *
 * The suites were originally written for a tiny host harness with
 * ASSERT_TRUE/ASSERT_EQ_INT/ASSERT_EQ_MEM. Keeping the names makes the move
 * into the firmware a pure relocation: the bodies stay identical, only the
 * runner around them changed (minunit counts tests and assertions and prints
 * the failing expression).
 *
 * Note the argument order: ASSERT_* take (actual, expected) while the minunit
 * mu_assert_* take (expected, result).
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <math.h>

#include "minunit.h"

#ifndef UNUSED
#define UNUSED(x) ((void)(x))
#endif

/** Condition must hold */
#define ASSERT_TRUE(cond) mu_check(cond)

/** Integer equality, order is (actual, expected) */
#define ASSERT_EQ_INT(actual, expected) mu_assert_int_eq((int)(expected), (int)(actual))

/** Memory equality, order is (actual, expected, length) */
#define ASSERT_EQ_MEM(actual, expected, len) mu_assert_mem_eq((expected), (actual), (len))

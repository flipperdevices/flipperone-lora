/**
 * @file furi_hal_power.h
 * Power HAL API
 */
#pragma once

#include <stdint.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

void furi_hal_power_reset(void);

/** Get current insomnia level
 *
 * @return     insomnia level: 0 - no insomnia, >0 - insomnia, bearer count.
 */
uint16_t furi_hal_power_insomnia_level(void);

/** Enter insomnia mode Prevents device from going to sleep
  * @warning    Internally increases insomnia level Must be paired with
  *             furi_hal_power_insomnia_exit
  */
void furi_hal_power_insomnia_enter(void);

/** Exit insomnia mode Allow device to go to sleep
  * @warning    Internally decreases insomnia level. Must be paired with
  *             furi_hal_power_insomnia_enter
  */
void furi_hal_power_insomnia_exit(void);

/** Check if sleep available
  *
  * @return     true if available
  */
bool furi_hal_power_sleep_available(void);

/** Initialize power HAL
  */
void furi_hal_power_init(void);

/** Enter deep sleep mode
  *
  * @param expected_idle_ticks Expected idle ticks
  * @return Number of ticks spent in deep sleep
  */
uint32_t furi_hal_power_deep_sleep(uint32_t expected_idle_ticks);

/** Idle sleep of the cores while there is no work; USB stays up in every mode */
typedef enum {
    FuriHalPowerIdleOff, /**< no sleep */
    FuriHalPowerIdleWfi, /**< core clock stopped until the next interrupt */
    FuriHalPowerIdleDeep, /**< + unused peripheral clocks gated while both cores sleep */
} FuriHalPowerIdle;

void furi_hal_power_set_idle(FuriHalPowerIdle mode);

FuriHalPowerIdle furi_hal_power_get_idle(void);

/** Mode to use right now: deep waits until USB has been configured for 10 s */
FuriHalPowerIdle furi_hal_power_get_idle_now(void);

/** Keep the clocks of a sleeping system running while blocked, e.g. during the core 1 boot handshake */
void furi_hal_power_deep_block(bool block);

/** Sleep core 0 until the next interrupt (idle task only)
 *
 * @return     time slept, us
 */
uint32_t furi_hal_power_idle(void);

#ifdef __cplusplus
}
#endif

#pragma once

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    FuriHalClockSourceNone,
    FuriHalClockSourcePllSys,
    FuriHalClockSourcePllUsb,
    FuriHalClockSourcePllUsbPrimaryRefOpcg,
    FuriHalClockSourceRosc,
    FuriHalClockSourceXosc,
    FuriHalClockSourceLposc,
    FuriHalClockSourceSys,
    FuriHalClockSourceUsb,
    FuriHalClockSourceAdc,
    FuriHalClockSourceRef,
    FuriHalClockSourcePeri,
    FuriHalClockSourceHstx,
    FuriHalClockSourceOtp2fc,
    FuriHalClockSourceMax,
} FuriHalClockSource;

/** Disable the ring oscillator */
void furi_hal_clock_rosc_disable(void);

/** Enable the ring oscillator */
void furi_hal_clock_rosc_enable(void);

/** Early initialization */
void furi_hal_clock_init_early(void);

/** Early deinitialization */
void furi_hal_clock_deinit_early(void);

/** Initialize clocks */
void furi_hal_clock_init(void);

/** Stop SysTick counter without resetting */
void furi_hal_clock_suspend_tick(void);

/** Continue SysTick counter operation */
void furi_hal_clock_resume_tick(void);

/** Output clock to GPIO13 */
void furi_hal_clock_out_to_gpio13(FuriHalClockSource clk_src, float div);

/** Switch the core clock at run time
 *
 * @param      mhz   48 (from the USB PLL, system PLL off) or 150
 * @return     true on success
 */
bool furi_hal_clock_set_sys_mhz(uint32_t mhz);

uint32_t furi_hal_clock_get_sys_mhz(void);

#ifdef __cplusplus
}
#endif

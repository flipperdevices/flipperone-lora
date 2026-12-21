#include <furi_hal_clock.h>
#include <furi.h>

#include <hardware/structs/systick.h>
#include <pico/runtime_init.h>
#include <hardware/structs/rosc.h>
#include <hardware/clocks.h>
#include <furi_hal_gpio.h>
#include <pico/stdlib.h>
#include <uart_pio.h>

extern uint32_t SystemCoreClock;

#define TAG "FuriHalClock"

static FURI_ALWAYS_INLINE void furi_hal_clock_rosc_write(io_rw_32* addr, uint32_t value) {
    //Clear bad write flag
    hw_clear_bits(&rosc_hw->status, ROSC_STATUS_BADWRITE_BITS);

    furi_check(!(rosc_hw->status & ROSC_STATUS_BADWRITE_BITS));
    *addr = value;
    furi_check(!(rosc_hw->status & ROSC_STATUS_BADWRITE_BITS));
}

void furi_hal_clock_rosc_disable(void) {
    uint32_t tmp = rosc_hw->ctrl;
    tmp &= (~ROSC_CTRL_ENABLE_BITS);
    tmp |= (ROSC_CTRL_ENABLE_VALUE_DISABLE << ROSC_CTRL_ENABLE_LSB);
    furi_hal_clock_rosc_write(&rosc_hw->ctrl, tmp);
    // Wait for stable to go away
    while(rosc_hw->status & ROSC_STATUS_STABLE_BITS)
        ;
}

void furi_hal_clock_rosc_enable(void) {
    //Re-enable the rosc
    furi_hal_clock_rosc_write(&rosc_hw->ctrl, ROSC_CTRL_ENABLE_BITS);

    //Wait for it to become stable once restarted
    while(!(rosc_hw->status & ROSC_STATUS_STABLE_BITS))
        ;
}

void furi_hal_clock_init_early(void) {
}

void furi_hal_clock_deinit_early(void) {
}

FURI_ALWAYS_INLINE void furi_hal_clock_init(void) {
    clocks_init();
}

bool furi_hal_clock_set_sys_mhz(uint32_t mhz) {
    if((mhz != 48U) && (mhz != 150U)) {
        return false;
    }
    if(furi_hal_clock_get_sys_mhz() == mhz) {
        return true;
    }

    bool ok = true;
    FURI_CRITICAL_ENTER();
    if(mhz == 48U) {
        set_sys_clock_48mhz();
    } else {
        ok = set_sys_clock_khz(150000, false);
    }
    /* the FreeRTOS tick counts core clock cycles */
    SystemCoreClock = clock_get_hz(clk_sys);
    systick_hw->rvr = (SystemCoreClock / 1000U) - 1U;
    systick_hw->cvr = 0;
    FURI_CRITICAL_EXIT();

    /* PIO divides the core clock; SPI is reconfigured on every acquire */
    if(uart_pio_is_init()) {
        uart_pio_set_baud_rate(uart_pio_get_baud_rate());
    }
    return ok;
}

uint32_t furi_hal_clock_get_sys_mhz(void) {
    return clock_get_hz(clk_sys) / 1000000U;
}

void furi_hal_clock_suspend_tick(void) {
    systick_hw->csr &= ~SysTick_CTRL_ENABLE_Msk;
}

void furi_hal_clock_resume_tick(void) {
    systick_hw->csr |= SysTick_CTRL_ENABLE_Msk;
}

const uint furi_hal_clock_source[FuriHalClockSourceMax] = {
    [FuriHalClockSourceNone] = 0xFF,
    [FuriHalClockSourcePllSys] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_CLKSRC_PLL_SYS,
    [FuriHalClockSourcePllUsb] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_CLKSRC_PLL_USB,
    [FuriHalClockSourcePllUsbPrimaryRefOpcg] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_CLKSRC_PLL_USB_PRIMARY_REF_OPCG,
    [FuriHalClockSourceRosc] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_ROSC_CLKSRC,
    [FuriHalClockSourceXosc] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_XOSC_CLKSRC,
    [FuriHalClockSourceLposc] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_LPOSC_CLKSRC,
    [FuriHalClockSourceSys] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_CLK_SYS,
    [FuriHalClockSourceUsb] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_CLK_USB,
    [FuriHalClockSourceAdc] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_CLK_ADC,
    [FuriHalClockSourceRef] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_CLK_REF,
    [FuriHalClockSourcePeri] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_CLK_PERI,
    [FuriHalClockSourceHstx] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_CLK_HSTX,
    [FuriHalClockSourceOtp2fc] = CLOCKS_CLK_GPOUT0_CTRL_AUXSRC_VALUE_OTP_CLK2FC,
};

void furi_hal_clock_out_to_gpio13(FuriHalClockSource clk_src, float div) {
    if(clk_src != FuriHalClockSourceNone) {
        clock_gpio_init(13, furi_hal_clock_source[clk_src], div);
    } else {
        GpioPin gpio = {.pin = 13};
        furi_hal_gpio_init_ex(&gpio, GpioModeInput, GpioPullNo, GpioSpeedLow, GpioAltFnUnused);
    }
}

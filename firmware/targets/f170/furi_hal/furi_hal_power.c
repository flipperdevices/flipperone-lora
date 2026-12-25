#include <furi.h>
#include <furi_hal_power.h>
#include <furi_hal.h>
#include <hardware/watchdog.h>
#include <hardware/clocks.h>
#include <hardware/pll.h>
#include <pico/platform/cpu_regs.h>
#include <furi_hal_clock.h>
#include <pico/time.h>
#include <hardware/sync.h>
#include <tusb.h>


#define TAG "FuriHalPower"

typedef struct {
    volatile uint8_t insomnia;
} FuriHalPower;

static volatile FuriHalPower furi_hal_power = {
    .insomnia = 0,
};

static volatile int wakeup_alarm_irq_num;

/* Clocks left running while both cores are in deep sleep: USB, the timer and
 * tick generators, GPIO/SIO (DIO1 and inter-core wake-ups), PIO (log UART). */
#define FURI_HAL_POWER_DEEP_SLEEP_EN0                                              \
    (CLOCKS_SLEEP_EN0_CLK_SYS_IO_BITS | CLOCKS_SLEEP_EN0_CLK_SYS_PADS_BITS |        \
     CLOCKS_SLEEP_EN0_CLK_SYS_SIO_BITS | CLOCKS_SLEEP_EN0_CLK_SYS_BUSFABRIC_BITS |  \
     CLOCKS_SLEEP_EN0_CLK_SYS_CLOCKS_BITS | CLOCKS_SLEEP_EN0_CLK_SYS_PLL_USB_BITS | \
     CLOCKS_SLEEP_EN0_CLK_SYS_PLL_SYS_BITS | CLOCKS_SLEEP_EN0_CLK_SYS_RESETS_BITS | \
     CLOCKS_SLEEP_EN0_CLK_SYS_PSM_BITS | CLOCKS_SLEEP_EN0_CLK_SYS_POWMAN_BITS |     \
     CLOCKS_SLEEP_EN0_CLK_REF_POWMAN_BITS | CLOCKS_SLEEP_EN0_CLK_SYS_PIO0_BITS |    \
     CLOCKS_SLEEP_EN0_CLK_SYS_PIO1_BITS | CLOCKS_SLEEP_EN0_CLK_SYS_PIO2_BITS)
#define FURI_HAL_POWER_DEEP_SLEEP_EN1                                              \
    (CLOCKS_SLEEP_EN1_CLK_USB_BITS | CLOCKS_SLEEP_EN1_CLK_SYS_USBCTRL_BITS |        \
     CLOCKS_SLEEP_EN1_CLK_SYS_TIMER0_BITS | CLOCKS_SLEEP_EN1_CLK_SYS_TICKS_BITS |   \
     CLOCKS_SLEEP_EN1_CLK_REF_TICKS_BITS | CLOCKS_SLEEP_EN1_CLK_SYS_XOSC_BITS |     \
     CLOCKS_SLEEP_EN1_CLK_SYS_WATCHDOG_BITS)

static volatile FuriHalPowerIdle furi_hal_power_idle_mode = FuriHalPowerIdleWfi;
static repeating_timer_t furi_hal_power_idle_timer;
static volatile bool furi_hal_power_deep_armed = false;
static volatile uint32_t furi_hal_power_deep_blocked = 0;

static bool furi_hal_power_idle_timer_callback(repeating_timer_t* timer) {
    UNUSED(timer);
    return true;
}

/* clock gating and the wake-up timer exist only while deep sleep is in use */
static bool furi_hal_power_deep_arm(bool arm) {
    if(arm == furi_hal_power_deep_armed) {
        return arm;
    }
    if(arm) {
        /* the system tick may stop in deep sleep: wake up from the timer instead */
        if(!add_repeating_timer_us(
               -1000, furi_hal_power_idle_timer_callback, NULL, &furi_hal_power_idle_timer)) {
            return false;
        }
        clocks_hw->sleep_en0 = FURI_HAL_POWER_DEEP_SLEEP_EN0;
        clocks_hw->sleep_en1 = FURI_HAL_POWER_DEEP_SLEEP_EN1;
    } else {
        clocks_hw->sleep_en0 = ~0u;
        clocks_hw->sleep_en1 = ~0u;
        cancel_repeating_timer(&furi_hal_power_idle_timer);
    }
    furi_hal_power_deep_armed = arm;
    return arm;
}

void furi_hal_power_set_idle(FuriHalPowerIdle mode) {
    furi_hal_power_idle_mode = mode;
    if(mode != FuriHalPowerIdleDeep) {
        FURI_CRITICAL_ENTER();
        (void)furi_hal_power_deep_arm(false);
        FURI_CRITICAL_EXIT();
    }
}

FuriHalPowerIdle furi_hal_power_get_idle(void) {
    return furi_hal_power_idle_mode;
}

void furi_hal_power_deep_block(bool block) {
    FURI_CRITICAL_ENTER();
    if(block) {
        furi_hal_power_deep_blocked++;
        (void)furi_hal_power_deep_arm(false);
    } else if(furi_hal_power_deep_blocked > 0) {
        furi_hal_power_deep_blocked--;
    }
    FURI_CRITICAL_EXIT();
}

/* the host keeps talking to the device for a while after enumeration */
#define FURI_HAL_POWER_DEEP_HOLDOFF_US (10000000ULL)

FuriHalPowerIdle furi_hal_power_get_idle_now(void) {
    static volatile uint64_t usb_ready_since;
    const FuriHalPowerIdle mode = furi_hal_power_idle_mode;
    bool deep = false;
    if((mode == FuriHalPowerIdleDeep) && (furi_hal_power_deep_blocked == 0)) {
        if(!tud_mounted() || tud_suspended()) {
            usb_ready_since = 0;
        } else {
            const uint64_t now = time_us_64();
            if(usb_ready_since == 0U) {
                usb_ready_since = now;
            } else {
                deep = (now - usb_ready_since) >= FURI_HAL_POWER_DEEP_HOLDOFF_US;
            }
        }
    }
    if(deep != furi_hal_power_deep_armed) {
        FURI_CRITICAL_ENTER();
        deep = furi_hal_power_deep_arm(deep);
        FURI_CRITICAL_EXIT();
    }
    if(mode == FuriHalPowerIdleDeep) {
        return deep ? FuriHalPowerIdleDeep : FuriHalPowerIdleWfi;
    }
    return mode;
}

uint32_t furi_hal_power_idle(void) {
    const FuriHalPowerIdle mode = furi_hal_power_get_idle_now();
    if(mode == FuriHalPowerIdleOff) {
        return 0;
    }
    const uint32_t start = time_us_32();
    if(furi_hal_power_deep_armed) {
        scb_hw->scr |= ARM_CPU_PREFIXED(SCR_SLEEPDEEP_BITS);
        /* a task switch clears SLEEPDEEP (FreeRTOSConfig.h), this covers the time before it was set */
        if(!furi_hal_power_deep_armed) {
            scb_hw->scr &= ~ARM_CPU_PREFIXED(SCR_SLEEPDEEP_BITS);
        }
    }
    __dsb();
    __WFI();
    scb_hw->scr &= ~ARM_CPU_PREFIXED(SCR_SLEEPDEEP_BITS);
    return time_us_32() - start;
}

void furi_hal_power_reset(void) {
    watchdog_reboot(0, 0, 10);
}

uint16_t furi_hal_power_insomnia_level(void) {
    return furi_hal_power.insomnia;
}

void furi_hal_power_insomnia_enter(void) {
    FURI_CRITICAL_ENTER();
    furi_check(furi_hal_power.insomnia < UINT8_MAX);
    furi_hal_power.insomnia++;
    FURI_CRITICAL_EXIT();
}

void furi_hal_power_insomnia_exit(void) {
    FURI_CRITICAL_ENTER();
    furi_check(furi_hal_power.insomnia > 0);
    furi_hal_power.insomnia--;
    FURI_CRITICAL_EXIT();
}

bool furi_hal_power_sleep_available(void) {
    return furi_hal_power.insomnia == 0;
}

static void furi_hal_power_alarm_sleep_callback(uint alarm_id) {
    hardware_alarm_set_callback(alarm_id, NULL);
    hardware_alarm_unclaim(alarm_id);
}

// In order to go into dormant mode we need to be running from a stoppable clock source:
// either the xosc or rosc with no PLLs running. This means we disable the USB and ADC clocks
// and all PLLs
static void furi_hal_power_sleep_run_from_dormant_source(void) {
    uint src_hz = XOSC_HZ;
    uint clk_ref_src = CLOCKS_CLK_REF_CTRL_SRC_VALUE_XOSC_CLKSRC;

    // CLK_REF = XOSC or ROSC
    clock_configure(
        clk_ref,
        clk_ref_src,
        0, // No aux mux
        src_hz,
        src_hz);

    // CLK SYS = CLK_REF
    clock_configure(
        clk_sys,
        CLOCKS_CLK_SYS_CTRL_SRC_VALUE_CLK_REF,
        0, // Using glitchless mux
        src_hz,
        src_hz);

    // CLK ADC = 0MHz
    clock_stop(clk_adc);
    clock_stop(clk_usb);
#if PICO_RP2350
    clock_stop(clk_hstx);
#else
#error Unknown processor
#endif

    // CLK PERI = clk_sys. Used as reference clock for Peripherals. No dividers so just select and enable
    clock_configure(clk_peri, 0, CLOCKS_CLK_PERI_CTRL_AUXSRC_VALUE_CLK_SYS, src_hz, src_hz);

    pll_deinit(pll_sys);
    pll_deinit(pll_usb);

    furi_hal_clock_rosc_disable();
}

static void furi_hal_power_processor_deep_sleep(void) {
    // Enable deep sleep at the proc
#ifdef __riscv
    uint32_t bits = RVCSR_MSLEEP_POWERDOWN_BITS;
    if(!get_core_num()) {
        bits |= RVCSR_MSLEEP_DEEPSLEEP_BITS;
    }
    riscv_set_csr(RVCSR_MSLEEP_OFFSET, bits);
#else
    scb_hw->scr |= ARM_CPU_PREFIXED(SCR_SLEEPDEEP_BITS);
#endif
}

static void furi_hal_power_goto_sleep(uint32_t delay_ms, hardware_alarm_callback_t callback) {
    // We should have already called the sleep_run_from_dormant_source function
    // This is only needed for dormancy although it saves power running from xosc while sleeping

    // Turn off all clocks except for the timer
    clocks_hw->sleep_en0 = 0x0;
#if PICO_RP2350
    clocks_hw->sleep_en1 = CLOCKS_SLEEP_EN1_CLK_REF_TICKS_BITS | CLOCKS_SLEEP_EN1_CLK_SYS_TIMER0_BITS;
#else
#error Unknown processor
#endif

    wakeup_alarm_irq_num = hardware_alarm_claim_unused(true);
    hardware_alarm_set_callback(wakeup_alarm_irq_num, callback);
    absolute_time_t t = make_timeout_time_ms(delay_ms);
    if(hardware_alarm_set_target(wakeup_alarm_irq_num, t)) {
        hardware_alarm_set_callback(wakeup_alarm_irq_num, NULL);
        hardware_alarm_unclaim(wakeup_alarm_irq_num);
        return;
    }
    // Enable deep sleep at the proc
    furi_hal_power_processor_deep_sleep();

    // Go to sleep
    __WFI();
}

// To be called after waking up from sleep/dormant mode to restore system clocks properly
static void furi_hal_power_wokeup(void) {
    // Re-enable the ring oscillator, which will essentially kickstart the proc
    furi_hal_clock_rosc_enable();

    // Reset the sleep enable register so peripherals and other hardware can be used
    clocks_hw->sleep_en0 |= ~(0u);
    clocks_hw->sleep_en1 |= ~(0u);

    // Restore all clocks
    furi_hal_clock_init();

    if(hardware_alarm_is_claimed(wakeup_alarm_irq_num)) {
        hardware_alarm_set_callback(wakeup_alarm_irq_num, NULL);
        hardware_alarm_unclaim(wakeup_alarm_irq_num);
    }
}

uint32_t furi_hal_power_deep_sleep(uint32_t expected_idle_ticks) {
    uint64_t time_start = time_us_64();

    furi_hal_power_sleep_run_from_dormant_source();
    uint32_t calc_tick_to_ms = expected_idle_ticks * furi_kernel_get_tick_frequency() / 1000;

    // Going to sleep
    furi_hal_power_goto_sleep(calc_tick_to_ms, &furi_hal_power_alarm_sleep_callback);

    // Woke up
    furi_hal_power_wokeup();

    return (uint32_t)((time_us_64() - time_start) / 1000) * 1000 / furi_kernel_get_tick_frequency();
}
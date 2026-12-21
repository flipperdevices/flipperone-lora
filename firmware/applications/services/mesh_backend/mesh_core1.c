/*
 * Generic core 1 runner for protocol apps (Arduino framework runtime).
 *
 * Core 0 mesh_backend owns USB, radio-module, filesystem and flash work;
 * core 1 runs an Arduino compatibility layer and one registered protocol app
 * (mesh protocol now, Meshtastic later), reaching core 0 through the IPC API.
 * Both cores share the existing Furi heap from corelibs/lib/furi/core/memmgr_heap.c
 * instead of owning separate allocators; the heap serializes access through the
 * HAL memory lock and only uses FreeRTOS scheduler calls on core 0.
 *
 * The reset path on core 0 wakes core 1 from idle sleep and holds the HAL heap
 * lock across the reset so a reset during malloc cannot leave the lock taken.
 *
 * The core 1 stack lives in normal SRAM (the SDK's default .stack1_dummy is in
 * SCRATCH_X and is too small for the protocol call graph).
 */

#include <furi.h>
#include <furi_hal_interrupt.h>
#include "mesh_core1.h"
#include "mesh_ipc.h"

#include <stddef.h>
#include <stdint.h>
#include <pico/multicore.h>
#include <pico/platform.h>
#include <pico/time.h>
#include <hardware/sync.h>
#include <hardware/irq.h>
#include <furi_hal_memory.h>
#include <furi_hal_power.h>
#include <FreeRTOS.h>
#include <task.h>

#define MESH_CORE1_STACK_SIZE (24u * 1024u)

static uint32_t mesh_core1_stack[MESH_CORE1_STACK_SIZE / sizeof(uint32_t)]
    __attribute__((aligned(8)));

static MeshBackendCore1Entry mesh_core1_entry_fn;

extern void __not_in_flash_func(mesh_arduino_radio_irq_dispatch)(void);

/*
 * Core 0 handles the SX1262 DIO1 interrupt in the radio service. In external
 * radio mode its hook posts a mailbox event and pushes MESH_IPC_RADIO_EVENT
 * into the core 0 -> core 1 SIO FIFO. The shared SIO_IRQ_FIFO vector runs
 * this handler in interrupt context on core 1, which drains the FIFO and
 * dispatches the protocol callback directly.
 *
 * Core 1 masks interrupts while parked for core 0 flash operations and inside
 * mesh_ipc_call, so this handler never runs while XIP is disabled.
 */
static void __isr __not_in_flash_func(mesh_core1_radio_event_isr)(void* context) {
    UNUSED(context);
    bool radio_event = false;
    while(multicore_fifo_rvalid()) {
        if(sio_hw->fifo_rd == MESH_IPC_RADIO_EVENT) {
            radio_event = true;
        }
    }
    multicore_fifo_clear_irq();
    if(radio_event) {
        mesh_arduino_radio_irq_dispatch();
    }
    __dmb();
}

static void mesh_core1_entry(void) {
    /* Core 1 is a bare-metal participant: no FreeRTOS handlers. The only
     * enabled NVIC source is the core 0 -> core 1 radio event FIFO, and its
     * handler dispatches the radio protocol callback from interrupt context.
     * Furi HAL keeps a separate ISR table per core; register the handler from
     * core 1 itself so it lands in the core 1 table and enables core 1 NVIC. */
    multicore_fifo_drain();
    multicore_fifo_clear_irq();
    irq_clear(SIO_IRQ_FIFO);
    furi_hal_interrupt_set_isr_ex(
        FuriHalInterruptIdSioFifo, FuriHalInterruptPriorityNormal, mesh_core1_radio_event_isr, NULL);
    __enable_irq();

    MeshBackendCore1Entry entry = mesh_core1_entry_fn;
    if(entry != NULL) {
        entry();
    }

    while(1) {
        __wfi();
    }
}

void mesh_core1_launch(MeshBackendCore1Entry entry) {
    mesh_core1_entry_fn = entry;
    multicore_fifo_drain();
    mesh_ipc_shared.core1_running = 1U;
    mesh_ipc_shared.core1_in_ipc = 0U;
    mesh_ipc_shared.flash_pause_req = 0U;
    mesh_ipc_shared.flash_pause_ack = 0U;
    __dmb();
    furi_hal_power_deep_block(true);
    multicore_launch_core1_with_stack(
        mesh_core1_entry, mesh_core1_stack, sizeof(mesh_core1_stack));
    furi_hal_power_deep_block(false);
}

void mesh_core1_reset(void) {
    /* the reset handshake needs core 1 awake and the ROM clocked */
    mesh_ipc_shared.idle_mode = (uint32_t)FuriHalPowerIdleOff;
    __dmb();
    const uint32_t start = time_us_32();
    while((mesh_ipc_shared.core1_sleeping != 0U) && (time_us_32() - start < 20000U)) {
        mesh_ipc_wake_core1();
    }
    /* a core reset inside malloc would leave the heap lock taken forever */
    vTaskSuspendAll();
    furi_hal_memory_lock();
    furi_hal_power_deep_block(true);
    multicore_reset_core1();
    furi_hal_power_deep_block(false);
    furi_hal_memory_unlock();
    (void)xTaskResumeAll();
    multicore_fifo_drain();
    mesh_ipc_shared.core1_sleeping = 0U;
    mesh_ipc_shared.core1_running = 0U;
    mesh_ipc_shared.core1_in_ipc = 0U;
    mesh_ipc_shared.flash_pause_req = 0U;
    mesh_ipc_shared.flash_pause_ack = 0U;
    __dmb();
}

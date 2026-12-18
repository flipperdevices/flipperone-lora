/*
 * Generic core 1 runner for protocol apps (Arduino framework runtime)
 * and cross-core heap glue.
 *
 * Core 0 mesh_backend owns USB, radio-module, filesystem and flash work;
 * core 1 runs an Arduino compatibility layer and one registered protocol app
 * (mesh protocol now, Meshtastic later), reaching core 0 through the IPC API.
 * Both cores share the existing Furi heap from corelibs/lib/furi/core/memmgr_heap.c
 * instead of owning separate allocators.
 *
 * The heap implementation is not multi-core aware: it suspends the FreeRTOS
 * scheduler around list mutations, and a hardware spinlock alone cannot stop
 * same-core preemption on core 0.  The link-wrap glue below therefore:
 *  - holds one hardware spinlock around every allocator entry point on both
 *    cores (recursive on the same core for the allocator's own nested callers);
 *  - on core 0 keeps the existing scheduler-suspend semantics (an outer
 *    suspend spans the spinlock hold, so xTaskResumeAll cannot yield while the
 *    lock is held);
 *  - on core 1, where the scheduler does not exist, makes the allocator's
 *    vTaskSuspendAll/xTaskResumeAll calls no-ops and hides the current Furi
 *    thread id so heap thread tracing is skipped;
 *  - wraps the heap introspection entry points that walk the free list so
 *    CLI commands such as `free`/`free_blocks` cannot race core 1.
 *
 * The allocator code itself stays untouched in corelibs.  The core 1 stack
 * lives in normal SRAM (the SDK's default .stack1_dummy is in SCRATCH_X and
 * is too small for the protocol call graph).
 */

#include <furi.h>
#include <furi_hal_interrupt.h>
#include "mesh_core1.h"
#include "mesh_ipc.h"

#include <stddef.h>
#include <stdint.h>
#include <pico/multicore.h>
#include <pico/platform.h>
#include <pico/runtime_init.h>
#include <hardware/sync.h>
#include <hardware/irq.h>
#include <pico/time.h>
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

static inline void mesh_heap_lock(void);
static inline void mesh_heap_unlock(void);
extern void __real_vTaskSuspendAll(void);
extern BaseType_t __real_xTaskResumeAll(void);

void mesh_core1_reset(void) {
    /* the reset handshake needs core 1 awake and the ROM clocked */
    mesh_ipc_shared.idle_mode = (uint32_t)FuriHalPowerIdleOff;
    __dmb();
    const uint32_t start = time_us_32();
    while((mesh_ipc_shared.core1_sleeping != 0U) && (time_us_32() - start < 20000U)) {
        mesh_ipc_wake_core1();
    }
    /* a core reset inside malloc would leave the heap lock taken forever */
    __real_vTaskSuspendAll();
    mesh_heap_lock();
    furi_hal_power_deep_block(true);
    multicore_reset_core1();
    furi_hal_power_deep_block(false);
    mesh_heap_unlock();
    (void)__real_xTaskResumeAll();
    multicore_fifo_drain();
    mesh_ipc_shared.core1_sleeping = 0U;
    mesh_ipc_shared.core1_running = 0U;
    mesh_ipc_shared.core1_in_ipc = 0U;
    mesh_ipc_shared.flash_pause_req = 0U;
    mesh_ipc_shared.flash_pause_ack = 0U;
    __dmb();
}

/* ------------------------------------------------------------------------- *
 * Shared Furi heap glue
 *
 * TODO: This is a temporary workaround. The proper fix belongs in corelibs:
 * make the Furi heap (memmgr_heap.c) multi-core aware instead of intercepting
 * its FreeRTOS scheduler/tracing calls with link wraps from this file.
 * ------------------------------------------------------------------------- */

#define MESH_HEAP_SPINLOCK_ID       PICO_SPINLOCK_ID_CLAIM_FREE_FIRST
#define MESH_HEAP_LOCK_OWNER_NONE   (0xFFFFFFFFu)

static volatile uint32_t mesh_heap_lock_owner = MESH_HEAP_LOCK_OWNER_NONE;
static volatile uint32_t mesh_heap_lock_depth;

/* Claim the lock during preinit, before any C++ global constructor or SDK
 * library can allocate from the heap and before any other dynamic spinlock
 * claim can pick this slot. */
static void mesh_heap_spinlock_claim(void) {
    mesh_heap_lock_owner = MESH_HEAP_LOCK_OWNER_NONE;
    mesh_heap_lock_depth = 0U;
    spin_lock_claim(MESH_HEAP_SPINLOCK_ID);
    __dmb();
}
PICO_RUNTIME_INIT_FUNC(mesh_heap_spinlock_claim, "10000");

static inline void mesh_heap_lock(void) {
    const uint32_t core = get_core_num();
    if(mesh_heap_lock_owner == core) {
        mesh_heap_lock_depth = mesh_heap_lock_depth + 1U;
        return;
    }
    spin_lock_unsafe_blocking(spin_lock_instance(MESH_HEAP_SPINLOCK_ID));
    mesh_heap_lock_owner = core;
    mesh_heap_lock_depth = 1U;
}

static inline void mesh_heap_unlock(void) {
    const uint32_t depth = mesh_heap_lock_depth - 1U;
    mesh_heap_lock_depth = depth;
    if(depth == 0U) {
        mesh_heap_lock_owner = MESH_HEAP_LOCK_OWNER_NONE;
        spin_unlock_unsafe(spin_lock_instance(MESH_HEAP_SPINLOCK_ID));
    }
}

extern void* __real_pvPortMalloc(size_t size);
extern void __real_vPortFree(void* ptr);
extern void __real_vTaskSuspendAll(void);
extern BaseType_t __real_xTaskResumeAll(void);
extern FuriThreadId __real_furi_thread_get_current_id(void);
extern size_t __real_memmgr_heap_get_max_free_block(void);
extern void __real_memmgr_heap_printf_free_blocks(void);

/* Core 0 needs the scheduler suspended while it owns the heap spinlock, so no
 * other core 0 task can be preempted into the allocator while the lock is
 * held.  The allocator's own inner suspend/resume pair nests inside it. */
void* __wrap_pvPortMalloc(size_t size) {
    if(get_core_num() == 0U) {
        __real_vTaskSuspendAll();
        mesh_heap_lock();
        void* result = __real_pvPortMalloc(size);
        mesh_heap_unlock();
        (void)__real_xTaskResumeAll();
        return result;
    }

    mesh_heap_lock();
    void* result = __real_pvPortMalloc(size);
    mesh_heap_unlock();
    return result;
}

void __wrap_vPortFree(void* ptr) {
    if(get_core_num() == 0U) {
        __real_vTaskSuspendAll();
        mesh_heap_lock();
        __real_vPortFree(ptr);
        mesh_heap_unlock();
        (void)__real_xTaskResumeAll();
        return;
    }

    mesh_heap_lock();
    __real_vPortFree(ptr);
    mesh_heap_unlock();
}

/* FreeRTOS scheduler primitives are valid only on core 0.  The non-preemptive
 * core 1 relies on the heap spinlock and keeps interrupts masked instead. */
void __wrap_vTaskSuspendAll(void) {
    if(get_core_num() == 0U) {
        __real_vTaskSuspendAll();
    }
}

BaseType_t __wrap_xTaskResumeAll(void) {
    if(get_core_num() != 0U) {
        return pdFALSE;
    }
    return __real_xTaskResumeAll();
}

/* Heap thread tracing calls furi_thread_get_current_id(); core 1 has no Furi
 * thread, so returning NULL makes traceMALLOC/traceFREE skip the trace dict. */
FuriThreadId __wrap_furi_thread_get_current_id(void) {
    if(get_core_num() != 0U) {
        return NULL;
    }
    return __real_furi_thread_get_current_id();
}

size_t __wrap_memmgr_heap_get_max_free_block(void) {
    if(get_core_num() == 0U) {
        __real_vTaskSuspendAll();
        mesh_heap_lock();
        size_t result = __real_memmgr_heap_get_max_free_block();
        mesh_heap_unlock();
        (void)__real_xTaskResumeAll();
        return result;
    }

    mesh_heap_lock();
    size_t result = __real_memmgr_heap_get_max_free_block();
    mesh_heap_unlock();
    return result;
}

void __wrap_memmgr_heap_printf_free_blocks(void) {
    if(get_core_num() == 0U) {
        __real_vTaskSuspendAll();
        mesh_heap_lock();
        __real_memmgr_heap_printf_free_blocks();
        mesh_heap_unlock();
        (void)__real_xTaskResumeAll();
        return;
    }

    mesh_heap_lock();
    __real_memmgr_heap_printf_free_blocks();
    mesh_heap_unlock();
}

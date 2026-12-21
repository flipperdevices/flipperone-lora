#include <furi_hal_memory.h>
#include <furi.h>

#include <rp2350_linker.h>
#include <pico.h>
#include <pico/runtime_init.h>
#include <hardware/sync.h>

#define FURI_HAL_MEMORY_HEAP_SPINLOCK_ID     PICO_SPINLOCK_ID_CLAIM_FREE_FIRST
#define FURI_HAL_MEMORY_HEAP_LOCK_OWNER_NONE (0xFFFFFFFFu)

static volatile uint32_t furi_hal_memory_heap_lock_owner =
    FURI_HAL_MEMORY_HEAP_LOCK_OWNER_NONE;
static volatile uint32_t furi_hal_memory_heap_lock_depth;

/* Claim the lock during preinit, before any C++ global constructor or SDK
 * library can allocate from the heap and before any other dynamic spinlock
 * claim can pick this slot. */
static void furi_hal_memory_heap_lock_init(void) {
    furi_hal_memory_heap_lock_owner = FURI_HAL_MEMORY_HEAP_LOCK_OWNER_NONE;
    furi_hal_memory_heap_lock_depth = 0U;
    spin_lock_claim(FURI_HAL_MEMORY_HEAP_SPINLOCK_ID);
    __dmb();
}
PICO_RUNTIME_INIT_FUNC(furi_hal_memory_heap_lock_init, "10000");

void furi_hal_memory_lock(void) {
    const uint32_t core = get_core_num();
    if(furi_hal_memory_heap_lock_owner == core) {
        furi_hal_memory_heap_lock_depth++;
        return;
    }
    spin_lock_unsafe_blocking(spin_lock_instance(FURI_HAL_MEMORY_HEAP_SPINLOCK_ID));
    furi_hal_memory_heap_lock_owner = core;
    furi_hal_memory_heap_lock_depth = 1U;
}

void furi_hal_memory_unlock(void) {
    const uint32_t depth = furi_hal_memory_heap_lock_depth - 1U;
    furi_hal_memory_heap_lock_depth = depth;
    if(depth == 0U) {
        furi_hal_memory_heap_lock_owner = FURI_HAL_MEMORY_HEAP_LOCK_OWNER_NONE;
        spin_unlock_unsafe(spin_lock_instance(FURI_HAL_MEMORY_HEAP_SPINLOCK_ID));
    }
}

static FuriHalMemoryRegion memory_regions[] = {
    {
        .start = (void*)&__heap_start,
        .size_bytes = 0,
    },
};

void furi_hal_memory_init(void) {
    memory_regions[0].size_bytes = (size_t)&__heap_end - (size_t)&__heap_start - PICO_STACK_SIZE;
}

void* furi_hal_memory_alloc(size_t size) {
    UNUSED(size);
    // TODO: implement
    return NULL;
}

size_t furi_hal_memory_get_free(void) {
    // TODO: implement
    return 0;
}

size_t furi_hal_memory_max_pool_block(void) {
    // TODO: implement
    return 0;
}

uint32_t furi_hal_memory_get_region_count(void) {
    return COUNT_OF(memory_regions);
}

const FuriHalMemoryRegion* furi_hal_memory_get_region(uint32_t index) {
    furi_check(index < COUNT_OF(memory_regions));
    return &memory_regions[index];
}

void furi_hal_memory_set_heap_track_mode(FuriHalMemoryHeapTrackMode mode) {
    UNUSED(mode);
    // TODO: implement
}

FuriHalMemoryHeapTrackMode furi_hal_memory_get_heap_track_mode(void) {
    // TODO: implement
    return FuriHalMemoryHeapTrackModeNone;
}

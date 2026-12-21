#include "mesh_ipc.h"

#include <furi.h>
#include <pico/multicore.h>
#include <pico/platform.h>
#include <pico/time.h>
#include <hardware/sync.h>
#include <hardware/structs/scb.h>
#include <furi_hal_power.h>
#include <string.h>

MeshIpcShared mesh_ipc_shared;

static uint32_t mesh_ipc_seq;

void mesh_ipc_ring_reset(MeshIpcRing* ring) {
    furi_check(ring);
    ring->head = 0;
    ring->tail = 0;
}

uint32_t mesh_ipc_ring_available(const MeshIpcRing* ring) {
    return ring->head - ring->tail;
}

uint32_t mesh_ipc_ring_space(const MeshIpcRing* ring) {
    return MESH_IPC_RING_SIZE - mesh_ipc_ring_available(ring);
}

uint32_t mesh_ipc_ring_write(MeshIpcRing* ring, const uint8_t* data, uint32_t len) {
    uint32_t space = mesh_ipc_ring_space(ring);
    if(len > space) {
        len = space;
    }
    if(len == 0) {
        return 0;
    }

    uint32_t head = ring->head;
    for(uint32_t i = 0; i < len; i++) {
        ring->buf[(head + i) & (MESH_IPC_RING_SIZE - 1U)] = data[i];
    }
    __dmb();
    ring->head = head + len;
    return len;
}

uint32_t mesh_ipc_ring_read(MeshIpcRing* ring, uint8_t* data, uint32_t len) {
    uint32_t available = mesh_ipc_ring_available(ring);
    if(len > available) {
        len = available;
    }
    if(len == 0) {
        return 0;
    }

    uint32_t tail = ring->tail;
    for(uint32_t i = 0; i < len; i++) {
        data[i] = ring->buf[(tail + i) & (MESH_IPC_RING_SIZE - 1U)];
    }
    __dmb();
    ring->tail = tail + len;
    return len;
}

void mesh_ipc_reset(void) {
    MeshIpcShared* shared = &mesh_ipc_shared;
    memset(&shared->mailbox, 0, sizeof(shared->mailbox));
    mesh_ipc_ring_reset(&shared->h2m);
    mesh_ipc_ring_reset(&shared->m2h);
    shared->core1_running = 0;
    shared->core1_in_ipc = 0;
    shared->flash_pause_req = 0;
    shared->flash_pause_ack = 0;
    shared->core1_ready = 0;
    shared->core1_error = 0;
    shared->host_connected = 0;
    shared->core1_message[0] = '\0';
    __dmb();
    mesh_ipc_seq = 0;
}

/*
 * Flash safety for core 1: while core 0 erases/programs flash, XIP is
 * disabled on the bus.  Core 1 normally runs protocol code from XIP flash, so
 * it is parked in a RAM-resident spin loop; inside mesh_ipc_call it only
 * executes RAM code and is already safe.
 */
static void __attribute__((noinline)) __not_in_flash_func(mesh_ipc_ram_copy)(
    uint8_t* dst,
    const uint8_t* src,
    uint32_t len) {
    volatile uint8_t* d = dst;
    const volatile uint8_t* s = src;
    while(len-- != 0U) {
        *d++ = *s++;
    }
}

static void __attribute__((noinline)) __not_in_flash_func(mesh_core1_flash_pause_point)(void) {
    if(mesh_ipc_shared.flash_pause_req == 0U) {
        return;
    }
    /* No core 1 ISR may run while core 0 has XIP disabled; park with
     * interrupts masked until the pause request is released. */
    uint32_t irq_state = save_and_disable_interrupts();
    mesh_ipc_shared.flash_pause_ack = 1U;
    __dmb();
    __sev();
    while(mesh_ipc_shared.flash_pause_req != 0U) {
        __wfe();
    }
    mesh_ipc_shared.flash_pause_ack = 0U;
    __dmb();
    __sev();
    restore_interrupts(irq_state);
}

bool mesh_flash_pause_core1(uint32_t timeout_ms) {
    MeshIpcShared* shared = &mesh_ipc_shared;
    if(shared->core1_running == 0U || shared->core1_in_ipc != 0U) {
        return true;
    }

    shared->flash_pause_ack = 0U;
    __dmb();
    shared->flash_pause_req = 1U;
    __dmb();
    mesh_ipc_wake_core1();

    uint64_t deadline = time_us_64() + (uint64_t)timeout_ms * 1000ULL;
    while(shared->flash_pause_ack == 0U) {
        if(shared->core1_in_ipc != 0U) {
            /* Core 1 entered the RAM-only IPC wait after the request */
            shared->flash_pause_req = 0U;
            __dmb();
            __sev();
            return true;
        }
        if(time_us_64() >= deadline) {
            shared->flash_pause_req = 0U;
            __dmb();
            __sev();
            return false;
        }
        tight_loop_contents();
    }
    __dmb();
    return true;
}

void mesh_flash_resume_core1(void) {
    MeshIpcShared* shared = &mesh_ipc_shared;
    if(shared->flash_pause_req == 0U) {
        return;
    }
    shared->flash_pause_req = 0U;
    __dmb();
    __sev();
    uint64_t deadline = time_us_64() + 100000ULL;
    while((shared->flash_pause_ack != 0U) && (time_us_64() < deadline)) {
        tight_loop_contents();
    }
}

int32_t __not_in_flash_func(mesh_ipc_call)(
    uint32_t op,
    int32_t arg0,
    int32_t arg1,
    int32_t arg2,
    const char* path,
    const uint8_t* wdata,
    uint32_t wlen,
    uint8_t* rdata,
    uint32_t rmax,
    uint32_t* rlen) {
    MeshIpcMailbox* mailbox = &mesh_ipc_shared.mailbox;

    /* Mask core 1 interrupts before advertising the IPC wait: core 0 treats
     * core1_in_ipc as already parked and may disable XIP for flash writes
     * immediately, so no core 1 ISR may run until the response is copied. */
    const bool is_core1 = get_core_num() != 0U;
    uint32_t irq_state = 0U;
    if(is_core1) {
        irq_state = save_and_disable_interrupts();
    }

    mesh_ipc_shared.core1_in_ipc = 1U;
    __dmb();

    if(wlen > MESH_IPC_DATA_MAX) {
        wlen = MESH_IPC_DATA_MAX;
    }

    uint32_t seq = ++mesh_ipc_seq;

    mailbox->op = op;
    mailbox->arg0 = arg0;
    mailbox->arg1 = arg1;
    mailbox->arg2 = arg2;
    mailbox->len = wlen;
    mailbox->path[0] = '\0';
    if(path != NULL) {
        size_t i = 0;
        while((i + 1U < MESH_IPC_PATH_MAX) && (path[i] != '\0')) {
            mailbox->path[i] = path[i];
            i++;
        }
        mailbox->path[i] = '\0';
    }
    if((wdata != NULL) && (wlen != 0U)) {
        mesh_ipc_ram_copy(mailbox->data, wdata, wlen);
    }
    mailbox->resp_len = 0;
    mailbox->result = 0;
    __dmb();
    mailbox->req_seq = seq;
    __dmb();

    multicore_fifo_push_blocking_inline(MESH_IPC_DOORBELL);

    while(mailbox->resp_seq != seq) {
        __wfe();
    }
    __dmb();

    int32_t result = mailbox->result;
    uint32_t n = mailbox->resp_len;
    if(rlen != NULL) {
        *rlen = n;
    }
    if((rdata != NULL) && (n != 0U)) {
        if(n > rmax) {
            n = rmax;
        }
        mesh_ipc_ram_copy(rdata, mailbox->data, n);
    }
    mesh_ipc_shared.core1_in_ipc = 0U;
    __dmb();
    if(is_core1) {
        restore_interrupts(irq_state);
    }
    return result;
}

void mesh_ipc_serial_write(const uint8_t* data, size_t len) {
    MeshIpcRing* ring = &mesh_ipc_shared.m2h;
    const uint8_t* p = data;
    size_t left = len;

    while(left > 0) {
        uint32_t written = mesh_ipc_ring_write(ring, p, (uint32_t)left);
        p += written;
        left -= written;
        if(left > 0) {
            /* give the host-connected core time to drain the ring */
            for(uint32_t spin = 0; spin < 256U; spin++) {
                __asm volatile("nop");
            }
            mesh_ipc_poll();
        }
    }
}

uint32_t mesh_ipc_serial_available(void) {
    return mesh_ipc_ring_available(&mesh_ipc_shared.h2m);
}

int mesh_ipc_serial_read_byte(void) {
    uint8_t byte;
    if(mesh_ipc_ring_read(&mesh_ipc_shared.h2m, &byte, 1) == 1U) {
        return (int)byte;
    }
    return -1;
}

bool mesh_ipc_serial_host_connected(void) {
    return mesh_ipc_shared.host_connected != 0U;
}

void __not_in_flash_func(mesh_ipc_wake_core1)(void) {
    __sev();
    /* SEV does not end a deep sleep, the FIFO interrupt does */
    if((mesh_ipc_shared.core1_sleeping != 0U) && multicore_fifo_wready()) {
        sio_hw->fifo_wr = MESH_IPC_WAKE;
    }
}

void __not_in_flash_func(mesh_ipc_idle)(void) {
    static uint64_t idle_us;

    mesh_core1_flash_pause_point();
    const uint32_t mode = mesh_ipc_shared.idle_mode;
    if(mode == (uint32_t)FuriHalPowerIdleOff) {
        return;
    }
    const uint32_t start = time_us_32();
    mesh_ipc_shared.core1_sleeping = 1U;
    __dmb();
    /* core 0 drops the mode before checking core1_sleeping */
    if((mode != (uint32_t)FuriHalPowerIdleDeep) ||
       ((mesh_ipc_shared.idle_mode == (uint32_t)FuriHalPowerIdleDeep) &&
        (mesh_ipc_shared.flash_pause_req == 0U))) {
        if(mode == (uint32_t)FuriHalPowerIdleDeep) {
            scb_hw->scr |= M33_SCR_SLEEPDEEP_BITS;
        }
        __wfe();
        scb_hw->scr &= ~M33_SCR_SLEEPDEEP_BITS;
    }
    mesh_ipc_shared.core1_sleeping = 0U;
    __dmb();
    idle_us += time_us_32() - start;
    mesh_ipc_shared.core1_idle_ms = (uint32_t)(idle_us / 1000ULL);
    mesh_core1_flash_pause_point();
}

void mesh_ipc_poll(void) {
    mesh_core1_flash_pause_point();
}

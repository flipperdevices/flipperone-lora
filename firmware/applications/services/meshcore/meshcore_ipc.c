#include "meshcore_ipc.h"

#include <furi.h>
#include <pico/multicore.h>
#include <pico/platform.h>
#include <pico/time.h>
#include <hardware/sync.h>
#include <string.h>

MeshcoreIpcShared meshcore_ipc_shared;

static uint32_t meshcore_ipc_seq;

void meshcore_ring_reset(MeshcoreIpcRing* ring) {
    furi_check(ring);
    ring->head = 0;
    ring->tail = 0;
}

uint32_t meshcore_ring_available(const MeshcoreIpcRing* ring) {
    return ring->head - ring->tail;
}

uint32_t meshcore_ring_space(const MeshcoreIpcRing* ring) {
    return MESHCORE_IPC_RING_SIZE - meshcore_ring_available(ring);
}

uint32_t meshcore_ring_write(MeshcoreIpcRing* ring, const uint8_t* data, uint32_t len) {
    uint32_t space = meshcore_ring_space(ring);
    if(len > space) {
        len = space;
    }
    if(len == 0) {
        return 0;
    }

    uint32_t head = ring->head;
    for(uint32_t i = 0; i < len; i++) {
        ring->buf[(head + i) & (MESHCORE_IPC_RING_SIZE - 1U)] = data[i];
    }
    __dmb();
    ring->head = head + len;
    return len;
}

uint32_t meshcore_ring_read(MeshcoreIpcRing* ring, uint8_t* data, uint32_t len) {
    uint32_t available = meshcore_ring_available(ring);
    if(len > available) {
        len = available;
    }
    if(len == 0) {
        return 0;
    }

    uint32_t tail = ring->tail;
    for(uint32_t i = 0; i < len; i++) {
        data[i] = ring->buf[(tail + i) & (MESHCORE_IPC_RING_SIZE - 1U)];
    }
    __dmb();
    ring->tail = tail + len;
    return len;
}

void meshcore_ipc_reset(void) {
    MeshcoreIpcShared* shared = &meshcore_ipc_shared;
    memset(&shared->mailbox, 0, sizeof(shared->mailbox));
    meshcore_ring_reset(&shared->h2m);
    meshcore_ring_reset(&shared->m2h);
    shared->radio_irq_seq = 0;
    shared->core1_running = 0;
    shared->core1_in_ipc = 0;
    shared->flash_pause_req = 0;
    shared->flash_pause_ack = 0;
    shared->core1_ready = 0;
    shared->core1_error = 0;
    shared->core1_message[0] = '\0';
    __dmb();
    meshcore_ipc_seq = 0;
}

/*
 * Flash safety for core 1: while core 0 erases/programs flash, XIP is
 * disabled on the bus.  Core 1 normally runs MeshCore from XIP flash, so it
 * is parked in a RAM-resident spin loop; inside meshcore_ipc_call it only
 * executes RAM code and is already safe.
 */
static void __attribute__((noinline)) __not_in_flash_func(meshcore_ram_copy)(
    uint8_t* dst,
    const uint8_t* src,
    uint32_t len) {
    volatile uint8_t* d = dst;
    const volatile uint8_t* s = src;
    while(len-- != 0U) {
        *d++ = *s++;
    }
}

static void __attribute__((noinline)) __not_in_flash_func(meshcore_core1_flash_pause_point)(void) {
    if(meshcore_ipc_shared.flash_pause_req == 0U) {
        return;
    }
    meshcore_ipc_shared.flash_pause_ack = 1U;
    __dmb();
    __sev();
    while(meshcore_ipc_shared.flash_pause_req != 0U) {
        __wfe();
    }
    meshcore_ipc_shared.flash_pause_ack = 0U;
    __dmb();
    __sev();
}

bool meshcore_flash_pause_core1(uint32_t timeout_ms) {
    MeshcoreIpcShared* shared = &meshcore_ipc_shared;
    if(shared->core1_running == 0U || shared->core1_in_ipc != 0U) {
        return true;
    }

    shared->flash_pause_ack = 0U;
    __dmb();
    shared->flash_pause_req = 1U;
    __dmb();
    __sev();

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

void meshcore_flash_resume_core1(void) {
    MeshcoreIpcShared* shared = &meshcore_ipc_shared;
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

int32_t __not_in_flash_func(meshcore_ipc_call)(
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
    MeshcoreIpcMailbox* mailbox = &meshcore_ipc_shared.mailbox;

    meshcore_ipc_shared.core1_in_ipc = 1U;
    __dmb();

    if(wlen > MESHCORE_IPC_DATA_MAX) {
        wlen = MESHCORE_IPC_DATA_MAX;
    }

    uint32_t seq = ++meshcore_ipc_seq;

    mailbox->op = op;
    mailbox->arg0 = arg0;
    mailbox->arg1 = arg1;
    mailbox->arg2 = arg2;
    mailbox->len = wlen;
    mailbox->path[0] = '\0';
    if(path != NULL) {
        size_t i = 0;
        while((i + 1U < MESHCORE_IPC_PATH_MAX) && (path[i] != '\0')) {
            mailbox->path[i] = path[i];
            i++;
        }
        mailbox->path[i] = '\0';
    }
    if((wdata != NULL) && (wlen != 0U)) {
        meshcore_ram_copy(mailbox->data, wdata, wlen);
    }
    mailbox->resp_len = 0;
    mailbox->result = 0;
    __dmb();
    mailbox->req_seq = seq;
    __dmb();

    multicore_fifo_push_blocking_inline(MESHCORE_IPC_DOORBELL);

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
        meshcore_ram_copy(rdata, mailbox->data, n);
    }
    meshcore_ipc_shared.core1_in_ipc = 0U;
    __dmb();
    return result;
}

void meshcore_ipc_serial_write(const uint8_t* data, size_t len) {
    MeshcoreIpcRing* ring = &meshcore_ipc_shared.m2h;
    const uint8_t* p = data;
    size_t left = len;

    while(left > 0) {
        uint32_t written = meshcore_ring_write(ring, p, (uint32_t)left);
        p += written;
        left -= written;
        if(left > 0) {
            /* give the host-connected core time to drain the ring */
            for(uint32_t spin = 0; spin < 256U; spin++) {
                __asm volatile("nop");
            }
            meshcore_ipc_poll();
        }
    }
}

uint32_t meshcore_ipc_serial_available(void) {
    return meshcore_ring_available(&meshcore_ipc_shared.h2m);
}

int meshcore_ipc_serial_read_byte(void) {
    uint8_t byte;
    if(meshcore_ring_read(&meshcore_ipc_shared.h2m, &byte, 1) == 1U) {
        return (int)byte;
    }
    return -1;
}

void meshcore_ipc_poll(void) {
    meshcore_core1_flash_pause_point();
}

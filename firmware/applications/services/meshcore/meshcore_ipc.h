/**
 * @file meshcore_ipc.h
 * @brief Shared core0 <-> core1 IPC for the MeshCore companion
 *
 * One synchronous mailbox carries every non-stream request: GPIO operations
 * for the MeshCore board, SX1262 driver calls, littlefs operations and
 * lifecycle messages.  Core 1 posts a request into the shared SRAM mailbox
 * and rings the SIO FIFO doorbell; the core 0 service event loop drains the
 * doorbell, performs the operation against the hardware it owns and completes
 * the mailbox.  Two lock-free SPSC rings carry the MeshCore CDC console bytes.
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Token pushed through the SIO FIFO to wake the core 0 service */
#define MESHCORE_IPC_DOORBELL (0x4D434931UL)

/** USB CDC interface index of the MeshCore companion console */
#define MESHCORE_CDC_IF_NUM   (2U)

/** Mailbox payload capacity (FS chunks and SX1262 SPI transfers) */
#define MESHCORE_IPC_DATA_MAX (512U)

/** Mailbox path buffer capacity, NUL-terminated */
#define MESHCORE_IPC_PATH_MAX (64U)

/** Console ring capacity in bytes, power of two */
#define MESHCORE_IPC_RING_SIZE (4096U)

/** Operation codes of the synchronous mailbox */
/** Payload capacity of one MeshCore radio packet */
#define MESHCORE_RADIO_MAX_PAYLOAD (255U)

/** MeshcoreRadioRxPacket flags */
#define MESHCORE_RADIO_RX_CRC_ERROR (1U << 0)
#define MESHCORE_RADIO_RX_HAS_CRC   (1U << 1)

typedef enum {
    MeshcoreIpcOpNone = 0,
    MeshcoreIpcOpPing,
    MeshcoreIpcOpGpioMode,
    MeshcoreIpcOpGpioWrite,
    MeshcoreIpcOpGpioRead,
    MeshcoreIpcOpRadio,
    MeshcoreIpcOpFs,
    MeshcoreIpcOpCore1Ready,
    MeshcoreIpcOpCore1Error,
    MeshcoreIpcOpSystemReboot,
} MeshcoreIpcOp;

/** Radio operations carried by MeshcoreIpcOpRadio (mailbox->arg0) */
typedef enum {
    MeshcoreRadioOpInit = 1, /**< data = MeshcoreRadioParams; reset + config */
    MeshcoreRadioOpConfigure, /**< data = MeshcoreRadioParams */
    MeshcoreRadioOpStartRx, /**< continuous RX, MeshCore IRQ masks */
    MeshcoreRadioOpStartTx, /**< data = packet bytes, len = length */
    MeshcoreRadioOpFinishTx, /**< clear IRQ flags + standby */
    MeshcoreRadioOpStandby,
    MeshcoreRadioOpSleep,
    MeshcoreRadioOpReset, /**< re-init chip + apply last configuration */
    MeshcoreRadioOpGetIrq, /**< result = IRQ flags */
    MeshcoreRadioOpClearIrq, /**< arg0 = IRQ mask to clear */
    MeshcoreRadioOpReadPacket, /**< resp = MeshcoreRadioRxPacket */
    MeshcoreRadioOpGetRssiInst, /**< resp = float dBm */
    MeshcoreRadioOpRandom, /**< arg0 = byte count (<=32), resp = bytes */
    MeshcoreRadioOpScanChannel, /**< LoRa CAD, resp = u8 detected */
} MeshcoreRadioOp;

/** Configuration sent from the MeshCore radio wrapper to core 0 */
typedef struct {
    uint32_t frequency_hz;
    uint32_t bandwidth_hz;
    uint8_t spreading_factor;
    uint8_t coding_rate; /**< LoRa denominator 5..8 */
    int8_t tx_power_dbm; /**< antenna power */
    uint8_t rx_boosted_gain;
    uint8_t preamble_symbols;
    uint8_t low_data_rate_optimize;
    uint8_t reserved;
} MeshcoreRadioParams;

/** Received packet returned by MeshcoreRadioOpReadPacket */
typedef struct {
    uint8_t length;
    uint8_t flags;
    float rssi;
    float snr;
    int32_t frequency_error;
    uint8_t payload[MESHCORE_RADIO_MAX_PAYLOAD];
} MeshcoreRadioRxPacket;

/** Filesystem operations carried by MeshcoreIpcOpFs */
typedef enum {
    MeshcoreFsOpOpen = 1, /**< arg0 = mode char -> handle; resp = {u8 state, name} */
    MeshcoreFsOpClose, /**< arg0 = handle -> 0/-1 */
    MeshcoreFsOpRead, /**< arg0 = handle, arg1 = len -> count; resp = data */
    MeshcoreFsOpWrite, /**< arg0 = handle, req data -> count */
    MeshcoreFsOpSeek, /**< arg0 = handle, arg1 = pos -> 0/-1 */
    MeshcoreFsOpTell, /**< arg0 = handle -> position */
    MeshcoreFsOpSize, /**< arg0 = handle -> size */
    MeshcoreFsOpAvail, /**< arg0 = handle -> bytes available */
    MeshcoreFsOpPeek, /**< arg0 = handle -> byte/-1 */
    MeshcoreFsOpNext, /**< arg0 = dir handle -> handle + {state, name} / -1 */
    MeshcoreFsOpExists, /**< path -> 1/0 */
    MeshcoreFsOpMkdir, /**< path -> 0/-1 */
    MeshcoreFsOpRemove, /**< path -> 0/-1 */
    MeshcoreFsOpInfo, /**< resp = {u32 total, u32 used} */
    MeshcoreFsOpBegin, /**< arg0 = formatOnFail -> 1/0 */
    MeshcoreFsOpFormat, /**< -> 0/-1 */
} MeshcoreFsOp;

/** File state codes shared with the FS shim */
#define MESHCORE_FS_STATE_INVALID 0U
#define MESHCORE_FS_STATE_FILE    1U
#define MESHCORE_FS_STATE_DIR     2U

typedef struct {
    volatile uint32_t req_seq; /**< core 1 -> core 0: request sequence */
    volatile uint32_t resp_seq; /**< core 0 -> core 1: completed sequence */
    volatile uint32_t op;
    volatile int32_t arg0;
    volatile int32_t arg1;
    volatile int32_t arg2;
    volatile uint32_t len;
    volatile int32_t result;
    volatile uint32_t resp_len;
    char path[MESHCORE_IPC_PATH_MAX];
    uint8_t data[MESHCORE_IPC_DATA_MAX];
} MeshcoreIpcMailbox;

typedef struct {
    volatile uint32_t head;
    volatile uint32_t tail;
    uint8_t buf[MESHCORE_IPC_RING_SIZE];
} MeshcoreIpcRing;

typedef struct {
    MeshcoreIpcMailbox mailbox;
    MeshcoreIpcRing h2m; /**< core 0 -> core 1 console input */
    MeshcoreIpcRing m2h; /**< core 1 -> core 0 console output */
    volatile uint32_t radio_irq_seq; /**< bumped by core 0 on DIO1 edges */
    volatile uint32_t core1_running; /**< core 1 is started (may be in startup) */
    volatile uint32_t core1_in_ipc; /**< core 1 is inside the RAM-resident IPC wait */
    volatile uint32_t flash_pause_req; /**< core 0 asks core 1 to park for flash */
    volatile uint32_t flash_pause_ack; /**< core 1 parked for flash */
    volatile uint32_t core1_ready;
    volatile uint32_t core1_error;
    char core1_message[64];
} MeshcoreIpcShared;

/** Shared SRAM mailbox and rings (same address on both cores) */
extern MeshcoreIpcShared meshcore_ipc_shared;

/** Reset the mailbox state and both console rings (core 0, core 1 stopped) */
void meshcore_ipc_reset(void);

/* ------------------------------------------------------------------------- *
 * Core 1 client API (called from core 1 only)
 * ------------------------------------------------------------------------- */

/**
 * Perform one synchronous request and wait for the core 0 completion.
 * Returns the handler result; response bytes are copied into rdata.
 */
int32_t meshcore_ipc_call(
    uint32_t op,
    int32_t arg0,
    int32_t arg1,
    int32_t arg2,
    const char* path,
    const uint8_t* wdata,
    uint32_t wlen,
    uint8_t* rdata,
    uint32_t rmax,
    uint32_t* rlen);

/** Write bytes into the MeshCore console output ring */
void meshcore_ipc_serial_write(const uint8_t* data, size_t len);

/** Bytes available in the MeshCore console input ring */
uint32_t meshcore_ipc_serial_available(void);

/** Read one byte from the console input ring, -1 when empty */
int meshcore_ipc_serial_read_byte(void);

/** Service core 1 housekeeping points (currently the flash pause point) */
void meshcore_ipc_poll(void);

/**
 * Park core 1 (when it is running normal MeshCore code) while core 0
 * disables XIP for a flash erase/program.  Core 1 already blocked inside
 * meshcore_ipc_call executes only RAM code and needs no parking.
 * Returns false if core 1 did not park within timeout_ms.
 */
bool meshcore_flash_pause_core1(uint32_t timeout_ms);

/** Release core 1 after the flash operation */
void meshcore_flash_resume_core1(void);

/* Ring helpers shared by both cores (SPSC, caller must be producer/consumer) */
uint32_t meshcore_ring_write(MeshcoreIpcRing* ring, const uint8_t* data, uint32_t len);
uint32_t meshcore_ring_read(MeshcoreIpcRing* ring, uint8_t* data, uint32_t len);
uint32_t meshcore_ring_available(const MeshcoreIpcRing* ring);
uint32_t meshcore_ring_space(const MeshcoreIpcRing* ring);
void meshcore_ring_reset(MeshcoreIpcRing* ring);

#ifdef __cplusplus
}
#endif

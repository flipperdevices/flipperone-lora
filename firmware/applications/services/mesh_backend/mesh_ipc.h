/**
 * @file mesh_ipc.h
 * @brief Shared core 0 <-> core 1 IPC for mesh protocol backends
 *
 * One synchronous mailbox carries every non-stream request: SX1262 driver
 * calls, littlefs operations and lifecycle messages.  Core 1
 * posts a request into the shared SRAM mailbox and rings the SIO FIFO
 * doorbell; the core 0 mesh_backend service event loop drains the doorbell,
 * performs the operation against the hardware it owns and completes the
 * mailbox.  Two lock-free SPSC rings carry the mesh console CDC bytes.
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Token pushed through the SIO FIFO to wake the core 0 service */
#define MESH_IPC_DOORBELL (0x4D434931UL)

/** Token pushed core 0 -> core 1 on SIO FIFO to raise the radio event IRQ */
#define MESH_IPC_RADIO_EVENT (0x52414449UL)

/** FIFO token (core 0 -> core 1): leave mesh_ipc_idle(), nothing else */
#define MESH_IPC_WAKE (0x57414B45UL)

/** USB CDC interface index of the mesh console */
#define MESH_CDC_IF_NUM   (2U)

/** Mailbox payload capacity (FS chunks and SX1262 packet buffers) */
#define MESH_IPC_DATA_MAX (512U)

/** Mailbox path buffer capacity, NUL-terminated */
#define MESH_IPC_PATH_MAX (128U)

/** Console ring capacity in bytes, power of two */
#define MESH_IPC_RING_SIZE (4096U)

/** Payload capacity of one radio packet */
#define MESH_RADIO_MAX_PAYLOAD (255U)

/** MeshRadioRxPacket flags */
#define MESH_RADIO_RX_CRC_ERROR (1U << 0)
#define MESH_RADIO_RX_HAS_CRC   (1U << 1)

typedef enum {
    MeshIpcOpNone = 0,
    MeshIpcOpPing,
    MeshIpcOpRadio,
    MeshIpcOpFs,
    MeshIpcOpCore1Ready,
    MeshIpcOpCore1Error,
    MeshIpcOpSystemReboot,
} MeshIpcOp;

/** Radio operations carried by MeshIpcOpRadio (mailbox->arg0) */
typedef enum {
    MeshRadioOpInit = 1, /**< data = MeshRadioParams; reset + config */
    MeshRadioOpConfigure, /**< data = MeshRadioParams */
    MeshRadioOpStartRx, /**< continuous RX, protocol IRQ masks */
    MeshRadioOpStartTx, /**< data = packet bytes, len = length */
    MeshRadioOpFinishTx, /**< clear IRQ flags + standby */
    MeshRadioOpStandby,
    MeshRadioOpSleep,
    MeshRadioOpReset, /**< re-init chip + apply last configuration */
    MeshRadioOpGetIrq, /**< result = IRQ flags */
    MeshRadioOpClearIrq, /**< arg0 = IRQ mask to clear */
    MeshRadioOpReadPacket, /**< resp = MeshRadioRxPacket */
    MeshRadioOpGetRssiInst, /**< resp = float dBm */
    MeshRadioOpRandom, /**< arg0 = byte count (<=32), resp = bytes */
    MeshRadioOpScanChannel, /**< LoRa CAD, resp = u8 detected */
} MeshRadioOp;

/** Configuration sent from a protocol radio adapter to core 0 */
typedef struct {
    uint32_t frequency_hz;
    uint32_t bandwidth_hz;
    uint16_t sync_word;
    uint8_t spreading_factor;
    uint8_t coding_rate; /**< LoRa denominator 5..8 */
    int8_t tx_power_dbm; /**< antenna power */
    uint8_t rx_boosted_gain;
    uint8_t preamble_symbols;
    uint8_t low_data_rate_optimize;
    uint8_t crc_enabled;
    uint8_t implicit_header;
    uint8_t iq_inverted;
} MeshRadioParams;

/** Received packet returned by MeshRadioOpReadPacket */
typedef struct {
    uint8_t length;
    uint8_t flags;
    float rssi;
    float snr;
    int32_t frequency_error;
    uint8_t payload[MESH_RADIO_MAX_PAYLOAD];
} MeshRadioRxPacket;

/** Filesystem operations carried by MeshIpcOpFs */
typedef enum {
    MeshFsOpOpen = 1, /**< arg0 = mode char -> handle; resp = {u8 state, name} */
    MeshFsOpClose, /**< arg0 = handle -> 0/-1 */
    MeshFsOpRead, /**< arg0 = handle, arg1 = len -> count; resp = data */
    MeshFsOpWrite, /**< arg0 = handle, req data -> count */
    MeshFsOpSeek, /**< arg0 = handle, arg1 = pos -> 0/-1 */
    MeshFsOpTell, /**< arg0 = handle -> position */
    MeshFsOpSize, /**< arg0 = handle -> size */
    MeshFsOpAvail, /**< arg0 = handle -> bytes available */
    MeshFsOpPeek, /**< arg0 = handle -> byte/-1 */
    MeshFsOpNext, /**< arg0 = dir handle -> handle + {state, name} / -1 */
    MeshFsOpExists, /**< path -> 1/0 */
    MeshFsOpMkdir, /**< path -> 0/-1 */
    MeshFsOpRemove, /**< path -> 0/-1 */
    MeshFsOpInfo, /**< resp = {u32 total, u32 used} */
    MeshFsOpBegin, /**< arg0 = formatOnFail -> 1/0 */
    MeshFsOpFormat, /**< -> 0/-1 */
    MeshFsOpRename, /**< path = from, data = NUL-terminated to -> 0/-1 */
} MeshFsOp;

/** File state codes shared with the FS shim */
#define MESH_FS_STATE_INVALID 0U
#define MESH_FS_STATE_FILE    1U
#define MESH_FS_STATE_DIR     2U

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
    char path[MESH_IPC_PATH_MAX];
    uint8_t data[MESH_IPC_DATA_MAX];
} MeshIpcMailbox;

typedef struct {
    volatile uint32_t head;
    volatile uint32_t tail;
    uint8_t buf[MESH_IPC_RING_SIZE];
} MeshIpcRing;

typedef struct {
    MeshIpcMailbox mailbox;
    MeshIpcRing h2m; /**< core 0 -> core 1 console input */
    MeshIpcRing m2h; /**< core 1 -> core 0 console output */
    volatile uint32_t core1_running; /**< core 1 is started (may be in startup) */
    volatile uint32_t core1_in_ipc; /**< core 1 is inside the RAM-resident IPC wait */
    volatile uint32_t flash_pause_req; /**< core 0 asks core 1 to park for flash */
    volatile uint32_t flash_pause_ack; /**< core 1 parked for flash */
    volatile uint32_t core1_ready;
    volatile uint32_t core1_error;
    volatile uint32_t host_connected; /**< core 0 -> core 1: Mesh Console port open (DTR) */
    volatile uint32_t idle_mode; /**< core 0 -> core 1: FuriHalPowerIdle */
    volatile uint32_t core1_idle_ms; /**< core 1 -> core 0: total time asleep */
    volatile uint32_t core1_sleeping; /**< core 1 is inside mesh_ipc_idle() */
    char core1_message[64];
} MeshIpcShared;

/** Shared SRAM mailbox and rings (same address on both cores) */
extern MeshIpcShared mesh_ipc_shared;

/** Reset the mailbox state and both console rings (core 0, core 1 stopped) */
void mesh_ipc_reset(void);

/* ------------------------------------------------------------------------- *
 * Core 1 client API (called from core 1 only)
 * ------------------------------------------------------------------------- */

/**
 * Perform one synchronous request and wait for the core 0 completion.
 * Returns the handler result; response bytes are copied into rdata.
 */
int32_t mesh_ipc_call(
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

/** Write bytes into the mesh console output ring */
void mesh_ipc_serial_write(const uint8_t* data, size_t len);

/** Bytes available in the mesh console input ring */
uint32_t mesh_ipc_serial_available(void);

/** Read one byte from the console input ring, -1 when empty */
int mesh_ipc_serial_read_byte(void);

/** True while a host has the Mesh Console port open */
bool mesh_ipc_serial_host_connected(void);

/** Sleep core 1 until a radio event, host data or the periodic core 0 wake-up */
void mesh_ipc_idle(void);

/** Core 0: wake core 1 out of mesh_ipc_idle() */
void mesh_ipc_wake_core1(void);

/** Service core 1 housekeeping points (currently the flash pause point) */
void mesh_ipc_poll(void);

/**
 * Park core 1 (when it is running normal protocol code) while core 0
 * disables XIP for a flash erase/program.  Core 1 already blocked inside
 * mesh_ipc_call executes only RAM code and needs no parking.
 * Returns false if core 1 did not park within timeout_ms.
 */
bool mesh_flash_pause_core1(uint32_t timeout_ms);

/** Release core 1 after the flash operation */
void mesh_flash_resume_core1(void);

/* Ring helpers shared by both cores (SPSC, caller must be producer/consumer) */
uint32_t mesh_ipc_ring_write(MeshIpcRing* ring, const uint8_t* data, uint32_t len);
uint32_t mesh_ipc_ring_read(MeshIpcRing* ring, uint8_t* data, uint32_t len);
uint32_t mesh_ipc_ring_available(const MeshIpcRing* ring);
uint32_t mesh_ipc_ring_space(const MeshIpcRing* ring);
void mesh_ipc_ring_reset(MeshIpcRing* ring);

#ifdef __cplusplus
}
#endif

#pragma once

#include "sx1262.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define SX1262_BUSY_TIMEOUT_MS   (100U)
#define SX1262_CALIBRATE_TIME_MS (10U)

/** Driver instance shared by the sx1262_* modules.
 *
 *  The working buffers are used for every SPI transaction, so the radio service
 *  serializes access (one caller at a time). */
struct Sx1262 {
    const Sx1262Bus* bus;
    Sx1262Config config;
    bool configured;
    bool sleeping;
    /** Calibration image band the chip is currently calibrated for, 0xFF when
     *  unknown (after reset, a full calibration sets it again) */
    uint8_t calibrated_band;
    /** Standby on the crystal instead of the RC oscillator: keeps the TCXO
     *  running and removes its start-up delay from every turn-around */
    bool keep_xtal_on;
    uint8_t tx_buffer[264];
    uint8_t rx_buffer[264];
};

/* --- sx1262_io.c: command and register access ------------------------------ */

/** Wait for the chip to release BUSY (or report that it did not). */
bool sx1262_io_wait_busy(Sx1262* instance);

/** Write command: [opcode][params/data...], status byte on MISO at offset 1. */
Sx1262Status sx1262_io_write_command(Sx1262* instance, uint8_t opcode, const uint8_t* data, size_t len);

/** Read command: [opcode][params...][NOP...], data starts at offset cmd_len + 1. */
Sx1262Status sx1262_io_read_command(
    Sx1262* instance,
    const uint8_t* cmd,
    size_t cmd_len,
    uint8_t* data,
    size_t len);

/** Leave sleep mode with a bare NSS edge (no BUSY handshake). */
Sx1262Status sx1262_io_ensure_awake(Sx1262* instance);

/** Drive the board's RF switch to the Rx path. */
void sx1262_io_set_rx_enable(Sx1262* instance, bool enable);

/* --- sx1262_config.c: packet parameters ------------------------------------ */

/** Program SetPacketParams for the current configuration. */
Sx1262Status sx1262_config_apply_packet_params(Sx1262* instance, uint8_t payload_len);

#include "sx1262_i.h"
#include "sx1262_regs.h"

#include <assert.h>
#include <stdlib.h>
#include <string.h>

bool sx1262_io_wait_busy(Sx1262* instance) {
    return instance->bus->wait_busy(instance->bus->context, SX1262_BUSY_TIMEOUT_MS);
}

static bool sx1262_bus_transfer(Sx1262* instance, const uint8_t* tx, uint8_t* rx, size_t len) {
    if(!sx1262_io_wait_busy(instance)) {
        return false;
    }
    if(!instance->bus->transfer(instance->bus->context, tx, rx, len)) {
        return false;
    }
    return sx1262_io_wait_busy(instance);
}

/* Exiting sleep needs a bare NSS falling edge: while the chip sleeps the BUSY
 * line may stay high, so the usual "wait for BUSY, transfer, wait again" path
 * would burn its 100 ms timeout on every command and stall the radio service. */
Sx1262Status sx1262_io_ensure_awake(Sx1262* instance) {
    if(!instance->sleeping) {
        return Sx1262StatusOk;
    }

    const uint8_t nop = SX1262_CMD_NOP;
    uint8_t dummy = 0;
    if(!instance->bus->transfer(instance->bus->context, &nop, &dummy, 1)) {
        return Sx1262StatusTimeout;
    }
    instance->bus->delay_ms(instance->bus->context, 1);
    instance->sleeping = false;
    return Sx1262StatusOk;
}

void sx1262_io_set_rx_enable(Sx1262* instance, bool enable) {
    if(instance->bus->set_rx_enable != NULL) {
        instance->bus->set_rx_enable(instance->bus->context, enable);
    }
}

static Sx1262Status sx1262_check_status(uint8_t status) {
    /* The command status field is sticky: after an operation that expired
     * (SetRx reaching its RxTimeout) the chip keeps reporting CMD_TIMEOUT for
     * the next command(s) while still answering them correctly, and the
     * response data is valid. Only a command the chip rejected is an error,
     * otherwise the RxTimeout IRQ that follows a timed out SetRx would be
     * lost together with the whole reception state. */
    switch(status & SX1262_STATUS_CMD_MASK) {
    case SX1262_STATUS_CMD_INVALID:
    case SX1262_STATUS_CMD_FAILED:
        return Sx1262StatusError;
    default:
        return Sx1262StatusOk;
    }
}

/**
 * Write command: [opcode][params/data...], status byte on MISO at offset 1.
 */
Sx1262Status sx1262_io_write_command(Sx1262* instance, uint8_t opcode, const uint8_t* data, size_t len) {
    Sx1262Status wake_status = sx1262_io_ensure_awake(instance);
    if(wake_status != Sx1262StatusOk) {
        return wake_status;
    }

    if((len + 1) > sizeof(instance->tx_buffer)) {
        return Sx1262StatusInvalidParameter;
    }

    instance->tx_buffer[0] = opcode;
    if(len > 0) {
        /* memmove: callers may pass data that lives in the tx buffer itself */
        memmove(&instance->tx_buffer[1], data, len);
    }

    if(!sx1262_bus_transfer(instance, instance->tx_buffer, instance->rx_buffer, len + 1)) {
        return Sx1262StatusTimeout;
    }

    if(len > 0) {
        return sx1262_check_status(instance->rx_buffer[1]);
    }
    return Sx1262StatusOk;
}

/**
 * Read command: [opcode][params...][NOP...], response data starts on MISO
 * at offset cmd_len + 1, status byte is at offset 1.
 */
Sx1262Status sx1262_io_read_command(
    Sx1262* instance,
    const uint8_t* cmd,
    size_t cmd_len,
    uint8_t* data,
    size_t len) {
    Sx1262Status wake_status = sx1262_io_ensure_awake(instance);
    if(wake_status != Sx1262StatusOk) {
        return wake_status;
    }

    if((cmd_len + len + 1) > sizeof(instance->tx_buffer)) {
        return Sx1262StatusInvalidParameter;
    }

    memcpy(instance->tx_buffer, cmd, cmd_len);
    memset(&instance->tx_buffer[cmd_len], SX1262_CMD_NOP, len + 1);

    if(!sx1262_bus_transfer(instance, instance->tx_buffer, instance->rx_buffer, cmd_len + len + 1)) {
        return Sx1262StatusTimeout;
    }

    Sx1262Status status = sx1262_check_status(instance->rx_buffer[1]);
    if(status != Sx1262StatusOk) {
        return status;
    }

    if(len > 0 && data != NULL) {
        memcpy(data, &instance->rx_buffer[cmd_len + 1], len);
    }
    return Sx1262StatusOk;
}

uint16_t sx1262_get_irq_status(Sx1262* instance) {
    assert(instance != NULL);

    uint8_t data[2];
    if(sx1262_io_read_command(instance, (const uint8_t[]){SX1262_CMD_GET_IRQ_STATUS}, 1, data, 2) != Sx1262StatusOk) {
        return SX1262_IRQ_NONE;
    }
    return ((uint16_t)data[0] << 8) | data[1];
}

Sx1262Status sx1262_clear_irq_status(Sx1262* instance, uint16_t mask) {
    assert(instance != NULL);

    uint8_t data[2] = {(uint8_t)(mask >> 8), (uint8_t)(mask & 0xFF)};
    return sx1262_io_write_command(instance, SX1262_CMD_CLEAR_IRQ_STATUS, data, 2);
}

Sx1262Status sx1262_get_status(Sx1262* instance, uint8_t* status) {
    assert(instance != NULL);
    assert(status != NULL);

    uint8_t rx[2];
    uint8_t tx[2] = {SX1262_CMD_GET_STATUS, SX1262_CMD_NOP};
    if(!sx1262_bus_transfer(instance, tx, rx, 2)) {
        return Sx1262StatusTimeout;
    }
    *status = rx[1];
    return Sx1262StatusOk;
}

Sx1262Status sx1262_get_device_errors(Sx1262* instance, uint16_t* errors) {
    assert(instance != NULL);
    assert(errors != NULL);

    uint8_t data[2];
    Sx1262Status status = sx1262_io_read_command(instance, (const uint8_t[]){SX1262_CMD_GET_DEVICE_ERRORS}, 1, data, 2);
    if(status != Sx1262StatusOk) return status;

    *errors = ((uint16_t)data[0] << 8) | data[1];
    return Sx1262StatusOk;
}

Sx1262Status sx1262_read_register(Sx1262* instance, uint16_t address, uint8_t* data, size_t len) {
    assert(instance != NULL);
    assert(data != NULL);

    uint8_t cmd[3] = {
        SX1262_CMD_READ_REGISTER,
        (uint8_t)(address >> 8),
        (uint8_t)(address & 0xFF),
    };
    return sx1262_io_read_command(instance, cmd, 3, data, len);
}

Sx1262Status sx1262_write_register(Sx1262* instance, uint16_t address, const uint8_t* data, size_t len) {
    assert(instance != NULL);
    assert(data != NULL);

    if((len + 2) > (sizeof(instance->tx_buffer) - 1)) {
        return Sx1262StatusInvalidParameter;
    }

    /* [opcode][address hi][address lo][data...] */
    instance->tx_buffer[0] = SX1262_CMD_WRITE_REGISTER;
    instance->tx_buffer[1] = (uint8_t)(address >> 8);
    instance->tx_buffer[2] = (uint8_t)(address & 0xFF);
    memcpy(&instance->tx_buffer[3], data, len);
    return sx1262_io_write_command(instance, instance->tx_buffer[0], &instance->tx_buffer[1], len + 2);
}

Sx1262Status sx1262_read_buffer(Sx1262* instance, uint8_t offset, uint8_t* data, size_t len) {
    assert(instance != NULL);
    assert(data != NULL);

    uint8_t cmd[2] = {SX1262_CMD_READ_BUFFER, offset};
    return sx1262_io_read_command(instance, cmd, 2, data, len);
}

Sx1262Status sx1262_write_buffer(Sx1262* instance, uint8_t offset, const uint8_t* data, size_t len) {
    assert(instance != NULL);
    assert(data != NULL);

    if((len + 1) > (sizeof(instance->tx_buffer) - 1)) {
        return Sx1262StatusInvalidParameter;
    }

    /* stage at [1..] so write_command can prepend the opcode at [0] */
    instance->tx_buffer[1] = offset;
    memmove(&instance->tx_buffer[2], data, len);
    return sx1262_io_write_command(instance, SX1262_CMD_WRITE_BUFFER, &instance->tx_buffer[1], len + 1);
}

Sx1262Status sx1262_get_random_number(Sx1262* instance, uint32_t* number) {
    assert(instance != NULL);
    assert(number != NULL);

    uint8_t data[4];
    Sx1262Status status = sx1262_io_read_command(instance, (const uint8_t[]){SX1262_CMD_SET_GET_RANDOM_NUMBER}, 1, data, 4);
    if(status != Sx1262StatusOk) return status;

    *number = ((uint32_t)data[0] << 24) | ((uint32_t)data[1] << 16) | ((uint32_t)data[2] << 8) | data[3];
    return Sx1262StatusOk;
}

Sx1262Status sx1262_get_rssi_inst(Sx1262* instance, float* rssi) {
    assert(instance != NULL);
    assert(rssi != NULL);

    uint8_t data;
    Sx1262Status status = sx1262_io_read_command(instance, (const uint8_t[]){SX1262_CMD_GET_RSSI_INST}, 1, &data, 1);
    if(status != Sx1262StatusOk) return status;

    *rssi = sx1262_rssi_to_dbm(data);
    return Sx1262StatusOk;
}

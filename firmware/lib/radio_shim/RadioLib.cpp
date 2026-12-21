/*
 * Minimal RadioLib-compatible facade implemented over the mesh radio IPC.
 *
 * Every method maps to a MeshRadioOp request handled by mesh_radio_server on
 * core 0, which drives the shared Sx1262 driver exactly like MeshCore does.
 */
#include "RadioLib.h"

#include <string.h>

namespace {

int32_t radio_ipc(
    MeshRadioOp op,
    int32_t arg0 = 0,
    const void* wdata = NULL,
    uint32_t wlen = 0,
    void* rdata = NULL,
    uint32_t rmax = 0,
    uint32_t* rlen = NULL) {
    return mesh_ipc_call(
        MeshIpcOpRadio,
        (int32_t)op,
        arg0,
        0,
        NULL,
        (const uint8_t*)wdata,
        wlen,
        (uint8_t*)rdata,
        rmax,
        rlen);
}

int16_t map_status(int32_t status) {
    return (status == 0) ? RADIOLIB_ERR_NONE : RADIOLIB_ERR_SPI_CMD_FAILED;
}

uint32_t lora_irq_mask_for_type(RadioLibIrqType_t irq) {
    switch(irq) {
    case RADIOLIB_IRQ_TX_DONE:
        return RADIOLIB_SX126X_IRQ_TX_DONE;
    case RADIOLIB_IRQ_RX_DONE:
        return RADIOLIB_SX126X_IRQ_RX_DONE;
    case RADIOLIB_IRQ_PREAMBLE_DETECTED:
        return RADIOLIB_SX126X_IRQ_PREAMBLE_DETECTED;
    case RADIOLIB_IRQ_SYNC_WORD_VALID:
        return RADIOLIB_SX126X_IRQ_SYNC_WORD_VALID;
    case RADIOLIB_IRQ_HEADER_VALID:
        return RADIOLIB_SX126X_IRQ_HEADER_VALID;
    case RADIOLIB_IRQ_HEADER_ERR:
        return RADIOLIB_SX126X_IRQ_HEADER_ERR;
    case RADIOLIB_IRQ_CRC_ERR:
        return RADIOLIB_SX126X_IRQ_CRC_ERR;
    case RADIOLIB_IRQ_CAD_DONE:
        return RADIOLIB_SX126X_IRQ_CAD_DONE;
    case RADIOLIB_IRQ_CAD_DETECTED:
        return RADIOLIB_SX126X_IRQ_CAD_DETECTED;
    case RADIOLIB_IRQ_TIMEOUT:
        return RADIOLIB_SX126X_IRQ_TIMEOUT;
    default:
        return 0;
    }
}

} // namespace

/* ------------------------------------------------------------------------- */
/* PhysicalLayer helpers                                                     */
/* ------------------------------------------------------------------------- */

int16_t PhysicalLayer::checkIrq(RadioLibIrqType_t irq) {
    uint32_t mask = lora_irq_mask_for_type(irq);
    if(mask == 0) {
        return 0;
    }
    return (getIrqFlags() & mask) != 0 ? 1 : 0;
}

int32_t PhysicalLayer::random(int32_t max) {
    if(max <= 1) {
        return 0;
    }
    return (int32_t)(randomByte() % (uint32_t)max);
}

int32_t PhysicalLayer::random(int32_t min, int32_t max) {
    if(max <= min) {
        return min;
    }
    uint32_t span = (uint32_t)(max - min);
    return min + (int32_t)(randomByte() % span);
}

/* ------------------------------------------------------------------------- */
/* SX1262                                                                    */
/* ------------------------------------------------------------------------- */

SX1262::SX1262(Module* mod_ref)
    : mod(mod_ref)
    , spreadingFactor(9)
    , freqMHz(906.875f)
    , begun(false)
    , dirty(false)
    , crcEnabled(true)
    , implicitHeader(false)
    , iqInverted(false)
    , rxBoosted(true)
    , bwKhz(250.0f)
    , cr(5)
    , syncWord(0x2b)
    , power(22)
    , preambleLength(16)
    , dio1Action(NULL)
    , rxFlags(0)
    , rxLoaded(false) {
    memset(&params, 0, sizeof(params));
    memset(&lastRx, 0, sizeof(lastRx));
}

void SX1262::fillParams() {
    memset(&params, 0, sizeof(params));
    float freq_hz = freqMHz * 1000000.0f;
    float bw_hz = bwKhz * 1000.0f;
    params.frequency_hz = (uint32_t)(freq_hz + 0.5f);
    params.bandwidth_hz = (uint32_t)(bw_hz + 0.5f);
    params.sync_word = syncWord;
    params.spreading_factor = spreadingFactor;
    params.coding_rate = cr;
    params.tx_power_dbm = power;
    params.rx_boosted_gain = rxBoosted ? 1U : 0U;
    params.preamble_symbols = (preambleLength > 255U) ? 255U : (uint8_t)preambleLength;
    params.low_data_rate_optimize =
        (((float)(1U << spreadingFactor) / (bwKhz > 0.0f ? bwKhz : 125.0f)) >= 16.0f) ? 1U : 0U;
    params.crc_enabled = crcEnabled ? 1U : 0U;
    params.implicit_header = implicitHeader ? 1U : 0U;
    params.iq_inverted = iqInverted ? 1U : 0U;
}

int16_t SX1262::applyPending() {
    if(!dirty) {
        return RADIOLIB_ERR_NONE;
    }
    fillParams();
    int32_t status = radio_ipc(
        MeshRadioOpConfigure, 0, &params, sizeof(params), NULL, 0, NULL);
    if(status != 0) {
        return map_status(status);
    }
    dirty = false;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::begin(float freq, float bw, uint8_t spread, uint8_t coding_rate,
                      uint8_t sync, int8_t out_power, uint16_t preamble,
                      float tcxoVoltage, bool useRegulatorLDO) {
    (void)tcxoVoltage;
    (void)useRegulatorLDO;
    freqMHz = freq;
    bwKhz = bw;
    spreadingFactor = spread;
    cr = coding_rate;
    syncWord = sync;
    power = out_power;
    preambleLength = preamble;
    crcEnabled = true;
    implicitHeader = false;
    iqInverted = false;
    rxBoosted = true;
    fillParams();
    int32_t status = radio_ipc(
        MeshRadioOpInit, 0, &params, sizeof(params), NULL, 0, NULL);
    if(status != 0) {
        begun = false;
        return RADIOLIB_ERR_CHIP_NOT_FOUND;
    }
    begun = true;
    dirty = false;
    rxLoaded = false;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setSpreadingFactor(uint8_t spread) {
    if(spread < 5 || spread > 12) {
        return RADIOLIB_ERR_INVALID_SPREADING_FACTOR;
    }
    spreadingFactor = spread;
    dirty = true;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setBandwidth(float bw) {
    if(bw <= 0.0f || bw > 510.0f) {
        return RADIOLIB_ERR_INVALID_BANDWIDTH;
    }
    bwKhz = bw;
    dirty = true;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setCodingRate(uint8_t coding_rate) {
    if(coding_rate < 4 || coding_rate > 8) {
        return RADIOLIB_ERR_INVALID_CODING_RATE;
    }
    cr = coding_rate;
    dirty = true;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setSyncWord(uint8_t sync, uint8_t controlBits) {
    (void)controlBits;
    syncWord = sync;
    dirty = true;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setCurrentLimit(float currentLimit) {
    if(currentLimit < 0.0f || currentLimit > 140.0f) {
        return RADIOLIB_ERR_INVALID_CURRENT_LIMIT;
    }
    /* The core 0 radio server applies the board OCP limit (140 mA). */
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setPreambleLength(size_t preamble) {
    if(preamble == 0) {
        return RADIOLIB_ERR_INVALID_PREAMBLE_LENGTH;
    }
    preambleLength = (uint16_t)preamble;
    dirty = true;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setFrequency(float freq) {
    if(freq <= 0.0f) {
        return RADIOLIB_ERR_INVALID_FREQUENCY;
    }
    freqMHz = freq;
    dirty = true;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setOutputPower(int8_t out_power) {
    if(out_power < -9 || out_power > 22) {
        return RADIOLIB_ERR_INVALID_OUTPUT_POWER;
    }
    power = out_power;
    dirty = true;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setPaRampTime(uint8_t rampTime) {
    (void)rampTime;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setDio2AsRfSwitch(bool enable) {
    (void)enable;
    /* Board configuration enables DIO2 as the RF switch in the core 0 driver. */
    return RADIOLIB_ERR_NONE;
}

void SX1262::setRfSwitchPins(uint32_t rxEn, uint32_t txEn) {
    /* Core 0 radio_frontend owns the receive front-end and TX LED; core 1 has
     * no RF switch pins to drive. */
    (void)rxEn;
    (void)txEn;
}

int16_t SX1262::setRxBoostedGainMode(bool rxbgm, bool persist) {
    (void)persist;
    rxBoosted = rxbgm;
    dirty = true;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setCRC(uint8_t len) {
    crcEnabled = (len != 0);
    dirty = true;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::setTxParams(uint8_t pwr, uint8_t rampTime) {
    (void)rampTime;
    power = (int8_t)pwr;
    dirty = true;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::calibrateImage(float freq) {
    (void)freq;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::standby() {
    return standby(RADIOLIB_SX126X_STANDBY_RC, true);
}

int16_t SX1262::standby(uint8_t mode) {
    (void)mode;
    return standby(mode, true);
}

int16_t SX1262::standby(uint8_t mode, bool wakeup) {
    (void)mode;
    (void)wakeup;
    rxLoaded = false;
    return map_status(radio_ipc(MeshRadioOpStandby));
}

int16_t SX1262::sleep(bool retainConfig) {
    (void)retainConfig;
    rxLoaded = false;
    return map_status(radio_ipc(MeshRadioOpSleep));
}

int16_t SX1262::startReceiveDutyCycleAuto(uint16_t senderPreambleLength,
                                          uint16_t minSymbols,
                                          RadioLibIrqFlags_t irqFlags,
                                          RadioLibIrqFlags_t irqMask) {
    (void)senderPreambleLength;
    (void)minSymbols;
    (void)irqFlags;
    (void)irqMask;
    return SX1262::startReceive();
}

int16_t SX1262::startReceive() {
    int16_t err = applyPending();
    if(err != RADIOLIB_ERR_NONE) {
        return err;
    }
    rxLoaded = false;
    rxFlags = 0;
    return map_status(radio_ipc(MeshRadioOpStartRx));
}

int16_t SX1262::startReceive(uint32_t timeout, uint32_t irqFlags, uint32_t irqMask, uint32_t mode) {
    (void)timeout;
    (void)irqFlags;
    (void)irqMask;
    (void)mode;
    return SX1262::startReceive();
}

int16_t SX1262::finishTransmit() {
    rxLoaded = false;
    rxFlags = 0;
    return map_status(radio_ipc(MeshRadioOpFinishTx));
}

void SX1262::setPacketReceivedAction(void (*func)()) {
    setDio1Action(func);
}

uint16_t SX1262::getStatus() {
    return 0;
}

uint16_t SX1262::getDeviceErrors() {
    return 0;
}

int16_t SX1262::readRegister(uint16_t reg, uint8_t* data, size_t len) {
    if(data != NULL) {
        for(size_t i = 0; i < len; i++) {
            data[i] = 0;
        }
        if(reg == RADIOLIB_SX126X_REG_RX_GAIN && len >= 1U) {
            data[0] = rxBoosted ? RADIOLIB_SX126X_RX_GAIN_BOOSTED : RADIOLIB_SX126X_RX_GAIN_POWER_SAVING;
        }
    }
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::writeRegister(uint16_t reg, const uint8_t* data, size_t len) {
    (void)reg;
    (void)data;
    (void)len;
    return RADIOLIB_ERR_NONE;
}

int16_t SX1262::scanChannel() {
    int16_t err = applyPending();
    if(err != RADIOLIB_ERR_NONE) {
        return err;
    }
    uint8_t detected = 0;
    uint32_t rlen = 0;
    int32_t status = radio_ipc(
        MeshRadioOpScanChannel, 0, NULL, 0, &detected, sizeof(detected), &rlen);
    if(status != 0) {
        return map_status(status);
    }
    return (detected != 0) ? RADIOLIB_LORA_DETECTED : RADIOLIB_CHANNEL_FREE;
}

int16_t SX1262::scanChannel(const ChannelScanConfig_t& config) {
    (void)config;
    return SX1262::scanChannel();
}

int16_t SX1262::startTransmit(const uint8_t* data, size_t len, uint8_t addr) {
    (void)addr;
    if(data == NULL || len == 0 || len > MESH_RADIO_MAX_PAYLOAD) {
        return RADIOLIB_ERR_PACKET_TOO_LONG;
    }
    int16_t err = applyPending();
    if(err != RADIOLIB_ERR_NONE) {
        return err;
    }
    int32_t status = radio_ipc(
        MeshRadioOpStartTx, 0, data, (uint32_t)len, NULL, 0, NULL);
    return map_status(status);
}

void SX1262::loadRxPacket() {
    rxLoaded = false;
    memset(&lastRx, 0, sizeof(lastRx));
    uint32_t rlen = 0;
    int32_t status = radio_ipc(
        MeshRadioOpReadPacket, 0, NULL, 0, &lastRx, sizeof(lastRx), &rlen);
    if(status == 0 && rlen >= sizeof(lastRx)) {
        rxLoaded = true;
        rxFlags = lastRx.flags;
    }
}

size_t SX1262::getPacketLength(bool update) {
    (void)update;
    loadRxPacket();
    if(!rxLoaded) {
        return 0;
    }
    return lastRx.length;
}

int16_t SX1262::readData(uint8_t* data, size_t len) {
    if(!rxLoaded) {
        loadRxPacket();
    }
    if(!rxLoaded || data == NULL) {
        return RADIOLIB_ERR_SPI_CMD_FAILED;
    }
    size_t copy_len = lastRx.length;
    if(copy_len > len) {
        copy_len = len;
    }
    memcpy(data, lastRx.payload, copy_len);
    if((rxFlags & MESH_RADIO_RX_CRC_ERROR) != 0U) {
        return RADIOLIB_ERR_CRC_MISMATCH;
    }
    return RADIOLIB_ERR_NONE;
}

float SX1262::getRSSI() {
    return getRSSI(true);
}

float SX1262::getRSSI(bool packet) {
    if(packet) {
        if(!rxLoaded) {
            return 0.0f;
        }
        return lastRx.rssi;
    }
    float rssi = 0.0f;
    uint32_t rlen = 0;
    int32_t status = radio_ipc(
        MeshRadioOpGetRssiInst, 0, NULL, 0, &rssi, sizeof(rssi), &rlen);
    if(status != 0 || rlen < sizeof(rssi)) {
        return -128.0f;
    }
    return rssi;
}

float SX1262::getSNR() {
    if(!rxLoaded) {
        return 0.0f;
    }
    return lastRx.snr;
}

float SX1262::getFrequencyError() {
    if(!rxLoaded) {
        return 0.0f;
    }
    /* The driver reports Hz; RadioLib returns kHz. */
    return (float)lastRx.frequency_error / 1000.0f;
}

int16_t SX1262::getLoRaRxHeaderInfo(uint8_t* coding_rate, bool* hasCRC) {
    if(coding_rate != NULL) {
        /* RadioLib exposes the raw SX126x header coding-rate field (1..4),
         * which upstream maps back to 5..8 before computing airtime. */
        *coding_rate = (cr >= 5 && cr <= 8) ? (uint8_t)(cr - 4) : 1;
    }
    if(hasCRC != NULL) {
        *hasCRC = (rxFlags & MESH_RADIO_RX_HAS_CRC) != 0U;
    }
    return RADIOLIB_ERR_NONE;
}

RadioLibTime_t SX1262::calculateTimeOnAir(ModemType_t modem, DataRate_t dr,
                                          PacketConfig_t pc, size_t len) {
    if(modem != RADIOLIB_MODEM_LORA) {
        return 0;
    }
    float bw = dr.lora.bandwidth;
    if(bw <= 0.0f) {
        bw = 125.0f;
    }
    uint8_t spreading = dr.lora.spreadingFactor;
    uint32_t symbol_us = ((uint32_t)(1000U * 10U) << spreading) / (uint32_t)(bw * 10.0f);
    uint8_t sfCoeff1_x4 = (spreading == 5 || spreading == 6) ? 25U : 17U;
    uint8_t sfCoeff2 = (spreading == 5 || spreading == 6) ? 0U : 8U;
    uint8_t sfDivisor = 4U * spreading;
    if(pc.lora.ldrOptimize) {
        sfDivisor = 4U * (spreading - 2U);
    }
    uint8_t bitsPerCrc = 16;
    uint8_t header_symbols = pc.lora.implicitHeader ? 0U : 20U;
    int16_t bitCount = (int16_t)(8U * len) +
                       (int16_t)(pc.lora.crcEnabled ? bitsPerCrc : 0U) -
                       (int16_t)(4U * spreading) + (int16_t)sfCoeff2 +
                       (int16_t)header_symbols;
    if(bitCount < 0) {
        bitCount = 0;
    }
    uint16_t nPreCodedSymbols =
        (uint16_t)((bitCount + (sfDivisor - 1U)) / sfDivisor);
    uint32_t nSymbol_x4 = ((uint32_t)pc.lora.preambleLength + 8U) * 4U +
                         sfCoeff1_x4 +
                         (uint32_t)nPreCodedSymbols * dr.lora.codingRate * 4U;
    return (RadioLibTime_t)(((uint64_t)symbol_us * nSymbol_x4) / 4U);
}

RadioLibTime_t SX1262::getTimeOnAir(size_t len) {
    DataRate_t dr;
    memset(&dr, 0, sizeof(dr));
    dr.lora.spreadingFactor = spreadingFactor;
    dr.lora.bandwidth = bwKhz;
    dr.lora.codingRate = cr;
    PacketConfig_t pc;
    memset(&pc, 0, sizeof(pc));
    pc.lora.preambleLength = preambleLength;
    pc.lora.implicitHeader = implicitHeader;
    pc.lora.crcEnabled = crcEnabled;
    pc.lora.ldrOptimize =
        (((float)(1U << spreadingFactor) / (bwKhz > 0.0f ? bwKhz : 125.0f)) >= 16.0f);
    return calculateTimeOnAir(RADIOLIB_MODEM_LORA, dr, pc, len);
}

uint32_t SX1262::getIrqFlags() {
    int32_t status = radio_ipc(MeshRadioOpGetIrq);
    if(status < 0) {
        return 0;
    }
    return (uint32_t)status;
}

int16_t SX1262::clearIrqFlags(uint32_t irq) {
    int32_t status = radio_ipc(MeshRadioOpClearIrq, (int32_t)irq);
    return map_status(status);
}

uint8_t SX1262::randomByte() {
    uint8_t value = 0;
    uint32_t rlen = 0;
    int32_t status = radio_ipc(
        MeshRadioOpRandom, 1, NULL, 0, &value, sizeof(value), &rlen);
    if(status < 0 || rlen == 0) {
        return 0;
    }
    return value;
}

void SX1262::setDio1Action(void (*func)(void)) {
    dio1Action = func;
    if(func != NULL) {
        attachRadioInterrupt(func);
    } else {
        detachRadioInterrupt();
    }
}

void SX1262::clearDio1Action() {
    dio1Action = NULL;
    detachRadioInterrupt();
}

/*
 * Shared RadioLib-compatible facade for MeshCore and Meshtastic.
 *
 * Protocol sources talk to the SX1262 through RadioLib's
 * Module/PhysicalLayer/SX126x API.  This header declares the subset of that
 * API used by both protocol adapters; RadioLib.cpp implements it on top of the
 * core 0 mesh_radio_server high-level IPC operations.  No RadioLib source or
 * submodule is compiled.
 */
#pragma once

#include <stddef.h>
#include <stdint.h>

#include <Arduino.h>
#include <SPI.h>
#include <mesh_backend/mesh_ipc.h>

/* ------------------------------------------------------------------------- */
/* Error codes and constants                                                 */
/* ------------------------------------------------------------------------- */

#define RADIOLIB_NC 0xFFFFFFFFUL

#define RADIOLIB_ERR_NONE                 (0)
#define RADIOLIB_ERR_UNKNOWN              (-1)
#define RADIOLIB_ERR_CHIP_NOT_FOUND       (-2)
#define RADIOLIB_ERR_WRONG_MODEM          (-3)
#define RADIOLIB_ERR_SPI_CMD_FAILED       (-4)
#define RADIOLIB_ERR_CRC_MISMATCH         (-5)
#define RADIOLIB_ERR_INVALID_BANDWIDTH    (-6)
#define RADIOLIB_ERR_INVALID_SPREADING_FACTOR (-7)
#define RADIOLIB_ERR_INVALID_CODING_RATE  (-8)
#define RADIOLIB_ERR_INVALID_FREQUENCY    (-9)
#define RADIOLIB_ERR_INVALID_OUTPUT_POWER (-10)
#define RADIOLIB_ERR_INVALID_PREAMBLE_LENGTH (-11)
#define RADIOLIB_ERR_INVALID_CURRENT_LIMIT (-12)
#define RADIOLIB_ERR_PACKET_TOO_LONG      (-13)
#define RADIOLIB_ERR_PACKET_TOO_SHORT     (-14)
#define RADIOLIB_CHANNEL_FREE             (-15)
#define RADIOLIB_LORA_DETECTED            (-702)
#define RADIOLIB_ERR_SPI_CMD_INVALID      (-703)
#define RADIOLIB_ERR_LORA_HEADER_DAMAGED  (-704)

typedef uint32_t RadioLibTime_t;
typedef uint32_t RadioLibIrqFlags_t;

enum ModemType_t {
    RADIOLIB_MODEM_FSK = 0,
    RADIOLIB_MODEM_LORA,
    RADIOLIB_MODEM_NONE,
};

enum RadioLibIrqType_t {
    RADIOLIB_IRQ_TX_DONE = 0x00,
    RADIOLIB_IRQ_RX_DONE = 0x01,
    RADIOLIB_IRQ_PREAMBLE_DETECTED = 0x02,
    RADIOLIB_IRQ_SYNC_WORD_VALID = 0x03,
    RADIOLIB_IRQ_HEADER_VALID = 0x04,
    RADIOLIB_IRQ_HEADER_ERR = 0x05,
    RADIOLIB_IRQ_CRC_ERR = 0x06,
    RADIOLIB_IRQ_CAD_DONE = 0x07,
    RADIOLIB_IRQ_CAD_DETECTED = 0x08,
    RADIOLIB_IRQ_TIMEOUT = 0x09,
    RADIOLIB_IRQ_NOT_SUPPORTED = 0x1F,
};

#define RADIOLIB_IRQ_RX_DEFAULT_FLAGS \
    ((1UL << RADIOLIB_IRQ_RX_DONE) | (1UL << RADIOLIB_IRQ_TIMEOUT) | \
     (1UL << RADIOLIB_IRQ_CRC_ERR) | (1UL << RADIOLIB_IRQ_HEADER_VALID) | \
     (1UL << RADIOLIB_IRQ_HEADER_ERR))
#define RADIOLIB_IRQ_RX_DEFAULT_MASK ((1UL << RADIOLIB_IRQ_RX_DONE))
#define RADIOLIB_IRQ_CAD_DEFAULT_FLAGS \
    ((1UL << RADIOLIB_IRQ_CAD_DETECTED) | (1UL << RADIOLIB_IRQ_CAD_DONE))
#define RADIOLIB_IRQ_CAD_DEFAULT_MASK \
    ((1UL << RADIOLIB_IRQ_CAD_DETECTED) | (1UL << RADIOLIB_IRQ_CAD_DONE))

#define RADIOLIB_SX126X_IRQ_TX_DONE            (1UL << 0)
#define RADIOLIB_SX126X_IRQ_RX_DONE            (1UL << 1)
#define RADIOLIB_SX126X_IRQ_PREAMBLE_DETECTED  (1UL << 2)
#define RADIOLIB_SX126X_IRQ_SYNC_WORD_VALID    (1UL << 3)
#define RADIOLIB_SX126X_IRQ_HEADER_VALID       (1UL << 4)
#define RADIOLIB_SX126X_IRQ_HEADER_ERR         (1UL << 5)
#define RADIOLIB_SX126X_IRQ_CRC_ERR            (1UL << 6)
#define RADIOLIB_SX126X_IRQ_CAD_DONE           (1UL << 7)
#define RADIOLIB_SX126X_IRQ_CAD_DETECTED       (1UL << 8)
#define RADIOLIB_SX126X_IRQ_TIMEOUT            (1UL << 9)
#define RADIOLIB_SX126X_IRQ_ALL                (0x7FFUL)

#define RADIOLIB_SX126X_LORA_CRC_OFF           0x00
#define RADIOLIB_SX126X_LORA_CRC_ON            0x01
#define RADIOLIB_SX126X_STANDBY_RC             0x00
#define RADIOLIB_SX126X_STANDBY_XOSC           0x01
#define RADIOLIB_SX126X_CAD_PARAM_DEFAULT      0xFF
#define RADIOLIB_SX126X_CALIBRATE_ALL          0x7F
#define RADIOLIB_SX126X_CMD_CALIBRATE          0x89
#define RADIOLIB_SX126X_SYNC_WORD_PRIVATE      0x12
#define RADIOLIB_SX126X_RX_TIMEOUT_INF         0xFFFFFFUL
#define RADIOLIB_SX126X_REG_RX_GAIN            0x08AC
#define RADIOLIB_SX126X_RX_GAIN_BOOSTED        0x96
#define RADIOLIB_SX126X_RX_GAIN_POWER_SAVING   0x94

/* ------------------------------------------------------------------------- */
/* Rate / packet configuration structures (same shapes as RadioLib)          */
/* ------------------------------------------------------------------------- */

struct LoRaRate_t {
    uint8_t spreadingFactor;
    float bandwidth;
    uint8_t codingRate;
};

struct FSKRate_t {
    float bitRate;
    float freqDev;
};

union DataRate_t {
    LoRaRate_t lora;
    FSKRate_t fsk;
};

struct LoRaPacketConfig_t {
    uint16_t preambleLength;
    bool implicitHeader;
    bool crcEnabled;
    bool ldrOptimize;
};

struct FSKPacketConfig_t {
    uint16_t preambleLength;
    uint8_t syncWordLength;
    uint8_t crcLength;
};

union PacketConfig_t {
    LoRaPacketConfig_t lora;
    FSKPacketConfig_t fsk;
};

struct CADScanConfig_t {
    uint8_t symNum;
    uint8_t detPeak;
    uint8_t detMin;
    uint8_t exitMode;
    RadioLibTime_t timeout;
    RadioLibIrqFlags_t irqFlags;
    RadioLibIrqFlags_t irqMask;
};

union ChannelScanConfig_t {
    CADScanConfig_t cad;
};

/* ------------------------------------------------------------------------- */
/* Hardware abstraction                                                      */
/* ------------------------------------------------------------------------- */

class RadioLibHal {
  public:
    virtual ~RadioLibHal() {
    }
};

class ArduinoHal : public RadioLibHal {
  public:
    SPIClass* spi;
    SPISettings spiSettings;

    explicit ArduinoHal(SPIClass& spi_ref, SPISettings settings = SPISettings())
        : spi(&spi_ref)
        , spiSettings(settings) {
    }

    virtual void spiBeginTransaction() {
        if(spi != NULL) {
            spi->beginTransaction(spiSettings);
        }
    }
    virtual void spiEndTransaction() {
        if(spi != NULL) {
            spi->endTransaction();
        }
    }
    virtual void delay(uint32_t ms) {
        ::delay(ms);
    }
    virtual void yield() {
        ::yield();
    }
    virtual uint32_t millis() {
        return (uint32_t)::millis();
    }
    virtual uint32_t micros() {
        return (uint32_t)::micros();
    }
    virtual void pinMode(uint32_t pin, uint32_t mode) {
        if(pin != RADIOLIB_NC) {
            ::pinMode(pin, mode);
        }
    }
    virtual void digitalWrite(uint32_t pin, uint32_t value) {
        if(pin != RADIOLIB_NC) {
            ::digitalWrite(pin, value);
        }
    }
    virtual uint32_t digitalRead(uint32_t pin) {
        if(pin == RADIOLIB_NC) {
            return 0;
        }
        return (uint32_t)::digitalRead(pin);
    }
    virtual void attachInterrupt(uint32_t pin, voidFuncPtr cb, uint32_t mode) {
        /* Core 1 has no GPIO interrupts; the radio event uses
         * attachRadioInterrupt() instead of a pin-based interrupt. */
        (void)pin;
        (void)cb;
        (void)mode;
    }
    virtual void detachInterrupt(uint32_t pin) {
        (void)pin;
    }
};

class Module {
  public:
    ArduinoHal* hal;
    uint32_t cs;
    uint32_t irq;
    uint32_t rst;
    uint32_t gpio;

    Module(ArduinoHal* hal_ref, uint32_t cs_pin, uint32_t irq_pin, uint32_t rst_pin,
           uint32_t gpio_pin = RADIOLIB_NC)
        : hal(hal_ref)
        , cs(cs_pin)
        , irq(irq_pin)
        , rst(rst_pin)
        , gpio(gpio_pin) {
    }

    uint32_t getCs() const {
        return cs;
    }
    uint32_t getIrq() const {
        return irq;
    }
    uint32_t getRst() const {
        return rst;
    }
    uint32_t getGpio() const {
        return gpio;
    }

    /* The 0x8B5 sensitivity patch is applied by the core 0 SX1262 driver during
     * apply_config(), so it covers raw, MeshCore and Meshtastic modes. Report
     * success so the upstream init path keeps its normal log line. */
    int16_t SPIsetRegValue(uint16_t reg, uint8_t value, uint8_t msb = 7, uint8_t lsb = 0) {
        (void)reg;
        (void)value;
        (void)msb;
        (void)lsb;
        return RADIOLIB_ERR_NONE;
    }

    /* Only the CALIBRATE_ALL command from SX126xInterface::resetAGC() reaches
     * this shim.  The core 0 driver already keeps the radio calibrated and
     * re-applies configuration through the high-level IPC path. */
    int16_t SPIwriteStream(uint8_t cmd, const uint8_t* data, size_t len,
                           bool waitForBusy = true, bool debug = false) {
        (void)cmd;
        (void)data;
        (void)len;
        (void)waitForBusy;
        (void)debug;
        return RADIOLIB_ERR_NONE;
    }
};

/* ------------------------------------------------------------------------- */
/* Physical layer interface subset                                           */
/* ------------------------------------------------------------------------- */

class PhysicalLayer {
  public:
    float freqStep;
    size_t maxPacketLength;

    PhysicalLayer()
        : freqStep(0.0f)
        , maxPacketLength(255) {
    }
    virtual ~PhysicalLayer() {
    }

    virtual int16_t startTransmit(const uint8_t* data, size_t len, uint8_t addr = 0) = 0;
    virtual int16_t readData(uint8_t* data, size_t len) = 0;
    virtual size_t getPacketLength(bool update = true) = 0;
    virtual float getRSSI() = 0;
    virtual float getRSSI(bool packet) = 0;
    virtual float getSNR() = 0;
    virtual int16_t setFrequency(float freq) {
        (void)freq;
        return RADIOLIB_ERR_NONE;
    }
    virtual int16_t setSpreadingFactor(uint8_t sf) {
        (void)sf;
        return RADIOLIB_ERR_NONE;
    }
    virtual int16_t setBandwidth(float bw) {
        (void)bw;
        return RADIOLIB_ERR_NONE;
    }
    virtual int16_t setCodingRate(uint8_t cr) {
        (void)cr;
        return RADIOLIB_ERR_NONE;
    }
    virtual int16_t setPreambleLength(size_t preambleLength) {
        (void)preambleLength;
        return RADIOLIB_ERR_NONE;
    }
    virtual int16_t setOutputPower(int8_t power) {
        (void)power;
        return RADIOLIB_ERR_NONE;
    }
    virtual int16_t standby() {
        return RADIOLIB_ERR_NONE;
    }
    virtual int16_t sleep(bool retainConfig = true) {
        (void)retainConfig;
        return RADIOLIB_ERR_NONE;
    }
    virtual int16_t startReceive() {
        return RADIOLIB_ERR_NONE;
    }
    virtual int16_t finishTransmit() {
        return RADIOLIB_ERR_NONE;
    }
    virtual int16_t scanChannel() {
        return RADIOLIB_ERR_NONE;
    }
    virtual void setPacketReceivedAction(void (*func)()) {
        (void)func;
    }
    virtual float getFrequencyError() {
        return 0.0f;
    }
    virtual RadioLibTime_t calculateTimeOnAir(ModemType_t modem, DataRate_t dr,
                                              PacketConfig_t pc, size_t len) {
        (void)modem;
        (void)dr;
        (void)pc;
        (void)len;
        return 0;
    }
    virtual RadioLibTime_t getTimeOnAir(size_t len) {
        (void)len;
        return 0;
    }
    virtual uint32_t getIrqFlags() {
        return 0;
    }
    virtual int16_t clearIrqFlags(uint32_t irq) {
        (void)irq;
        return RADIOLIB_ERR_NONE;
    }
    virtual uint8_t randomByte() {
        return 0;
    }

    int16_t checkIrq(RadioLibIrqType_t irq);
    int16_t checkIrq(int irq) {
        return checkIrq((RadioLibIrqType_t)irq);
    }
    int32_t random(int32_t max);
    int32_t random(int32_t min, int32_t max);
};

/* ------------------------------------------------------------------------- */
/* SX1262 facade used by Meshtastic's SX126xInterface<SX1262>                */
/* ------------------------------------------------------------------------- */

class SX1262 : public PhysicalLayer {
  public:
    explicit SX1262(Module* mod_ref);

    Module* mod;
    uint8_t spreadingFactor;
    float freqMHz;

    int16_t begin(float freq, float bw, uint8_t sf, uint8_t cr, uint8_t syncWord,
                  int8_t power, uint16_t preambleLength, float tcxoVoltage,
                  bool useRegulatorLDO);
    int16_t setSpreadingFactor(uint8_t sf);
    int16_t setBandwidth(float bw);
    int16_t setCodingRate(uint8_t cr);
    int16_t setSyncWord(uint8_t syncWord, uint8_t controlBits = 0x44);
    int16_t setCurrentLimit(float currentLimit);
    int16_t setPreambleLength(size_t preambleLength);
    int16_t setFrequency(float freq);
    int16_t setOutputPower(int8_t power);
    int16_t setPaRampTime(uint8_t rampTime);
    int16_t setDio2AsRfSwitch(bool enable);
    void setRfSwitchPins(uint32_t rxEn, uint32_t txEn);
    int16_t setRxBoostedGainMode(bool rxbgm, bool persist = false);
    int16_t setCRC(uint8_t len);
    int16_t setTxParams(uint8_t pwr, uint8_t rampTime);
    int16_t calibrateImage(float freq);
    int16_t standby();
    int16_t standby(uint8_t mode);
    int16_t standby(uint8_t mode, bool wakeup);
    int16_t sleep(bool retainConfig);
    int16_t startReceiveDutyCycleAuto(uint16_t senderPreambleLength = 0,
                                      uint16_t minSymbols = 0,
                                      RadioLibIrqFlags_t irqFlags = RADIOLIB_IRQ_RX_DEFAULT_FLAGS,
                                      RadioLibIrqFlags_t irqMask = RADIOLIB_IRQ_RX_DEFAULT_MASK);
    int16_t startReceive() override;
    int16_t startReceive(uint32_t timeout, uint32_t irqFlags, uint32_t irqMask, uint32_t mode);
    int16_t finishTransmit() override;
    int16_t scanChannel() override;
    void setPacketReceivedAction(void (*func)()) override;
    uint16_t getStatus();
    uint16_t getDeviceErrors();
    int16_t readRegister(uint16_t reg, uint8_t* data, size_t len);
    int16_t writeRegister(uint16_t reg, const uint8_t* data, size_t len);
    int16_t scanChannel(const ChannelScanConfig_t& config);
    int16_t startTransmit(const uint8_t* data, size_t len, uint8_t addr = 0) override;
    int16_t readData(uint8_t* data, size_t len) override;
    size_t getPacketLength(bool update = true) override;
    float getRSSI() override;
    float getRSSI(bool packet) override;
    float getSNR() override;
    float getFrequencyError() override;
    int16_t getLoRaRxHeaderInfo(uint8_t* cr, bool* hasCRC);
    RadioLibTime_t calculateTimeOnAir(ModemType_t modem, DataRate_t dr,
                                      PacketConfig_t pc, size_t len) override;
    RadioLibTime_t getTimeOnAir(size_t len) override;
    uint32_t getIrqFlags() override;
    int16_t clearIrqFlags(uint32_t irq) override;
    uint8_t randomByte() override;

    void setDio1Action(void (*func)(void));
    void clearDio1Action();

  private:
    bool begun;
    bool dirty;
    bool crcEnabled;
    bool implicitHeader;
    bool iqInverted;
    bool rxBoosted;
    float bwKhz;
    uint8_t cr;
    uint8_t syncWord;
    int8_t power;
    uint16_t preambleLength;
    void (*dio1Action)(void);

    uint8_t rxFlags;
    bool rxLoaded;
    MeshRadioParams params;
    MeshRadioRxPacket lastRx;

    void fillParams();
    int16_t applyPending();
    void loadRxPacket();
};

/* Other SX126x family types are referenced by the upstream radio adapter
 * headers; they are never instantiated on this board. */
using SX1268 = SX1262;
using LLCC68 = SX1262;
using SX126x = SX1262;

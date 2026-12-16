/**
 * @file meshcore_radio_wrapper.h
 * @brief MeshCore mesh::Radio implementation backed by our SX1262 driver via IPC
 *
 * Core 1 runs this adapter; every radio operation is forwarded to core 0 where
 * the shared SX1262 driver owns the chip.  It implements the small MeshCore
 * radio wrapper surface without RadioLib.
 */
#pragma once

#include <Dispatcher.h>
#include <sx1262/sx1262.h>

#include <stddef.h>
#include <stdint.h>

class FlipperLoraModuleWrapper : public mesh::Radio {
public:
    FlipperLoraModuleWrapper();

    /** Reset and configure the SX1262 through core 0 (called from radio_init) */
    bool hwInit();

    /** Radio interrupt entry called from the core 1 SIO FIFO ISR */
    void onDioIrq();

    /** mesh::Radio */
    void begin() override;
    int recvRaw(uint8_t* bytes, int sz) override;
    uint32_t getEstAirtimeFor(int len_bytes) override;
    float packetScore(float snr, int packet_len) override;
    bool startSendRaw(const uint8_t* bytes, int len) override;
    bool isSendComplete() override;
    void onSendFinished() override;
    void loop() override;
    int getNoiseFloor() const override;
    void triggerNoiseFloorCalibrate(int threshold) override;
    void setCADEnabled(bool enable) override;
    void resetAGC() override;
    bool isInRecvMode() const override;
    bool isReceiving() override;
    float getLastRSSI() const override;
    float getLastSNR() const override;

    /** MeshCore companion surface (same names as the RadioLib wrappers) */
    void setParams(float freq, float bw, uint8_t sf, uint8_t cr);
    void setTxPower(int8_t dbm);
    bool setRxBoostedGainMode(bool en);
    bool getRxBoostedGainMode() const;
    bool supportsRxBoostedGain() const { return true; }
    void powerOff();
    uint8_t getSpreadingFactor() const { return _sf; }
    uint32_t getRngSeed();
    void randomBytes(uint8_t* dest, size_t sz);
    uint32_t getPacketsRecv() const { return _n_recv; }
    uint32_t getPacketsSent() const { return _n_sent; }
    uint32_t getPacketsRecvErrors() const { return _n_recv_errors; }
    void resetStats() {
        _n_recv = _n_sent = _n_recv_errors = 0;
    }

private:
    enum : uint8_t {
        StateIdle = 0,
        StateRx = 1,
        StateTxWait = 3,
        StateTxDone = 4,
    };

    static void calcPacketMillis(
        const Sx1262Config& config,
        uint8_t sf,
        float bw_khz,
        uint8_t cr,
        uint16_t preamble_symbols,
        uint32_t* preamble_ms,
        uint32_t* payload_ms);

    void updateConfigCache();
    bool sendConfigure();
    bool takeIrqPending();
    void idle();
    void startRecv();
    bool isReceivingPacket();
    bool isChannelActive();
    float getCurrentRSSI();
    float packetScoreInt(float snr, int sf, int packet_len);
    void doResetAGC();

    uint8_t _state;
    volatile uint8_t _irq_pending;
    uint32_t _n_recv;
    uint32_t _n_sent;
    uint32_t _n_recv_errors;
    int16_t _noise_floor;
    int16_t _threshold;
    bool _cad_enabled;
    uint16_t _num_floor_samples;
    int32_t _floor_sample_sum;
    uint8_t _preamble_sf;

    float _freq_mhz;
    float _bw_khz;
    uint8_t _sf;
    uint8_t _cr;
    int8_t _tx_power;
    bool _rx_boosted;

    uint32_t _preamble_ms;
    uint32_t _max_payload_ms;
    uint32_t _activity_at;
    bool _header_seen;

    float _last_rssi;
    float _last_snr;

    Sx1262Config _config_cache;
};

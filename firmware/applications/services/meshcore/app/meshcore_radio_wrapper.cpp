/**
 * @file meshcore_radio_wrapper.cpp
 * @brief MeshCore radio adapter: SX1262 operations over the mesh backend IPC mailbox
 */
#include "meshcore_radio_wrapper.h"

#include "FlipperLoraModuleBoard.h"
#include <mesh_backend/mesh_ipc.h>

#include <Arduino.h>
#include <sx1262/sx1262_regs.h>
#include <string.h>

#ifndef LORA_FREQ
#define LORA_FREQ 869.618f
#endif
#ifndef LORA_BW
#define LORA_BW 62.5f
#endif
#ifndef LORA_SF
#define LORA_SF 8
#endif
#ifndef LORA_CR
#define LORA_CR 5
#endif
#ifndef LORA_TX_POWER
#define LORA_TX_POWER 22
#endif

#define MESHCORE_NUM_NOISE_FLOOR_SAMPLES 64U
#define MESHCORE_SAMPLING_THRESHOLD     14

static int32_t radio_ipc(
    MeshRadioOp op,
    int32_t arg0 = 0,
    int32_t arg1 = 0,
    const uint8_t* wdata = NULL,
    uint32_t wlen = 0,
    uint8_t* rdata = NULL,
    uint32_t rmax = 0,
    uint32_t* rlen = NULL) {
    return mesh_ipc_call(
        MeshIpcOpRadio, (int32_t)op, arg0, arg1, NULL, wdata, wlen, rdata, rmax, rlen);
}

static uint16_t preambleLengthForSf(uint8_t sf) {
    return (sf <= 8U) ? 32U : 16U;
}

FlipperLoraModuleWrapper::FlipperLoraModuleWrapper(FlipperLoraModuleBoard& board)
    : _board(&board)
    , _state(StateIdle)
    , _n_recv(0)
    , _n_sent(0)
    , _n_recv_errors(0)
    , _noise_floor(0)
    , _threshold(0)
    , _cad_enabled(false)
    , _num_floor_samples(0)
    , _floor_sample_sum(0)
    , _preamble_sf((uint8_t)LORA_SF)
    , _freq_mhz(LORA_FREQ)
    , _bw_khz(LORA_BW)
    , _sf((uint8_t)LORA_SF)
    , _cr((uint8_t)LORA_CR)
    , _tx_power((int8_t)LORA_TX_POWER)
    , _rx_boosted(true)
    , _preamble_ms(66)
    , _max_payload_ms(3934)
    , _activity_at(0)
    , _header_seen(false)
    , _irq_seq_seen(0)
    , _last_rssi(0.0f)
    , _last_snr(0.0f) {
    updateConfigCache();
    calcPacketMillis(
        _config_cache,
        _sf,
        _bw_khz,
        _cr,
        preambleLengthForSf(_sf),
        &_preamble_ms,
        &_max_payload_ms);
}

void FlipperLoraModuleWrapper::updateConfigCache() {
    sx1262_config_defaults(&_config_cache, Sx1262ModulationLora);
    _config_cache.frequency = (uint32_t)(_freq_mhz * 1000000.0f + 0.5f);
    _config_cache.tx_power = _tx_power;
    _config_cache.rx_boosted_gain = _rx_boosted;
    _config_cache.preamble_length = preambleLengthForSf(_sf);
    _config_cache.lora.spreading_factor = _sf;
    _config_cache.lora.bandwidth_hz = (uint32_t)(_bw_khz * 1000.0f + 0.5f);
    _config_cache.lora.coding_rate =
        (_cr >= 5U && _cr <= 8U) ? (Sx1262LoraCodingRate)(_cr - 5U) : Sx1262LoraCr4_5;
    _config_cache.lora.low_data_rate_optimize = false;
    _config_cache.lora.sync_word = 0x12U;
    _config_cache.lora.crc_enabled = true;
    _config_cache.lora.implicit_header = false;
    _config_cache.lora.iq_inverted = false;
}

static MeshRadioParams make_radio_params(
    uint32_t frequency_hz,
    uint32_t bandwidth_hz,
    uint8_t sf,
    uint8_t cr,
    int8_t tx_power_dbm,
    bool rx_boosted) {
    MeshRadioParams params;
    memset(&params, 0, sizeof(params));
    params.frequency_hz = frequency_hz;
    params.bandwidth_hz = bandwidth_hz;
    params.spreading_factor = sf;
    params.coding_rate = cr;
    params.tx_power_dbm = tx_power_dbm;
    params.rx_boosted_gain = rx_boosted ? 1U : 0U;
    params.preamble_symbols = (uint8_t)preambleLengthForSf(sf);
    params.low_data_rate_optimize = 0;
    params.sync_word = 0x12U; /* MeshCore private LoRa sync word */
    params.crc_enabled = 1U;
    params.implicit_header = 0U;
    params.iq_inverted = 0U;
    return params;
}

bool FlipperLoraModuleWrapper::sendConfigure() {
    MeshRadioParams params = make_radio_params(
        (uint32_t)(_freq_mhz * 1000000.0f + 0.5f),
        (uint32_t)(_bw_khz * 1000.0f + 0.5f),
        _sf,
        _cr,
        _tx_power,
        _rx_boosted);
    int32_t status = radio_ipc(
        MeshRadioOpConfigure, 0, 0, (const uint8_t*)&params, sizeof(params), NULL, 0, NULL);
    return status == (int32_t)Sx1262StatusOk;
}

void FlipperLoraModuleWrapper::calcPacketMillis(
    const Sx1262Config& config,
    uint8_t sf,
    float bw_khz,
    uint8_t cr,
    uint16_t preamble_symbols,
    uint32_t* preamble_ms,
    uint32_t* payload_ms) {
    uint32_t bw_div = (uint32_t)(bw_khz * 10.0f + 0.5f);
    uint32_t tsym_us = (bw_div != 0U) ? (((uint32_t)10000U << sf) / bw_div) : 0U;
    uint32_t sf_coeff1_x4 = (sf == 5U || sf == 6U) ? 25U : 17U;

    uint32_t preamble_us =
        (((uint32_t)preamble_symbols + 8U) * 4U + sf_coeff1_x4) * tsym_us / 4U;
    uint32_t total_us = sx1262_airtime_us(&config, 255U);
    uint32_t payload_us = (total_us > preamble_us) ? (total_us - preamble_us) : 0U;
    if(payload_us == 0U) {
        payload_us = (4000U > preamble_us) ? (4000U - preamble_us) : 0U;
    }
    // rescale for maximum possible coding rate, matching the RadioLib wrapper
    if(cr >= 5U && cr < 8U) {
        payload_us = (payload_us * 8U) / cr;
    }
    if(preamble_ms != NULL) {
        *preamble_ms = (preamble_us + 999U) / 1000U;
    }
    if(payload_ms != NULL) {
        *payload_ms = (payload_us + 999U) / 1000U;
    }
}

bool FlipperLoraModuleWrapper::hwInit() {
    MeshRadioParams params = make_radio_params(
        (uint32_t)(_freq_mhz * 1000000.0f + 0.5f),
        (uint32_t)(_bw_khz * 1000.0f + 0.5f),
        _sf,
        _cr,
        _tx_power,
        _rx_boosted);

    int32_t status = radio_ipc(
        MeshRadioOpInit, 0, 0, (const uint8_t*)&params, sizeof(params), NULL, 0, NULL);
    if(status == (int32_t)Sx1262StatusOk) {
        _state = StateIdle;
        _irq_seq_seen = mesh_ipc_shared.radio_irq_seq;
        return true;
    }
    return false;
}

void FlipperLoraModuleWrapper::powerOff() {
    (void)radio_ipc(MeshRadioOpSleep, 0, 0);
}

void FlipperLoraModuleWrapper::begin() {
    _preamble_sf = _sf;
    _state = StateIdle;
    if(_board != NULL && _board->getStartupReason() == BD_STARTUP_RX_PACKET) {
        _state |= StateIntReady;
    }
    _noise_floor = 0;
    _threshold = 0;
    _cad_enabled = false;
    _num_floor_samples = 0;
    _floor_sample_sum = 0;
    _irq_seq_seen = mesh_ipc_shared.radio_irq_seq;
}

void FlipperLoraModuleWrapper::pollDio() {
    uint32_t seq = mesh_ipc_shared.radio_irq_seq;
    if(seq != _irq_seq_seen) {
        _irq_seq_seen = seq;
        _state |= StateIntReady;
    }
}

void FlipperLoraModuleWrapper::idle() {
    (void)radio_ipc(MeshRadioOpStandby, 0, 0);
    _state = StateIdle;
    _irq_seq_seen = mesh_ipc_shared.radio_irq_seq;
}

void FlipperLoraModuleWrapper::startRecv() {
    int32_t status = radio_ipc(MeshRadioOpStartRx, 0, 0);
    if(status == (int32_t)Sx1262StatusOk) {
        _state = StateRx;
        _header_seen = false;
        _activity_at = 0;
        _irq_seq_seen = mesh_ipc_shared.radio_irq_seq;
    } else {
        _state = StateIdle;
    }
}

int FlipperLoraModuleWrapper::recvRaw(uint8_t* bytes, int sz) {
    int len = 0;

    pollDio();
    if((_state & StateIntReady) != 0U) {
        MeshRadioRxPacket packet;
        uint32_t response_len = 0;
        int32_t status = radio_ipc(
            MeshRadioOpReadPacket,
            0,
            0,
            NULL,
            0,
            (uint8_t*)&packet,
            sizeof(packet),
            &response_len);
        if(status == (int32_t)Sx1262StatusOk && response_len >= sizeof(packet)) {
            int packet_len = packet.length;
            if(packet_len > 0) {
                if(packet_len > sz) {
                    packet_len = sz;
                }
                bool bad_crc = (packet.flags & MESH_RADIO_RX_CRC_ERROR) != 0U ||
                               (packet.flags & MESH_RADIO_RX_HAS_CRC) == 0U;
                if(bad_crc) {
                    len = 0;
                    _n_recv_errors++;
                } else {
                    memcpy(bytes, packet.payload, (size_t)packet_len);
                    len = packet_len;
                    _n_recv++;
                    _last_rssi = packet.rssi;
                    _last_snr = packet.snr;
                }
            }
        }
        _state = StateIdle;
    }

    if(_state != StateRx) {
        startRecv();
    }
    return len;
}

uint32_t FlipperLoraModuleWrapper::getEstAirtimeFor(int len_bytes) {
    if(len_bytes <= 0) {
        return 0;
    }
    uint32_t airtime_us = sx1262_airtime_us(&_config_cache, (size_t)len_bytes);
    return airtime_us / 1000U;
}

bool FlipperLoraModuleWrapper::startSendRaw(const uint8_t* bytes, int len) {
    if(_board != NULL) {
        _board->onBeforeTransmit();
    }
    int32_t status = radio_ipc(
        MeshRadioOpStartTx, 0, 0, bytes, (uint32_t)((len > 0) ? len : 0), NULL, 0, NULL);
    if(status == (int32_t)Sx1262StatusOk) {
        _state = StateTxWait;
        _irq_seq_seen = mesh_ipc_shared.radio_irq_seq;
        return true;
    }
    idle();
    if(_board != NULL) {
        _board->onAfterTransmit();
    }
    return false;
}

bool FlipperLoraModuleWrapper::isSendComplete() {
    pollDio();
    if((_state & StateIntReady) != 0U) {
        _state = StateIdle;
        _n_sent++;
        return true;
    }
    return false;
}

void FlipperLoraModuleWrapper::onSendFinished() {
    (void)radio_ipc(MeshRadioOpFinishTx, 0, 0);
    if(_board != NULL) {
        _board->onAfterTransmit();
    }
    _state = StateIdle;
    _irq_seq_seen = mesh_ipc_shared.radio_irq_seq;
}

float FlipperLoraModuleWrapper::getCurrentRSSI() {
    float rssi = 0.0f;
    uint32_t rlen = 0;
    int32_t status = radio_ipc(
        MeshRadioOpGetRssiInst, 0, 0, NULL, 0, (uint8_t*)&rssi, sizeof(rssi), &rlen);
    return (status == (int32_t)Sx1262StatusOk && rlen == sizeof(rssi)) ? rssi : 0.0f;
}

bool FlipperLoraModuleWrapper::isReceivingPacket() {
    int32_t irq_value = radio_ipc(MeshRadioOpGetIrq, 0, 0);
    if(irq_value < 0) {
        return false;
    }
    uint16_t irq = (uint16_t)irq_value;
    bool preamble = (irq & SX1262_IRQ_PREAMBLE_DETECTED) != 0U;
    bool header = (irq & SX1262_IRQ_HEADER_VALID) != 0U;
    bool header_error = (irq & SX1262_IRQ_HEADER_ERROR) != 0U;
    uint32_t now = millis();

    if(header_error) {
        (void)radio_ipc(
            MeshRadioOpClearIrq,
            SX1262_IRQ_PREAMBLE_DETECTED | SX1262_IRQ_HEADER_VALID | SX1262_IRQ_HEADER_ERROR |
                SX1262_IRQ_SYNC_WORD_VALID,
            0);
        _activity_at = 0;
        _header_seen = false;
        return false;
    }
    if(!header && _header_seen) {
        _activity_at = 0;
        _header_seen = false;
        return false;
    }
    if(header) {
        if(!_header_seen) {
            _header_seen = true;
            _activity_at = now;
        }
        if((now - _activity_at) > _max_payload_ms) {
            (void)radio_ipc(
                MeshRadioOpClearIrq,
                SX1262_IRQ_PREAMBLE_DETECTED | SX1262_IRQ_HEADER_VALID | SX1262_IRQ_HEADER_ERROR |
                    SX1262_IRQ_SYNC_WORD_VALID,
                0);
            _activity_at = 0;
            _header_seen = false;
            return false;
        }
        return true;
    }
    if(preamble) {
        if(_activity_at == 0U) {
            _activity_at = now;
        }
        if((now - _activity_at) > _preamble_ms) {
            (void)radio_ipc(MeshRadioOpClearIrq, SX1262_IRQ_PREAMBLE_DETECTED, 0);
            _activity_at = 0;
            return false;
        }
        return true;
    }
    _activity_at = 0;
    _header_seen = false;
    return false;
}

bool FlipperLoraModuleWrapper::isChannelActive() {
    if(_threshold != 0 && getCurrentRSSI() > (float)_noise_floor + (float)_threshold) {
        return true;
    }
    if(_cad_enabled) {
        uint8_t detected = 0;
        uint32_t rlen = 0;
        int32_t status = radio_ipc(
            MeshRadioOpScanChannel, 0, 0, NULL, 0, &detected, sizeof(detected), &rlen);
        _state = StateIdle;
        startRecv();
        if(status != (int32_t)Sx1262StatusOk || detected != 0U) {
            return true;
        }
    }
    return false;
}

bool FlipperLoraModuleWrapper::isReceiving() {
    if(isReceivingPacket()) {
        return true;
    }
    return isChannelActive();
}

void FlipperLoraModuleWrapper::loop() {
    pollDio();
    if(_state == StateRx && _num_floor_samples < MESHCORE_NUM_NOISE_FLOOR_SAMPLES) {
        if(!isReceivingPacket()) {
            int rssi = (int)getCurrentRSSI();
            if(rssi < _noise_floor + MESHCORE_SAMPLING_THRESHOLD) {
                _num_floor_samples++;
                _floor_sample_sum += rssi;
            }
        }
    } else if(_num_floor_samples >= MESHCORE_NUM_NOISE_FLOOR_SAMPLES && _floor_sample_sum != 0) {
        _noise_floor = (int16_t)(_floor_sample_sum / (int32_t)MESHCORE_NUM_NOISE_FLOOR_SAMPLES);
        if(_noise_floor < -120) {
            _noise_floor = -120;
        }
        _floor_sample_sum = 0;
    }
}

void FlipperLoraModuleWrapper::setCADEnabled(bool enable) {
    _cad_enabled = enable;
}

void FlipperLoraModuleWrapper::triggerNoiseFloorCalibrate(int threshold) {
    _threshold = (int16_t)threshold;
    if(_num_floor_samples >= MESHCORE_NUM_NOISE_FLOOR_SAMPLES) {
        _num_floor_samples = 0;
        _floor_sample_sum = 0;
    }
}

void FlipperLoraModuleWrapper::doResetAGC() {
    (void)radio_ipc(MeshRadioOpReset, 0, 0);
    _irq_seq_seen = mesh_ipc_shared.radio_irq_seq;
}

void FlipperLoraModuleWrapper::resetAGC() {
    if((_state & StateIntReady) != 0U || isReceivingPacket()) {
        return;
    }
    doResetAGC();
    _state = StateIdle;
    _noise_floor = 0;
    _num_floor_samples = 0;
    _floor_sample_sum = 0;
}

void FlipperLoraModuleWrapper::setParams(float freq, float bw, uint8_t sf, uint8_t cr) {
    _freq_mhz = freq;
    _bw_khz = bw;
    _sf = sf;
    _cr = cr;
    _preamble_sf = sf;
    updateConfigCache();
    calcPacketMillis(
        _config_cache, sf, bw, cr, preambleLengthForSf(sf), &_preamble_ms, &_max_payload_ms);
    sendConfigure();
    if(_board != NULL) {
        _board->setCarrierFrequency(freq);
    }
    _state = StateIdle;
    _irq_seq_seen = mesh_ipc_shared.radio_irq_seq;
}

void FlipperLoraModuleWrapper::setTxPower(int8_t dbm) {
    _tx_power = dbm;
    updateConfigCache();
    sendConfigure();
    _state = StateIdle;
    _irq_seq_seen = mesh_ipc_shared.radio_irq_seq;
}

bool FlipperLoraModuleWrapper::setRxBoostedGainMode(bool en) {
    _rx_boosted = en;
    updateConfigCache();
    bool ok = sendConfigure();
    _state = StateIdle;
    _irq_seq_seen = mesh_ipc_shared.radio_irq_seq;
    return ok;
}

bool FlipperLoraModuleWrapper::getRxBoostedGainMode() const {
    return _rx_boosted;
}

uint32_t FlipperLoraModuleWrapper::getRngSeed() {
    uint8_t bytes[4] = {0};
    uint32_t rlen = 0;
    int32_t result =
        radio_ipc(MeshRadioOpRandom, 4, 0, NULL, 0, bytes, sizeof(bytes), &rlen);
    if(result != 4 || rlen != sizeof(bytes)) {
        return 0;
    }
    uint32_t value = ((uint32_t)bytes[0] << 24) | ((uint32_t)bytes[1] << 16) |
                     ((uint32_t)bytes[2] << 8) | bytes[3];
    return value & 0x7FFFFFFFU;
}

void FlipperLoraModuleWrapper::randomBytes(uint8_t* dest, size_t sz) {
    if(dest == NULL || sz == 0U) {
        return;
    }
    memset(dest, 0, sz);
    size_t done = 0;
    while(done < sz) {
        size_t chunk = sz - done;
        if(chunk > 32U) {
            chunk = 32U;
        }
        uint32_t rlen = 0;
        int32_t result = radio_ipc(
            MeshRadioOpRandom,
            (int32_t)chunk,
            0,
            NULL,
            0,
            dest + done,
            (uint32_t)chunk,
            &rlen);
        if(result != (int32_t)chunk || rlen != chunk) {
            break;
        }
        done += chunk;
    }
}

float FlipperLoraModuleWrapper::getLastRSSI() const {
    return _last_rssi;
}

float FlipperLoraModuleWrapper::getLastSNR() const {
    return _last_snr;
}

int FlipperLoraModuleWrapper::getNoiseFloor() const {
    return (int)_noise_floor;
}

bool FlipperLoraModuleWrapper::isInRecvMode() const {
    return (_state & ~StateIntReady) == StateRx;
}

float FlipperLoraModuleWrapper::packetScoreInt(float snr, int sf, int packet_len) {
    static const float snr_threshold[] = {
        -7.5f,
        -10.0f,
        -12.5f,
        -15.0f,
        -17.5f,
        -20.0f,
    };
    if(sf < 7 || sf > 12) {
        return 0.0f;
    }
    if(snr < snr_threshold[sf - 7]) {
        return 0.0f;
    }
    float success_rate_based_on_snr = (snr - snr_threshold[sf - 7]) / 10.0f;
    float collision_penalty = 1.0f - (float)packet_len / 256.0f;
    float score = success_rate_based_on_snr * collision_penalty;
    if(score < 0.0f) score = 0.0f;
    if(score > 1.0f) score = 1.0f;
    return score;
}

float FlipperLoraModuleWrapper::packetScore(float snr, int packet_len) {
    return packetScoreInt(snr, (int)_sf, packet_len);
}

/**
 * @file sx1262.h
 * @brief SX1262 radio driver API
 *
 * Lightweight LoRa/GFSK driver for the Semtech SX1262. The driver is
 * transport-agnostic: all hardware access goes through the Sx1262Bus
 * interface, which makes it possible to unit test on a host machine.
 */
#pragma once

#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

#define SX1262_MAX_PAYLOAD (255U)
#define SX1262_XOSC_FREQ_HZ (32000000UL)

/* ---------------------------------------------------------------- */
/* Hardware interface                                               */
/* ---------------------------------------------------------------- */

typedef struct Sx1262Bus Sx1262Bus;

struct Sx1262Bus {
    void* context;
    /** Full duplex SPI transfer, chip select is asserted around the call */
    bool (*transfer)(void* context, const uint8_t* tx, uint8_t* rx, size_t len);
    /** Wait for the BUSY line to go low */
    bool (*wait_busy)(void* context, uint32_t timeout_ms);
    /** Hardware reset pulse on NRST */
    void (*reset)(void* context);
    /** Millisecond delay */
    void (*delay_ms)(void* context, uint32_t ms);
    /** Switch the board's receive path on for Rx and off for Tx, optional (may be NULL) */
    void (*set_rx_enable)(void* context, bool enable);
};

/* ---------------------------------------------------------------- */
/* Configuration                                                    */
/* ---------------------------------------------------------------- */

typedef enum {
    Sx1262StatusOk,
    Sx1262StatusError,
    Sx1262StatusInvalidParameter,
    Sx1262StatusTimeout,
    Sx1262StatusNotConfigured,
    Sx1262StatusBusy, /**< the radio is in a transmission test mode */
} Sx1262Status;

typedef enum {
    Sx1262ModulationLora,
    Sx1262ModulationFsk,
} Sx1262Modulation;

typedef enum {
    Sx1262PaRamp10us = 0,
    Sx1262PaRamp20us = 1,
    Sx1262PaRamp40us = 2,
    Sx1262PaRamp80us = 3,
    Sx1262PaRamp200us = 4,
    Sx1262PaRamp800us = 5,
    Sx1262PaRamp1700us = 6,
    Sx1262PaRamp3400us = 7,
} Sx1262PaRamp;

typedef enum {
    Sx1262TcxoNone = 0,
    Sx1262Tcxo1V6 = 1,
    Sx1262Tcxo1V7 = 2,
    Sx1262Tcxo1V8 = 3,
    Sx1262Tcxo2V2 = 4,
    Sx1262Tcxo2V4 = 5,
    Sx1262Tcxo2V7 = 6,
    Sx1262Tcxo3V0 = 7,
    Sx1262Tcxo3V3 = 8,
} Sx1262TcxoVoltage;

typedef enum {
    Sx1262FallbackStbRc = 0,
    Sx1262FallbackStbXosc = 1,
    Sx1262FallbackFs = 2,
} Sx1262FallbackMode;

typedef enum {
    Sx1262LoraCr4_5 = 0,
    Sx1262LoraCr4_6 = 1,
    Sx1262LoraCr4_7 = 2,
    Sx1262LoraCr4_8 = 3,
} Sx1262LoraCodingRate;

typedef enum {
    Sx1262FskShapingNone = 0,
    Sx1262FskShapingBt0_3 = 1,
    Sx1262FskShapingBt0_5 = 2,
    Sx1262FskShapingBt0_7 = 3,
    Sx1262FskShapingBt1_0 = 4,
} Sx1262FskShaping;

typedef enum {
    Sx1262FskPreambleDetectOff = 0,
    Sx1262FskPreambleDetect8 = 1,
    Sx1262FskPreambleDetect16 = 2,
    Sx1262FskPreambleDetect24 = 3,
    Sx1262FskPreambleDetect32 = 4,
} Sx1262FskPreambleDetect;

typedef enum {
    Sx1262FskCrcOff = 0,
    Sx1262FskCrc1Byte = 1,
    Sx1262FskCrc2Byte = 2,
    Sx1262FskCrc1ByteInverted = 3,
    Sx1262FskCrc2ByteInverted = 4,
} Sx1262FskCrcType;

typedef struct {
    uint8_t spreading_factor; /**< 5..12 */
    uint32_t bandwidth_hz; /**< supported values only */
    Sx1262LoraCodingRate coding_rate;
    bool low_data_rate_optimize;
    uint8_t sync_word; /**< 0x12 private, 0x34 public */
    bool crc_enabled;
    bool implicit_header;
    bool iq_inverted;
    uint8_t symb_num_timeout; /**< 0 = disabled */
} Sx1262LoraConfig;

typedef struct {
    uint32_t bit_rate; /**< bps */
    uint32_t frequency_deviation; /**< Hz */
    uint32_t rx_bandwidth; /**< Hz, supported values only */
    Sx1262FskShaping shaping;
    Sx1262FskPreambleDetect preamble_detect;
    uint8_t sync_word[8];
    uint8_t sync_word_len; /**< 0..8 bytes */
    Sx1262FskCrcType crc;
    uint16_t crc_seed;
    uint16_t crc_poly;
    bool whitening;
    uint16_t whitening_seed;
} Sx1262FskConfig;

typedef struct {
    Sx1262Modulation modulation;
    uint32_t frequency; /**< Hz */
    int8_t tx_power; /**< dBm, -9..22 */
    Sx1262PaRamp tx_ramp;
    uint8_t pa_duty_cycle; /**< 0..7 */
    uint8_t hp_max; /**< 0..7 */
    bool use_ldo; /**< true = LDO, false = DC-DC */
    Sx1262TcxoVoltage tcxo_voltage;
    uint32_t tcxo_delay_us;
    Sx1262FallbackMode fallback_mode;
    bool dio2_rf_switch; /**< DIO2 drives the RF switch Tx enable */
    bool rx_boosted_gain;
    uint16_t preamble_length; /**< symbols (LoRa) or bits (GFSK) */
    bool fixed_length;
    uint8_t payload_length; /**< 0..255, fixed/implicit packet length */
    union {
        Sx1262LoraConfig lora;
        Sx1262FskConfig fsk;
    };
} Sx1262Config;

/** Received packet statistics */
typedef struct {
    float rssi; /**< dBm */
    float snr; /**< dB, LoRa only */
    int32_t frequency_error; /**< Hz, LoRa only */
} Sx1262RxStatus;

typedef struct Sx1262 Sx1262;

/* ---------------------------------------------------------------- */
/* Pure helpers (unit-testable, no hardware access)                 */
/* ---------------------------------------------------------------- */

/** Validate a configuration, returns Sx1262StatusInvalidParameter on bad values */
Sx1262Status sx1262_config_validate(const Sx1262Config* config);

/** Convert frequency in Hz to the 32 bit RF frequency value */
uint32_t sx1262_frequency_to_frf(uint32_t frequency_hz);

/** Convert LoRa bandwidth in Hz to the modulation parameter code, 0xFF if unsupported */
uint8_t sx1262_lora_bandwidth_to_code(uint32_t bandwidth_hz);

/** Convert GFSK Rx bandwidth in Hz to the modulation parameter code, 0xFF if unsupported */
uint8_t sx1262_fsk_rx_bandwidth_to_code(uint32_t bandwidth_hz);

/** Convert GFSK bit rate in bps to the modulation parameter value */
uint32_t sx1262_bit_rate_to_raw(uint32_t bit_rate);

/** Convert GFSK frequency deviation in Hz to the modulation parameter value */
uint32_t sx1262_freq_dev_to_raw(uint32_t freq_dev_hz);

/** Convert raw RSSI value to dBm */
float sx1262_rssi_to_dbm(uint8_t raw);


/** Convert raw SNR value (LoRa) to dB */
float sx1262_snr_to_db(uint8_t raw);

/**
 * Estimated time on air of one packet, in microseconds.
 *
 * Used by the hop engine to size a packet slot: the slot has to outlast the
 * packet, otherwise the next transmission starts before the previous one is
 * over. LoRa uses the Semtech formula (preamble + payload symbols), GFSK the
 * plain bit count over the bit rate.
 */
uint32_t sx1262_airtime_us(const Sx1262Config* config, size_t payload_len);

/**
 * Fill a configuration with the defaults of the given modulation.
 * The caller is expected to stamp the board level options on top.
 */
void sx1262_config_defaults(Sx1262Config* config, Sx1262Modulation modulation);

/* ---------------------------------------------------------------- */
/* Driver                                                           */
/* ---------------------------------------------------------------- */

Sx1262* sx1262_alloc(const Sx1262Bus* bus);
void sx1262_free(Sx1262* instance);

/** Hardware reset and wake-up */
Sx1262Status sx1262_reset(Sx1262* instance);

/** Reset, standby, base addresses and full calibration */
Sx1262Status sx1262_init(Sx1262* instance);

/** Validate and apply the full configuration atomically */
Sx1262Status sx1262_apply_config(Sx1262* instance, const Sx1262Config* config);

/**
 * Change the carrier frequency only: standby, image calibration when the band
 * changed, SetRfFrequency. This is the fast path for frequency hopping, it
 * skips the ~34 ms apply chain (TCXO settle, Calibrate(ALL), packet layer).
 * The caller is responsible for re-arming Tx/Rx afterwards.
 */
Sx1262Status sx1262_set_frequency(Sx1262* instance, uint32_t frequency_hz);

/** Get the active configuration */
const Sx1262Config* sx1262_get_config(const Sx1262* instance);

Sx1262Status sx1262_standby(Sx1262* instance);

/**
 * Keep the reference clock running in standby (STDBY_XOSC instead of STDBY_RC).
 *
 * Leaving STDBY_RC restarts the TCXO and costs its start-up delay on every
 * Rx/Tx entry (~5 ms on this board), which caps the turn-around rate. The radio
 * service switches this on while frequency hopping and off afterwards.
 */
void sx1262_set_fast_turnaround(Sx1262* instance, bool enabled);
Sx1262Status sx1262_sleep(Sx1262* instance);

/**
 * Load payload and start transmission.
 * @param timeout_ms Tx timeout, 0 = no timeout
 */
Sx1262Status sx1262_start_tx(Sx1262* instance, const uint8_t* data, size_t len, uint32_t timeout_ms);

/**
 * Start reception.
 * @param timeout_ms Rx timeout, 0 = continuous (or single when single is set)
 * @param single     leave Rx after the first packet
 */
Sx1262Status sx1262_start_rx(Sx1262* instance, uint32_t timeout_ms, bool single);

/**
 * Start reception with explicit SX1262 IRQ masks: `irq_mask` enables the chip
 * IRQ sources, `dio1_mask` selects which of them drive DIO1.  MeshCore needs
 * preamble/header flags readable while only RX_DONE interrupts the host.
 */
Sx1262Status sx1262_start_rx_ext(
    Sx1262* instance,
    uint32_t timeout_ms,
    bool single,
    uint16_t irq_mask,
    uint16_t dio1_mask);

/**
 * Start a LoRa channel activity detection (CAD) measurement.  The caller
 * polls the IRQ status for CAD_DONE and checks CAD_DETECTED.
 */
Sx1262Status sx1262_start_cad(Sx1262* instance);

/**
 * Read the received packet from the radio buffer.
 * Must be called after an RX_DONE interrupt.
 */
Sx1262Status sx1262_read_rx_packet(
    Sx1262* instance,
    uint8_t* data,
    size_t capacity,
    size_t* len,
    Sx1262RxStatus* status);

/** Read IRQ flags (does not clear them) */
uint16_t sx1262_get_irq_status(Sx1262* instance);

/** Clear IRQ flags */
Sx1262Status sx1262_clear_irq_status(Sx1262* instance, uint16_t mask);

/** Read chip status byte */
Sx1262Status sx1262_get_status(Sx1262* instance, uint8_t* status);

/** Read device error flags */
Sx1262Status sx1262_get_device_errors(Sx1262* instance, uint16_t* errors);

/** Raw register access */
Sx1262Status sx1262_read_register(Sx1262* instance, uint16_t address, uint8_t* data, size_t len);
Sx1262Status sx1262_write_register(Sx1262* instance, uint16_t address, const uint8_t* data, size_t len);

/** Raw data buffer access */
Sx1262Status sx1262_read_buffer(Sx1262* instance, uint8_t offset, uint8_t* data, size_t len);
Sx1262Status sx1262_write_buffer(Sx1262* instance, uint8_t offset, const uint8_t* data, size_t len);

/** Get the 32 bit random number from the radio */
Sx1262Status sx1262_get_random_number(Sx1262* instance, uint32_t* number);

/** Transmit an unmodulated carrier (test mode) */
Sx1262Status sx1262_set_tx_continuous_wave(Sx1262* instance);

/** Transmit an infinite preamble (test mode) */
Sx1262Status sx1262_set_tx_infinite_preamble(Sx1262* instance);

/** Instantaneous RSSI in dBm */
Sx1262Status sx1262_get_rssi_inst(Sx1262* instance, float* rssi);

#ifdef __cplusplus
}
#endif

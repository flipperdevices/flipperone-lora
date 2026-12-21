#include "../test_assert.h"

#include <sx1262/sx1262.h>
#include <sx1262/sx1262_regs.h>

/* ---------------------------------------------------------------- */
/* Mock SPI bus                                                     */
/* ---------------------------------------------------------------- */

#define MOCK_MAX_TRANSFERS (128U)
#define MOCK_LOG_SIZE (8192U)
#define MOCK_MAX_RESP (8U)

typedef struct {
    uint8_t opcode;
    size_t offset;
    uint8_t data[16];
    size_t len;
} MockResponse;

typedef struct {
    uint8_t tx_log[MOCK_LOG_SIZE];
    size_t tx_len;
    size_t transfer_offset[MOCK_MAX_TRANSFERS];
    size_t transfer_len[MOCK_MAX_TRANSFERS];
    size_t transfer_count;

    MockResponse responses[MOCK_MAX_RESP];
    size_t response_count;

    uint32_t reset_count;
    uint32_t delay_ms_total;
    bool rx_enable;
    uint32_t rx_enable_changes;
} MockBus;

/* 8 kB of transfer log: shared by all tests, zeroed by each of them */
static MockBus mock;

static bool mock_transfer(void* context, const uint8_t* tx, uint8_t* rx, size_t len) {
    MockBus* mock = context;

    if(mock->transfer_count < MOCK_MAX_TRANSFERS && (mock->tx_len + len) <= MOCK_LOG_SIZE) {
        mock->transfer_offset[mock->transfer_count] = mock->tx_len;
        mock->transfer_len[mock->transfer_count] = len;
        mock->transfer_count++;
        memcpy(&mock->tx_log[mock->tx_len], tx, len);
        mock->tx_len += len;
    }

    if(rx != NULL) {
        memset(rx, 0, len);
        if(len >= 2) {
            rx[1] = SX1262_STATUS_DATA_AVAILABLE;
        }
        for(size_t i = 0; i < mock->response_count; i++) {
            MockResponse* response = &mock->responses[i];
            if(response->opcode == tx[0] && (response->offset + response->len) <= len) {
                memcpy(&rx[response->offset], response->data, response->len);
            }
        }
    }
    return true;
}

static bool mock_wait_busy(void* context, uint32_t timeout_ms) {
    UNUSED(context);
    UNUSED(timeout_ms);
    return true;
}

static void mock_reset(void* context) {
    MockBus* mock = context;
    mock->reset_count++;
}

static void mock_delay_ms(void* context, uint32_t ms) {
    MockBus* mock = context;
    mock->delay_ms_total += ms;
}

static void mock_set_rx_enable(void* context, bool enable) {
    MockBus* mock = context;
    mock->rx_enable = enable;
    mock->rx_enable_changes++;
}

static void mock_add_response(MockBus* mock, uint8_t opcode, size_t offset, const uint8_t* data, size_t len) {
    MockResponse* response = &mock->responses[mock->response_count++];
    response->opcode = opcode;
    response->offset = offset;
    response->len = len;
    memcpy(response->data, data, len);
}

static const Sx1262Bus mock_bus_iface = {
    .context = NULL, /* patched in mock_bus_get */
    .transfer = mock_transfer,
    .wait_busy = mock_wait_busy,
    .reset = mock_reset,
    .delay_ms = mock_delay_ms,
    .set_rx_enable = mock_set_rx_enable,
};

/* Find the first transfer starting with opcode, return its length or 0 */
static size_t mock_find_command(MockBus* mock, uint8_t opcode, const uint8_t** data) {
    for(size_t i = 0; i < mock->transfer_count; i++) {
        const uint8_t* tx = &mock->tx_log[mock->transfer_offset[i]];
        if(tx[0] == opcode) {
            if(data != NULL) {
                *data = &tx[1];
            }
            return mock->transfer_len[i] - 1;
        }
    }
    return 0;
}

static void mock_clear(MockBus* mock) {
    mock->tx_len = 0;
    mock->transfer_count = 0;
}

/* ---------------------------------------------------------------- */
/* Configuration helpers                                            */
/* ---------------------------------------------------------------- */

static void make_lora_config(Sx1262Config* config) {
    memset(config, 0, sizeof(Sx1262Config));
    config->modulation = Sx1262ModulationLora;
    config->frequency = 868300000UL;
    config->tx_power = 14;
    config->tx_ramp = Sx1262PaRamp200us;
    config->pa_duty_cycle = 0x04;
    config->hp_max = 0x07;
    config->use_ldo = true;
    config->tcxo_voltage = Sx1262Tcxo1V8;
    config->tcxo_delay_us = 5000;
    config->fallback_mode = Sx1262FallbackStbRc;
    config->dio2_rf_switch = true;
    config->rx_boosted_gain = false;
    config->rx_sensitivity_patch = true;
    config->preamble_length = 8;
    config->lora.spreading_factor = 9;
    config->lora.bandwidth_hz = 125000;
    config->lora.coding_rate = Sx1262LoraCr4_5;
    config->lora.sync_word = 0x12;
    config->lora.crc_enabled = true;
}

static void make_fsk_config(Sx1262Config* config) {
    memset(config, 0, sizeof(Sx1262Config));
    config->modulation = Sx1262ModulationFsk;
    config->frequency = 433920000UL;
    config->tx_power = 10;
    config->tx_ramp = Sx1262PaRamp200us;
    config->pa_duty_cycle = 0x04;
    config->hp_max = 0x07;
    config->use_ldo = true;
    config->fallback_mode = Sx1262FallbackStbRc;
    config->dio2_rf_switch = true;
    config->rx_sensitivity_patch = true;
    config->preamble_length = 32;
    config->fixed_length = false;
    config->fsk.bit_rate = 19200;
    config->fsk.frequency_deviation = 4800;
    config->fsk.rx_bandwidth = 29300;
    config->fsk.shaping = Sx1262FskShapingBt0_5;
    config->fsk.preamble_detect = Sx1262FskPreambleDetect16;
    config->fsk.sync_word_len = 4;
    config->fsk.sync_word[0] = 0x93;
    config->fsk.sync_word[1] = 0x0B;
    config->fsk.sync_word[2] = 0x51;
    config->fsk.sync_word[3] = 0xDE;
    config->fsk.crc = Sx1262FskCrc2Byte;
    config->fsk.crc_seed = 0x1234;
    config->fsk.crc_poly = 0x1021;
    config->fsk.whitening = true;
    config->fsk.whitening_seed = 0x01FF;
}

/* ---------------------------------------------------------------- */
/* Tests                                                            */
/* ---------------------------------------------------------------- */

MU_TEST(test_pure_helpers) {
    ASSERT_EQ_INT(sx1262_frequency_to_frf(868300000UL), 910478540U);
    ASSERT_EQ_INT(sx1262_frequency_to_frf(433920000UL), 454998097U);

    ASSERT_EQ_INT(sx1262_bit_rate_to_raw(19200), 53333U);
    ASSERT_EQ_INT(sx1262_freq_dev_to_raw(4800), 5033U);

    ASSERT_TRUE(sx1262_rssi_to_dbm(200) == -100.0f);
    ASSERT_TRUE(sx1262_rssi_to_dbm(0) == 0.0f);
    ASSERT_TRUE(sx1262_snr_to_db(0xFC) == -1.0f);
    ASSERT_TRUE(sx1262_snr_to_db(8) == 2.0f);

    ASSERT_EQ_INT(sx1262_lora_bandwidth_to_code(125000), SX1262_LORA_BW_125_0);
    ASSERT_EQ_INT(sx1262_lora_bandwidth_to_code(500000), SX1262_LORA_BW_500_0);
    ASSERT_EQ_INT(sx1262_lora_bandwidth_to_code(7800), SX1262_LORA_BW_7_8);
    ASSERT_EQ_INT(sx1262_lora_bandwidth_to_code(31250), SX1262_LORA_BW_31_25);
    ASSERT_EQ_INT(sx1262_lora_bandwidth_to_code(100000), 0xFF);

    ASSERT_EQ_INT(sx1262_fsk_rx_bandwidth_to_code(29300), SX1262_GFSK_RX_BW_29_3);
    ASSERT_EQ_INT(sx1262_fsk_rx_bandwidth_to_code(467000), SX1262_GFSK_RX_BW_467_0);
    ASSERT_EQ_INT(sx1262_fsk_rx_bandwidth_to_code(4800), SX1262_GFSK_RX_BW_4_8);
    ASSERT_EQ_INT(sx1262_fsk_rx_bandwidth_to_code(12345), 0xFF);
}

MU_TEST(test_airtime) {
    Sx1262Config config;
    make_lora_config(&config);
    config.preamble_length = 8;
    config.lora.spreading_factor = 7;
    config.lora.bandwidth_hz = 125000;
    config.lora.coding_rate = Sx1262LoraCr4_5;

    /* SF7 / BW125 / CR4/5, 16 B: 8 preamble + 4.25 sync symbols, 16 payload
     * symbols at 1.024 ms = 52 ms, which is what the device reports as TxDone
     * airtime */
    uint32_t lora = sx1262_airtime_us(&config, 16);
    ASSERT_TRUE(lora > 45000 && lora < 60000);
    ASSERT_TRUE(sx1262_airtime_us(&config, 255) > lora);

    /* SF9 is four times the symbol time */
    config.lora.spreading_factor = 9;
    ASSERT_TRUE(sx1262_airtime_us(&config, 16) > lora * 3);

    Sx1262Config fsk;
    make_fsk_config(&fsk);
    fsk.preamble_length = 32;
    fsk.fsk.bit_rate = 50000;
    fsk.fsk.sync_word_len = 4;
    fsk.fsk.crc = Sx1262FskCrc1Byte;

    /* 32 preamble + 32 sync + 128 payload + 8 CRC bits at 50 kbit/s = 4 ms */
    uint32_t gfsk = sx1262_airtime_us(&fsk, 16);
    ASSERT_TRUE(gfsk >= 3800 && gfsk <= 4200);

    ASSERT_EQ_INT(sx1262_airtime_us(&fsk, 0), 0);
    ASSERT_EQ_INT(sx1262_airtime_us(NULL, 16), 0);
}

MU_TEST(test_config_validation) {
    Sx1262Config config;

    make_lora_config(&config);
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusOk);

    make_lora_config(&config);
    config.frequency = 100000000UL;
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusInvalidParameter);

    make_lora_config(&config);
    config.tx_power = 23;
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusInvalidParameter);

    make_lora_config(&config);
    config.tx_power = -10;
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusInvalidParameter);

    make_lora_config(&config);
    config.lora.spreading_factor = 4;
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusInvalidParameter);

    make_lora_config(&config);
    config.lora.bandwidth_hz = 100000;
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusInvalidParameter);

    make_fsk_config(&config);
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusOk);

    make_fsk_config(&config);
    config.fsk.bit_rate = 100;
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusInvalidParameter);

    make_fsk_config(&config);
    config.fsk.sync_word_len = 9;
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusInvalidParameter);

    make_fsk_config(&config);
    config.fsk.whitening_seed = 0x0200;
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusInvalidParameter);

    ASSERT_EQ_INT(sx1262_config_validate(NULL), Sx1262StatusInvalidParameter);
}

MU_TEST(test_init_sequence) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    ASSERT_TRUE(radio != NULL);
    ASSERT_EQ_INT(sx1262_init(radio), Sx1262StatusOk);
    ASSERT_EQ_INT(mock.reset_count, 1);

    const uint8_t* data = NULL;
    size_t len;

    /* standby RC */
    len = mock_find_command(&mock, SX1262_CMD_SET_STANDBY, &data);
    ASSERT_EQ_INT(len, 1);
    ASSERT_EQ_INT(data[0], SX1262_STANDBY_RC);

    /* buffer base address at 0 */
    len = mock_find_command(&mock, SX1262_CMD_SET_BUFFER_BASE_ADDRESS, &data);
    ASSERT_EQ_INT(len, 2);
    ASSERT_EQ_INT(data[0], 0);
    ASSERT_EQ_INT(data[1], 0);

    /* calibration is deferred to apply_config (needs the TCXO first) */
    ASSERT_EQ_INT(mock_find_command(&mock, SX1262_CMD_CALIBRATE, NULL), 0);

    /* all IRQs cleared */
    len = mock_find_command(&mock, SX1262_CMD_CLEAR_IRQ_STATUS, &data);
    ASSERT_EQ_INT(len, 2);
    ASSERT_EQ_INT(data[0], 0x43);
    ASSERT_EQ_INT(data[1], 0xFF);

    sx1262_free(radio);
}

MU_TEST(test_apply_lora_config) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_lora_config(&config);

    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);
    ASSERT_EQ_INT(sx1262_get_config(radio)->frequency, 868300000UL);

    const uint8_t* data = NULL;
    size_t len;

    /* TCXO 1.8 V on DIO3, 5000 us delay = 320 ticks */
    len = mock_find_command(&mock, SX1262_CMD_SET_DIO3_AS_TCXO_CTRL, &data);
    ASSERT_EQ_INT(len, 4);
    ASSERT_EQ_INT(data[0], SX1262_DIO3_OUTPUT_1_8);
    ASSERT_EQ_INT(data[1], 0x00);
    ASSERT_EQ_INT(data[2], 0x01);
    ASSERT_EQ_INT(data[3], 0x40);

    /* calibration runs during apply, after the TCXO is configured */
    len = mock_find_command(&mock, SX1262_CMD_CALIBRATE, &data);
    ASSERT_EQ_INT(len, 1);
    ASSERT_EQ_INT(data[0], SX1262_CALIBRATE_ALL);

    /* LDO regulator */
    len = mock_find_command(&mock, SX1262_CMD_SET_REGULATOR_MODE, &data);
    ASSERT_EQ_INT(len, 1);
    ASSERT_EQ_INT(data[0], SX1262_REGULATOR_LDO);

    /* DIO2 as RF switch */
    len = mock_find_command(&mock, SX1262_CMD_SET_DIO2_AS_RF_SWITCH_CTRL, &data);
    ASSERT_EQ_INT(len, 1);
    ASSERT_EQ_INT(data[0], SX1262_DIO2_AS_RF_SWITCH);

    /* image calibration for the 863-870 MHz band */
    len = mock_find_command(&mock, SX1262_CMD_CALIBRATE_IMAGE, &data);
    ASSERT_EQ_INT(len, 2);
    ASSERT_EQ_INT(data[0], SX1262_CAL_IMG_863_MHZ_1);
    ASSERT_EQ_INT(data[1], SX1262_CAL_IMG_863_MHZ_2);

    /* LoRa packet type */
    len = mock_find_command(&mock, SX1262_CMD_SET_PACKET_TYPE, &data);
    ASSERT_EQ_INT(len, 1);
    ASSERT_EQ_INT(data[0], SX1262_PACKET_TYPE_LORA);

    /* RF frequency */
    len = mock_find_command(&mock, SX1262_CMD_SET_RF_FREQUENCY, &data);
    ASSERT_EQ_INT(len, 4);
    ASSERT_EQ_INT(data[0], 0x36);
    ASSERT_EQ_INT(data[1], 0x44);
    ASSERT_EQ_INT(data[2], 0xCC);
    ASSERT_EQ_INT(data[3], 0xCC);

    /* PA configuration */
    len = mock_find_command(&mock, SX1262_CMD_SET_PA_CONFIG, &data);
    ASSERT_EQ_INT(len, 4);
    ASSERT_EQ_INT(data[0], 0x04);
    ASSERT_EQ_INT(data[1], 0x07);
    ASSERT_EQ_INT(data[2], 0x00);
    ASSERT_EQ_INT(data[3], 0x01);

    /* Tx power is the dBm value itself (two's complement): 14 dBm = 0x0E */
    len = mock_find_command(&mock, SX1262_CMD_SET_TX_PARAMS, &data);
    ASSERT_EQ_INT(len, 2);
    ASSERT_EQ_INT(data[0], 0x0E);
    ASSERT_EQ_INT(data[1], SX1262_PA_RAMP_200U);

    /* fallback to STDBY_RC */
    len = mock_find_command(&mock, SX1262_CMD_SET_RX_TX_FALLBACK_MODE, &data);
    ASSERT_EQ_INT(len, 1);
    ASSERT_EQ_INT(data[0], SX1262_FALLBACK_STDBY_RC);

    sx1262_free(radio);
}

MU_TEST(test_apply_lora_modulation_and_registers) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_lora_config(&config);

    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);

    const uint8_t* data = NULL;
    size_t len;

    /* modulation parameters: SF9, BW 125 kHz, CR 4/5, no LDRO */
    len = mock_find_command(&mock, SX1262_CMD_SET_MODULATION_PARAMS, &data);
    ASSERT_EQ_INT(len, 4);
    ASSERT_EQ_INT(data[0], 9);
    ASSERT_EQ_INT(data[1], SX1262_LORA_BW_125_0);
    ASSERT_EQ_INT(data[2], SX1262_LORA_CR_4_5);
    ASSERT_EQ_INT(data[3], 0x00);

    /* packet parameters: preamble 8, explicit header, CRC on */
    len = mock_find_command(&mock, SX1262_CMD_SET_PACKET_PARAMS, &data);
    ASSERT_EQ_INT(len, 6);
    ASSERT_EQ_INT(data[0], 0x00);
    ASSERT_EQ_INT(data[1], 0x08);
    ASSERT_EQ_INT(data[2], SX1262_LORA_HEADER_EXPLICIT);
    ASSERT_EQ_INT(data[3], 0xFF);
    ASSERT_EQ_INT(data[4], SX1262_LORA_CRC_ON);
    ASSERT_EQ_INT(data[5], SX1262_LORA_IQ_STANDARD);

    /* LoRa sync word 0x12 -> registers 0x14 0x24 */
    len = mock_find_command(&mock, SX1262_CMD_WRITE_REGISTER, &data);
    ASSERT_EQ_INT(len, 4);
    ASSERT_EQ_INT(data[0], 0x07);
    ASSERT_EQ_INT(data[1], 0x40);
    ASSERT_EQ_INT(data[2], 0x14);
    ASSERT_EQ_INT(data[3], 0x24);

    /* rx gain register (power saving) */
    bool rx_gain_found = false;
    bool rx_patch_read = false;
    bool rx_patch_set = false;
    for(size_t i = 0; i < mock.transfer_count; i++) {
        const uint8_t* tx = &mock.tx_log[mock.transfer_offset[i]];
        if(tx[0] == SX1262_CMD_WRITE_REGISTER && tx[1] == 0x08 && tx[2] == 0xAC && tx[3] == SX1262_RX_GAIN_POWER_SAVING) {
            rx_gain_found = true;
        }
        if(tx[0] == SX1262_CMD_READ_REGISTER && tx[1] == 0x08 && tx[2] == 0xB5) {
            rx_patch_read = true;
        }
        if(tx[0] == SX1262_CMD_WRITE_REGISTER && tx[1] == 0x08 && tx[2] == 0xB5 &&
           tx[3] == SX1262_RX_SENSITIVITY_PATCH_BIT) {
            rx_patch_set = true;
        }
    }
    ASSERT_TRUE(rx_gain_found);
    ASSERT_TRUE(rx_patch_read);
    ASSERT_TRUE(rx_patch_set);

    sx1262_free(radio);
}

MU_TEST(test_apply_fsk_config) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_fsk_config(&config);

    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);

    const uint8_t* data = NULL;
    size_t len;

    /* modulation parameters: bitrate raw 53333, shaping BT0.5, Rx BW code, deviation raw 5033 */
    len = mock_find_command(&mock, SX1262_CMD_SET_MODULATION_PARAMS, &data);
    ASSERT_EQ_INT(len, 8);
    ASSERT_EQ_INT(data[0], (53333 >> 16) & 0xFF);
    ASSERT_EQ_INT(data[1], (53333 >> 8) & 0xFF);
    ASSERT_EQ_INT(data[2], 53333 & 0xFF);
    ASSERT_EQ_INT(data[3], SX1262_GFSK_SHAPING_BT_0_5);
    ASSERT_EQ_INT(data[4], SX1262_GFSK_RX_BW_29_3);
    ASSERT_EQ_INT(data[5], (5033 >> 16) & 0xFF);
    ASSERT_EQ_INT(data[6], (5033 >> 8) & 0xFF);
    ASSERT_EQ_INT(data[7], 5033 & 0xFF);

    /* packet parameters */
    len = mock_find_command(&mock, SX1262_CMD_SET_PACKET_PARAMS, &data);
    ASSERT_EQ_INT(len, 9);
    ASSERT_EQ_INT(data[0], 0x00);
    ASSERT_EQ_INT(data[1], 32); /* preamble bits */
    ASSERT_EQ_INT(data[2], SX1262_GFSK_PREAMBLE_DETECT_16);
    ASSERT_EQ_INT(data[3], 32); /* sync word length in bits */
    ASSERT_EQ_INT(data[4], 0x00); /* address comparison is never programmed */
    ASSERT_EQ_INT(data[5], SX1262_GFSK_PACKET_VARIABLE);
    ASSERT_EQ_INT(data[6], 0xFF);
    ASSERT_EQ_INT(data[7], SX1262_GFSK_CRC_2_BYTE);
    ASSERT_EQ_INT(data[8], SX1262_GFSK_WHITENING_ON);

    /* sync word registers */
    bool sync_found = false, crc_seed_found = false, crc_poly_found = false, whitening_found = false;
    for(size_t i = 0; i < mock.transfer_count; i++) {
        const uint8_t* tx = &mock.tx_log[mock.transfer_offset[i]];
        if(tx[0] != SX1262_CMD_WRITE_REGISTER) continue;
        uint16_t address = ((uint16_t)tx[1] << 8) | tx[2];
        if(address == SX1262_REG_SYNC_WORD_0 && tx[3] == 0x93 && tx[4] == 0x0B && tx[5] == 0x51 && tx[6] == 0xDE) {
            sync_found = true;
        }
        if(address == SX1262_REG_CRC_INITIAL_MSB && tx[3] == 0x12 && tx[4] == 0x34) {
            crc_seed_found = true;
        }
        if(address == SX1262_REG_CRC_POLYNOMIAL_MSB && tx[3] == 0x10 && tx[4] == 0x21) {
            crc_poly_found = true;
        }
        /* whitening seed 0x1FF with 7 MSBs of the register preserved (read returns 0) */
        if(address == SX1262_REG_WHITENING_INITIAL_MSB && tx[3] == 0x01 && tx[4] == 0xFF) {
            whitening_found = true;
        }
    }
    ASSERT_TRUE(sync_found);
    ASSERT_TRUE(crc_seed_found);
    ASSERT_TRUE(crc_poly_found);
    ASSERT_TRUE(whitening_found);

    sx1262_free(radio);
}

MU_TEST(test_apply_regulator_mode) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_lora_config(&config);

    /* DC-DC: what the f150 board runs */
    config.use_ldo = false;
    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);

    const uint8_t* data = NULL;
    ASSERT_EQ_INT(mock_find_command(&mock, SX1262_CMD_SET_REGULATOR_MODE, &data), 1);
    ASSERT_EQ_INT(data[0], SX1262_REGULATOR_DC_DC);

    /* LDO is still selectable for boards that need it */
    memset(&mock, 0, sizeof(mock));
    config.use_ldo = true;
    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);
    ASSERT_EQ_INT(mock_find_command(&mock, SX1262_CMD_SET_REGULATOR_MODE, &data), 1);
    ASSERT_EQ_INT(data[0], SX1262_REGULATOR_LDO);

    sx1262_free(radio);
}

MU_TEST(test_start_tx) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_lora_config(&config);
    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);

    mock_clear(&mock);

    const uint8_t payload[] = {0x01, 0x02, 0x03};
    ASSERT_EQ_INT(sx1262_start_tx(radio, payload, sizeof(payload), 1000), Sx1262StatusOk);

    const uint8_t* data = NULL;
    size_t len;

    /* payload is written to buffer offset 0 */
    len = mock_find_command(&mock, SX1262_CMD_WRITE_BUFFER, &data);
    ASSERT_EQ_INT(len, 4);
    ASSERT_EQ_INT(data[0], 0x00);
    ASSERT_EQ_MEM(&data[1], payload, 3);

    /* the receive path is off during Tx */
    ASSERT_TRUE(!mock.rx_enable);

    /* Tx with 1000 ms timeout = 64000 ticks */
    len = mock_find_command(&mock, SX1262_CMD_SET_TX, &data);
    ASSERT_EQ_INT(len, 3);
    ASSERT_EQ_INT(data[0], 0x00);
    ASSERT_EQ_INT(data[1], 0xFA);
    ASSERT_EQ_INT(data[2], 0x00);

    /* packet params payload length updated to 3 */
    len = mock_find_command(&mock, SX1262_CMD_SET_PACKET_PARAMS, &data);
    ASSERT_EQ_INT(len, 6);
    ASSERT_EQ_INT(data[3], 3);

    /* Tx IRQs are routed to DIO1 */
    len = mock_find_command(&mock, SX1262_CMD_SET_DIO_IRQ_PARAMS, &data);
    ASSERT_EQ_INT(len, 8);
    ASSERT_EQ_INT(data[0], 0x02);
    ASSERT_EQ_INT(data[1], 0x01);
    ASSERT_EQ_INT(data[2], 0x02);
    ASSERT_EQ_INT(data[3], 0x01);

    /* invalid lengths are rejected */
    ASSERT_EQ_INT(sx1262_start_tx(radio, payload, 0, 1000), Sx1262StatusInvalidParameter);
    ASSERT_EQ_INT(sx1262_start_tx(radio, payload, 256, 1000), Sx1262StatusInvalidParameter);

    sx1262_free(radio);
}

MU_TEST(test_start_rx) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_lora_config(&config);
    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);

    mock_clear(&mock);
    ASSERT_EQ_INT(sx1262_start_rx(radio, 0, false), Sx1262StatusOk);

    const uint8_t* data = NULL;
    size_t len;

    /* continuous reception: infinite timeout */
    len = mock_find_command(&mock, SX1262_CMD_SET_RX, &data);
    ASSERT_EQ_INT(len, 3);
    ASSERT_EQ_INT(data[0], 0xFF);
    ASSERT_EQ_INT(data[1], 0xFF);
    ASSERT_EQ_INT(data[2], 0xFF);

    /* the receive path is on */
    ASSERT_TRUE(mock.rx_enable);

    mock_clear(&mock);
    ASSERT_EQ_INT(sx1262_start_rx(radio, 0, true), Sx1262StatusOk);
    len = mock_find_command(&mock, SX1262_CMD_SET_RX, &data);
    ASSERT_EQ_INT(len, 3);
    ASSERT_EQ_INT(data[0], 0x00);
    ASSERT_EQ_INT(data[1], 0x00);
    ASSERT_EQ_INT(data[2], 0x00);

    mock_clear(&mock);
    ASSERT_EQ_INT(sx1262_start_rx(radio, 2000, false), Sx1262StatusOk);
    len = mock_find_command(&mock, SX1262_CMD_SET_RX, &data);
    ASSERT_EQ_INT(len, 3);
    ASSERT_EQ_INT(data[0], 0x01);
    ASSERT_EQ_INT(data[1], 0xF4);
    ASSERT_EQ_INT(data[2], 0x00); /* 2000 ms = 128000 ticks = 0x01F400 */

    sx1262_free(radio);
}

MU_TEST(test_read_rx_packet) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_lora_config(&config);
    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);

    /* canned responses */
    mock_add_response(&mock, SX1262_CMD_GET_RX_BUFFER_STATUS, 2, (const uint8_t[]){0x03, 0x05}, 2);
    mock_add_response(&mock, SX1262_CMD_READ_BUFFER, 3, (const uint8_t[]){0xDE, 0xAD, 0xBE}, 3);
    mock_add_response(&mock, SX1262_CMD_GET_PACKET_STATUS, 2, (const uint8_t[]){0xB4, 0xFC, 0x00}, 3);
    mock_add_response(&mock, SX1262_CMD_READ_REGISTER, 4, (const uint8_t[]){0x04, 0x00, 0x00}, 3);

    uint8_t data[16];
    size_t len = 0;
    Sx1262RxStatus status = {0};
    ASSERT_EQ_INT(sx1262_read_rx_packet(radio, data, sizeof(data), &len, &status), Sx1262StatusOk);

    ASSERT_EQ_INT(len, 3);
    {
        const uint8_t expected[] = {0xDE, 0xAD, 0xBE};
        ASSERT_EQ_MEM(data, expected, 3);
    }

    /* RSSI 0xB4 = -90 dBm */
    ASSERT_TRUE(status.rssi == -90.0f);
    /* SNR 0xFC = -1 dB */
    ASSERT_TRUE(status.snr == -1.0f);
    /* frequency error: 0x040000 * 1.55 / (1600/125) */
    ASSERT_EQ_INT(status.frequency_error, (int32_t)(1.55f * 0x040000 / 12.8f));

    sx1262_free(radio);
}

MU_TEST(test_read_rx_packet_fsk_rssi) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_fsk_config(&config);
    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);

    /* GFSK packet status is RssiSync, RssiAvg: the first byte is only valid
     * with the preamble detector running, so the average must be used */
    mock_add_response(&mock, SX1262_CMD_GET_RX_BUFFER_STATUS, 2, (const uint8_t[]){0x04, 0x00}, 2);
    mock_add_response(&mock, SX1262_CMD_GET_PACKET_STATUS, 2, (const uint8_t[]){0x02, 0x4E, 0x00}, 3);
    mock_add_response(&mock, SX1262_CMD_READ_BUFFER, 3, (const uint8_t[]){0x11, 0x22, 0x33, 0x44}, 4);

    uint8_t data[16];
    size_t len = 0;
    Sx1262RxStatus status = {0};
    ASSERT_EQ_INT(sx1262_read_rx_packet(radio, data, sizeof(data), &len, &status), Sx1262StatusOk);

    ASSERT_EQ_INT(len, 4);
    /* 0x4E = 78 raw -> -39 dBm, not the RssiSync byte (0x02 -> -1 dBm) */
    ASSERT_TRUE(status.rssi == -39.0f);
    ASSERT_TRUE(status.snr == 0.0f);

    sx1262_free(radio);
}

MU_TEST(test_irq_and_register_access) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);

    mock_add_response(&mock, SX1262_CMD_GET_IRQ_STATUS, 2, (const uint8_t[]){0x00, 0x02}, 2);
    ASSERT_EQ_INT(sx1262_get_irq_status(radio), SX1262_IRQ_RX_DONE);

    ASSERT_EQ_INT(sx1262_clear_irq_status(radio, SX1262_IRQ_CRC_ERROR), Sx1262StatusOk);
    const uint8_t* data = NULL;
    size_t len = mock_find_command(&mock, SX1262_CMD_CLEAR_IRQ_STATUS, &data);
    ASSERT_EQ_INT(len, 2);
    ASSERT_EQ_INT(data[0], 0x00);
    ASSERT_EQ_INT(data[1], 0x40);

    /* raw register write */
    mock_clear(&mock);
    ASSERT_EQ_INT(sx1262_write_register(radio, 0x06C0, (const uint8_t[]){0xAA, 0xBB}, 2), Sx1262StatusOk);
    len = mock_find_command(&mock, SX1262_CMD_WRITE_REGISTER, &data);
    ASSERT_EQ_INT(len, 4);
    ASSERT_EQ_INT(data[0], 0x06);
    ASSERT_EQ_INT(data[1], 0xC0);
    ASSERT_EQ_INT(data[2], 0xAA);
    ASSERT_EQ_INT(data[3], 0xBB);

    /* raw register read */
    mock_add_response(&mock, SX1262_CMD_READ_REGISTER, 4, (const uint8_t[]){0x12, 0x34}, 2);
    uint8_t reg[2] = {0};
    ASSERT_EQ_INT(sx1262_read_register(radio, 0x06C0, reg, 2), Sx1262StatusOk);
    ASSERT_EQ_INT(reg[0], 0x12);
    ASSERT_EQ_INT(reg[1], 0x34);

    sx1262_free(radio);
}

MU_TEST(test_rx_enable_control) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_lora_config(&config);
    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);
    ASSERT_TRUE(!mock.rx_enable);

    /* Rx routes the switch, leaving Rx detaches it */
    ASSERT_EQ_INT(sx1262_start_rx(radio, 0, false), Sx1262StatusOk);
    ASSERT_TRUE(mock.rx_enable);
    ASSERT_EQ_INT(sx1262_standby(radio), Sx1262StatusOk);
    ASSERT_TRUE(!mock.rx_enable);

    const uint8_t payload[] = {0x01};
    ASSERT_EQ_INT(sx1262_start_rx(radio, 0, false), Sx1262StatusOk);
    ASSERT_TRUE(mock.rx_enable);
    ASSERT_EQ_INT(sx1262_start_tx(radio, payload, 1, 1000), Sx1262StatusOk);
    ASSERT_TRUE(!mock.rx_enable);

    ASSERT_EQ_INT(sx1262_start_rx(radio, 0, false), Sx1262StatusOk);
    ASSERT_TRUE(mock.rx_enable);
    ASSERT_EQ_INT(sx1262_sleep(radio), Sx1262StatusOk);
    ASSERT_TRUE(!mock.rx_enable);

    sx1262_free(radio);
}

MU_TEST(test_config_defaults) {
    Sx1262Config config;

    /* both modulation defaults must validate, the CLI relies on that when
     * `radio set modem fsk` resets the modem specific parameters */
    sx1262_config_defaults(&config, Sx1262ModulationLora);
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusOk);
    ASSERT_EQ_INT(config.modulation, Sx1262ModulationLora);
    ASSERT_EQ_INT(config.lora.spreading_factor, 9);

    sx1262_config_defaults(&config, Sx1262ModulationFsk);
    ASSERT_EQ_INT(sx1262_config_validate(&config), Sx1262StatusOk);
    ASSERT_EQ_INT(config.modulation, Sx1262ModulationFsk);
    ASSERT_EQ_INT(config.fsk.bit_rate, 4800);
    ASSERT_TRUE(config.fsk.frequency_deviation > 0);
}

MU_TEST(test_sticky_command_timeout_status) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);

    /* After SetRx hit its RxTimeout the chip answers the next commands with
     * CMD_TIMEOUT in the status field while still returning valid data. The
     * RxTimeout IRQ has to survive that, otherwise the host never learns that
     * reception ended. */
    mock_add_response(&mock, SX1262_CMD_GET_IRQ_STATUS, 1, (const uint8_t[]){SX1262_STATUS_CMD_TIMEOUT}, 1);
    mock_add_response(
        &mock, SX1262_CMD_GET_IRQ_STATUS, 2, (const uint8_t[]){SX1262_IRQ_TIMEOUT >> 8, SX1262_IRQ_TIMEOUT & 0xFF}, 2);
    ASSERT_EQ_INT(sx1262_get_irq_status(radio), SX1262_IRQ_TIMEOUT);

    /* A command the chip actually rejected is still an error */
    mock_clear(&mock);
    mock_add_response(&mock, SX1262_CMD_READ_REGISTER, 1, (const uint8_t[]){SX1262_STATUS_CMD_INVALID}, 1);
    uint8_t reg[1] = {0};
    ASSERT_EQ_INT(sx1262_read_register(radio, 0x0740, reg, 1), Sx1262StatusError);

    sx1262_free(radio);
}

MU_TEST(test_tx_power_and_test_modes) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_lora_config(&config);

    const uint8_t* data = NULL;

    /* tx power is the dBm value in two's complement, not an offset */
    config.tx_power = -9;
    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);
    size_t len = mock_find_command(&mock, SX1262_CMD_SET_TX_PARAMS, &data);
    ASSERT_EQ_INT(len, 2);
    ASSERT_EQ_INT(data[0], 0xF7);

    config.tx_power = 22;
    mock_clear(&mock);
    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);
    mock_find_command(&mock, SX1262_CMD_SET_TX_PARAMS, &data);
    ASSERT_EQ_INT(data[0], 0x16);

    /* RF test modes are single commands, the receive path stays off */
    mock_clear(&mock);
    ASSERT_EQ_INT(sx1262_set_tx_continuous_wave(radio), Sx1262StatusOk);
    len = mock_find_command(&mock, SX1262_CMD_SET_TX_CONTINUOUS_WAVE, &data);
    ASSERT_EQ_INT(len, 0);
    ASSERT_TRUE(!mock.rx_enable);

    ASSERT_EQ_INT(sx1262_set_tx_infinite_preamble(radio), Sx1262StatusOk);
    len = mock_find_command(&mock, SX1262_CMD_SET_TX_INFINITE_PREAMBLE, &data);
    ASSERT_EQ_INT(len, 0);
    ASSERT_TRUE(!mock.rx_enable);

    sx1262_free(radio);
}

MU_TEST(test_set_frequency_fast_path) {
    memset(&mock, 0, sizeof(mock));
    Sx1262Bus bus = mock_bus_iface;
    bus.context = &mock;

    Sx1262* radio = sx1262_alloc(&bus);
    Sx1262Config config;
    make_lora_config(&config);
    ASSERT_EQ_INT(sx1262_apply_config(radio, &config), Sx1262StatusOk);

    /* a hop inside the calibrated band is one SetRfFrequency: no TCXO settle,
     * no Calibrate(ALL), no image calibration, no packet layer */
    mock_clear(&mock);
    ASSERT_EQ_INT(sx1262_set_frequency(radio, 868500000UL), Sx1262StatusOk);
    ASSERT_EQ_INT(mock_find_command(&mock, SX1262_CMD_CALIBRATE, NULL), 0);
    ASSERT_EQ_INT(mock_find_command(&mock, SX1262_CMD_CALIBRATE_IMAGE, NULL), 0);
    ASSERT_EQ_INT(mock_find_command(&mock, SX1262_CMD_SET_PACKET_PARAMS, NULL), 0);

    const uint8_t* data = NULL;
    size_t len = mock_find_command(&mock, SX1262_CMD_SET_RF_FREQUENCY, &data);
    ASSERT_EQ_INT(len, 4);
    uint32_t frf = sx1262_frequency_to_frf(868500000UL);
    ASSERT_EQ_INT(data[0], (frf >> 24) & 0xFF);
    ASSERT_EQ_INT(data[1], (frf >> 16) & 0xFF);
    ASSERT_EQ_INT(data[2], (frf >> 8) & 0xFF);
    ASSERT_EQ_INT(data[3], frf & 0xFF);
    ASSERT_EQ_INT(sx1262_get_config(radio)->frequency, 868500000UL);

    /* moving to another band recalibrates the image once, later hops in that
     * band are cheap again */
    mock_clear(&mock);
    ASSERT_EQ_INT(sx1262_set_frequency(radio, 915000000UL), Sx1262StatusOk);
    len = mock_find_command(&mock, SX1262_CMD_CALIBRATE_IMAGE, &data);
    ASSERT_EQ_INT(len, 2);
    ASSERT_EQ_INT(data[0], SX1262_CAL_IMG_902_MHZ_1);
    ASSERT_EQ_INT(data[1], SX1262_CAL_IMG_902_MHZ_2);

    mock_clear(&mock);
    ASSERT_EQ_INT(sx1262_set_frequency(radio, 915500000UL), Sx1262StatusOk);
    ASSERT_EQ_INT(mock_find_command(&mock, SX1262_CMD_CALIBRATE_IMAGE, NULL), 0);

    ASSERT_EQ_INT(sx1262_set_frequency(radio, 100000000UL), Sx1262StatusInvalidParameter);
    ASSERT_EQ_INT(sx1262_set_frequency(radio, 1000000000UL), Sx1262StatusInvalidParameter);

    /* an unconfigured driver refuses to hop */
    Sx1262* fresh = sx1262_alloc(&bus);
    ASSERT_EQ_INT(sx1262_set_frequency(fresh, 868500000UL), Sx1262StatusNotConfigured);
    sx1262_free(fresh);

    sx1262_free(radio);
}

MU_TEST_SUITE(sx1262_suite) {
    MU_RUN_TEST(test_pure_helpers);
    MU_RUN_TEST(test_airtime);
    MU_RUN_TEST(test_config_validation);
    MU_RUN_TEST(test_init_sequence);
    MU_RUN_TEST(test_apply_lora_config);
    MU_RUN_TEST(test_apply_lora_modulation_and_registers);
    MU_RUN_TEST(test_apply_fsk_config);
    MU_RUN_TEST(test_apply_regulator_mode);
    MU_RUN_TEST(test_start_tx);
    MU_RUN_TEST(test_start_rx);
    MU_RUN_TEST(test_read_rx_packet);
    MU_RUN_TEST(test_read_rx_packet_fsk_rssi);
    MU_RUN_TEST(test_irq_and_register_access);
    MU_RUN_TEST(test_rx_enable_control);
    MU_RUN_TEST(test_config_defaults);
    MU_RUN_TEST(test_tx_power_and_test_modes);
    MU_RUN_TEST(test_sticky_command_timeout_status);
    MU_RUN_TEST(test_set_frequency_fast_path);
}

int run_sx1262_test(void) {
    MU_RUN_SUITE(sx1262_suite);
    return MU_EXIT_CODE;
}

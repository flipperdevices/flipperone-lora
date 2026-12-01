/**
 * @file radio_cli_set.c
 * @brief `radio set` command: parameter reference and parsing
 */
#include "radio_cli_i.h"

#include <board_config.h>
#include <string.h>

void radio_cli_print_set_usage(void) {
    printf("Settable parameters:\r\n");
    printf("  modem <lora|fsk>     - modulation, resets that modem's parameters and keeps the frequency\r\n");
    printf("  freq <hz>            - carrier frequency, %lu..%lu\r\n",
           (unsigned long)BOARD_RADIO_FREQ_MIN_HZ,
           (unsigned long)BOARD_RADIO_FREQ_MAX_HZ);
    printf("  power <dbm>          - Tx power %d..%d dBm; the PA configuration is fixed by the board\r\n",
           (int)BOARD_RADIO_POWER_MIN_DBM,
           (int)BOARD_RADIO_POWER_MAX_DBM);
    printf("  preamble <n>         - preamble length, symbols for lora, bits for fsk\r\n");
    printf("  fixed <0|1>          - fixed packet length instead of explicit header\r\n");
    printf("  payload_len <n>      - packet length used when fixed <1>, 1..255\r\n");
    printf("  ramp <0..7>          - PA ramp time, 0=10us 1=20us 2=40us 3=80us 4=200us 5=800us 6=1700us 7=3400us\r\n");
    printf("  rx_gain <normal|boost> - boosted Rx gain, costs current, helps weak signals\r\n");
    printf("LoRa parameters:\r\n");
    printf("  sf <5..12>           - spreading factor\r\n");
    printf("  bw <hz>              - bandwidth: 7800 10400 15600 20800 31250 41700 62500 125000 250000 500000\r\n");
    printf("  cr <5..8>            - coding rate 4/5 .. 4/8\r\n");
    printf("  ldro <0|1>           - low data rate optimize, needed for long symbols at low bandwidth\r\n");
    printf("  sw <hex byte>        - sync word, 0x12 private, 0x34 public\r\n");
    printf("  lcrc <0|1>           - payload CRC\r\n");
    printf("  implicit <0|1>       - implicit header, take the length from payload_len\r\n");
    printf("  iq <0|1>             - inverted IQ polarity\r\n");
    printf("  symb_timeout <n>     - LoRa symbol timeout for header detection, 0 = disabled\r\n");
    printf("GFSK parameters:\r\n");
    printf("  bitrate <bps>        - bit rate, 600..300000\r\n");
    printf("  dev <hz>             - frequency deviation, 1..200000\r\n");
    printf("  rxbw <hz>            - Rx bandwidth: 4800 5800 7300 9700 11700 14600 19500 23400 29300 39000\r\n");
    printf("                         46900 58600 78200 93800 117300 156200 187200 234300 312000 373600 467000\r\n");
    printf("  shaping <none|0.3|0.5|0.7|1.0> - Gaussian filter BT product\r\n");
    printf("  preamble_detect <off|8|16|24|32> - minimum preamble length for detection\r\n");
    printf("  sync <hex>           - sync word, 0..8 bytes (0x prefix allowed)\r\n");
    printf("  crc <off|1|2|1i|2i>  - packet CRC type, `i` = inverted\r\n");
    printf("  crc_seed <n>         - CRC seed\r\n");
    printf("  crc_poly <n>         - CRC polynomial\r\n");
    printf("  whitening <0|1>      - data whitening\r\n");
    printf("  whitening_seed <n>   - whitening seed, 0..511\r\n");
}

static RadioCliParamGroup radio_cli_param_group(const char* name) {
    static const char* const lora_params[] = {
        "sf", "bw", "cr", "ldro", "sw", "lcrc", "implicit", "iq", "symb_timeout"};
    static const char* const fsk_params[] = {
        "bitrate",
        "dev",
        "rxbw",
        "shaping",
        "preamble_detect",
        "sync",
        "crc",
        "crc_seed",
        "crc_poly",
        "whitening",
        "whitening_seed",
    };

    for(size_t i = 0; i < COUNT_OF(lora_params); i++) {
        if(strcmp(name, lora_params[i]) == 0) return RadioCliParamLora;
    }
    for(size_t i = 0; i < COUNT_OF(fsk_params); i++) {
        if(strcmp(name, fsk_params[i]) == 0) return RadioCliParamFsk;
    }
    return RadioCliParamCommon;
}

/** Result of applying one parameter */
typedef enum {
    RadioCliSetUnknown,
    RadioCliSetOk,
    RadioCliSetBadValue,
} RadioCliSetResult;

/** modem / frequency / power / packet shape, valid for both modulations */
static RadioCliSetResult radio_cli_set_common(const char* param, FuriString* args, Sx1262Config* config) {
    uint32_t uvalue;
    int32_t ivalue;
    int evalue;

    if(strcmp(param, "modem") == 0) {
        if(!radio_cli_parse_enum(args,
                                 (const RadioCliEnumPair[]){
                                     {"lora", Sx1262ModulationLora},
                                     {"fsk", Sx1262ModulationFsk},
                                 },
                                 2,
                                 &evalue))
            return RadioCliSetBadValue;

        if((Sx1262Modulation)evalue != config->modulation) {
            /* switching modem type resets the modem specific parameters */
            Sx1262Modulation modulation = (Sx1262Modulation)evalue;
            uint32_t frequency = config->frequency;
            radio_service_get_default_config(config, modulation);
            config->frequency = frequency;
        }
        return RadioCliSetOk;
    }
    if(strcmp(param, "freq") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->frequency = uvalue;
        return RadioCliSetOk;
    }
    if(strcmp(param, "power") == 0) {
        if(!radio_cli_parse_i32(args, &ivalue)) return RadioCliSetBadValue;
        config->tx_power = (int8_t)ivalue;
        return RadioCliSetOk;
    }
    if(strcmp(param, "preamble") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->preamble_length = (uint16_t)uvalue;
        return RadioCliSetOk;
    }
    if(strcmp(param, "fixed") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->fixed_length = (uvalue != 0);
        return RadioCliSetOk;
    }
    if(strcmp(param, "payload_len") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->payload_length = (uint8_t)uvalue;
        return RadioCliSetOk;
    }
    if(strcmp(param, "ramp") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->tx_ramp = (Sx1262PaRamp)uvalue;
        return RadioCliSetOk;
    }
    if(strcmp(param, "rx_gain") == 0) {
        if(!radio_cli_parse_enum(args,
                                 (const RadioCliEnumPair[]){
                                     {"normal", 0},
                                     {"boost", 1},
                                 },
                                 2,
                                 &evalue))
            return RadioCliSetBadValue;
        config->rx_boosted_gain = (evalue != 0);
        return RadioCliSetOk;
    }

    return RadioCliSetUnknown;
}

static RadioCliSetResult radio_cli_set_lora(const char* param, FuriString* args, Sx1262Config* config) {
    uint32_t uvalue;

    if(strcmp(param, "sf") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->lora.spreading_factor = (uint8_t)uvalue;
    } else if(strcmp(param, "bw") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->lora.bandwidth_hz = uvalue;
    } else if(strcmp(param, "cr") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->lora.coding_rate = (Sx1262LoraCodingRate)(uvalue - 5);
    } else if(strcmp(param, "ldro") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->lora.low_data_rate_optimize = (uvalue != 0);
    } else if(strcmp(param, "sw") == 0) {
        uint8_t sync_word;
        size_t len;
        if(!radio_cli_parse_hex(args, &sync_word, 1, &len)) return RadioCliSetBadValue;
        config->lora.sync_word = sync_word;
    } else if(strcmp(param, "lcrc") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->lora.crc_enabled = (uvalue != 0);
    } else if(strcmp(param, "implicit") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->lora.implicit_header = (uvalue != 0);
    } else if(strcmp(param, "iq") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->lora.iq_inverted = (uvalue != 0);
    } else if(strcmp(param, "symb_timeout") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->lora.symb_num_timeout = (uint8_t)uvalue;
    } else {
        return RadioCliSetUnknown;
    }

    return RadioCliSetOk;
}

static RadioCliSetResult radio_cli_set_fsk(const char* param, FuriString* args, Sx1262Config* config) {
    uint32_t uvalue;
    int evalue;

    if(strcmp(param, "bitrate") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->fsk.bit_rate = uvalue;
    } else if(strcmp(param, "dev") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->fsk.frequency_deviation = uvalue;
    } else if(strcmp(param, "rxbw") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->fsk.rx_bandwidth = uvalue;
    } else if(strcmp(param, "shaping") == 0) {
        if(!radio_cli_parse_enum(
               args, radio_cli_shaping_table, RADIO_CLI_SHAPING_COUNT, &evalue))
            return RadioCliSetBadValue;
        config->fsk.shaping = (Sx1262FskShaping)evalue;
    } else if(strcmp(param, "preamble_detect") == 0) {
        if(!radio_cli_parse_enum(
               args, radio_cli_preamble_detect_table, RADIO_CLI_PREAMBLE_DETECT_COUNT, &evalue))
            return RadioCliSetBadValue;
        config->fsk.preamble_detect = (Sx1262FskPreambleDetect)evalue;
    } else if(strcmp(param, "sync") == 0) {
        size_t len;
        if(!radio_cli_parse_hex(args, config->fsk.sync_word, sizeof(config->fsk.sync_word), &len))
            return RadioCliSetBadValue;
        config->fsk.sync_word_len = (uint8_t)len;
    } else if(strcmp(param, "crc") == 0) {
        if(!radio_cli_parse_enum(args, radio_cli_crc_table, RADIO_CLI_CRC_COUNT, &evalue))
            return RadioCliSetBadValue;
        config->fsk.crc = (Sx1262FskCrcType)evalue;
    } else if(strcmp(param, "crc_seed") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->fsk.crc_seed = (uint16_t)uvalue;
    } else if(strcmp(param, "crc_poly") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->fsk.crc_poly = (uint16_t)uvalue;
    } else if(strcmp(param, "whitening") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->fsk.whitening = (uvalue != 0);
    } else if(strcmp(param, "whitening_seed") == 0) {
        if(!radio_cli_parse_u32(args, &uvalue)) return RadioCliSetBadValue;
        config->fsk.whitening_seed = (uint16_t)uvalue;
    } else {
        return RadioCliSetUnknown;
    }

    return RadioCliSetOk;
}

static bool radio_cli_command_set_param(FuriString* args, Sx1262Config* config) {
    FuriString* param = furi_string_alloc();

    if(!args_read_string_and_trim(args, param)) {
        furi_string_free(param);
        return false;
    }

    const char* name = furi_string_get_cstr(param);
    RadioCliSetResult result;

    /* lora and fsk settings share a union, writing the inactive group would
     * silently corrupt the active one */
    RadioCliParamGroup group = radio_cli_param_group(name);
    if(group == RadioCliParamLora && config->modulation != Sx1262ModulationLora) {
        printf("%s is a lora parameter, run `radio set modem lora` first\r\n", name);
        furi_string_free(param);
        return false;
    } else if(group == RadioCliParamFsk && config->modulation != Sx1262ModulationFsk) {
        printf("%s is a fsk parameter, run `radio set modem fsk` first\r\n", name);
        furi_string_free(param);
        return false;
    }

    if(group == RadioCliParamLora) {
        result = radio_cli_set_lora(name, args, config);
    } else if(group == RadioCliParamFsk) {
        result = radio_cli_set_fsk(name, args, config);
    } else {
        result = radio_cli_set_common(name, args, config);
    }

    if(result == RadioCliSetUnknown) {
        printf("Unknown parameter: %s\r\n", name);
    } else if(result == RadioCliSetBadValue) {
        printf("Invalid value for %s\r\n", name);
    }

    furi_string_free(param);
    return result == RadioCliSetOk;
}

void radio_cli_command_set(PipeSide* pipe, RadioService* radio, FuriString* args) {
    UNUSED(pipe);

    if(furi_string_empty(args)) {
        radio_cli_print_set_usage();
        return;
    }

    Sx1262Config config;
    if(radio_service_get_config(radio, &config) != Sx1262StatusOk) {
        printf("Failed to read radio settings\r\n");
        return;
    }

    if(!radio_cli_command_set_param(args, &config)) {
        return;
    }

    Sx1262Status status = radio_service_configure(radio, &config);
    if(status == Sx1262StatusOk) {
        printf("OK\r\n");
    } else if(status == Sx1262StatusInvalidParameter) {
        /* the service checks the board's window before the chip sees anything */
        printf("Failed to apply settings: a value is outside the board's range "
               "(freq %lu..%lu Hz, power %d..%d dBm)\r\n",
               (unsigned long)BOARD_RADIO_FREQ_MIN_HZ,
               (unsigned long)BOARD_RADIO_FREQ_MAX_HZ,
               (int)BOARD_RADIO_POWER_MIN_DBM,
               (int)BOARD_RADIO_POWER_MAX_DBM);
    } else {
        printf("Failed to apply settings: %d\r\n", status);
    }
}

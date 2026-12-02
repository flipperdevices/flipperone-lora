/**
 * @file radio_cli_i.h
 * @brief Private interfaces of the `radio` CLI command modules
 */
#pragma once

#include "radio_cli.h"
#include "radio.h"

#include <furi.h>
#include <cli/args.h>

#define RADIO_CLI_TAG            "RadioCli"
#define RADIO_CLI_MONITOR_QUEUE_LEN (8U)
#define RADIO_CLI_TX_ID_AUTO     (0xFFFFFFFFUL)

typedef struct {
    const char* name;
    int value;
} RadioCliEnumPair;

/** Which modem a `radio set` parameter belongs to */
typedef enum {
    RadioCliParamCommon,
    RadioCliParamLora,
    RadioCliParamFsk,
} RadioCliParamGroup;

/* --- radio_cli_parse.c ---------------------------------------------------- */

bool radio_cli_parse_enum(FuriString* args, const RadioCliEnumPair* table, size_t count, int* value);
bool radio_cli_parse_u32(FuriString* args, uint32_t* value);
bool radio_cli_parse_i32(FuriString* args, int32_t* value);
bool radio_cli_parse_hex(FuriString* args, uint8_t* bytes, size_t max_len, size_t* out_len);
void radio_cli_print_hex(const uint8_t* data, size_t len);

/** GFSK enum value names, shared with the `set` command */
extern const RadioCliEnumPair radio_cli_shaping_table[];
extern const RadioCliEnumPair radio_cli_preamble_detect_table[];
extern const RadioCliEnumPair radio_cli_crc_table[];

#define RADIO_CLI_SHAPING_COUNT         (5U)
#define RADIO_CLI_PREAMBLE_DETECT_COUNT (5U)
#define RADIO_CLI_CRC_COUNT             (5U)

/* --- radio_cli_set.c ------------------------------------------------------ */

/** Print the one-column parameter reference */
void radio_cli_print_set_usage(void);

/** Apply the `radio set` command */
void radio_cli_command_set(PipeSide* pipe, RadioService* radio, FuriString* args);

/* --- radio_cli_fhss.c ----------------------------------------------------- */

/** Apply the `radio fhss` command */
void radio_cli_command_fhss(PipeSide* pipe, RadioService* radio, FuriString* args);

/* --- radio_cli_frontend.c ------------------------------------------------- */

/** Apply the `radio frontend` command: receive front-end, LNA and filters */
void radio_cli_command_frontend(PipeSide* pipe, RadioService* radio, FuriString* args);

/* --- radio_cli.c ---------------------------------------------------------- */

void radio_cli_print_usage(void);

#ifdef __cplusplus
}
#endif

/**
 * @file radio_proto.h
 * @brief Radio configuration <-> protobuf conversion and wire encoding
 *
 * The radio configuration persisted in DeviceSettings.radio in /settings.conf
 * reuses the RadioConfig protobuf message from protobuf/radio_modem.proto.
 * Keeping the conversion here lets both the RPC service and the settings store
 * share one mapping and one validation contract.
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include <radio_modem.pb.h>
#include <sx1262/sx1262.h>

#ifdef __cplusplus
extern "C" {
#endif

void radio_proto_config_from(const flipperone_radio_modem_RadioConfig* src, Sx1262Config* dst);
void radio_proto_config_to(const Sx1262Config* src, flipperone_radio_modem_RadioConfig* dst);

/**
 * Encode a radio configuration as protobuf bytes.
 * Returns false when the message does not fit in max_len.
 */
bool radio_proto_encode_config(
    const Sx1262Config* config,
    uint8_t* data,
    size_t max_len,
    size_t* out_len);

/**
 * Decode protobuf bytes produced by radio_proto_encode_config().
 * Returns false on malformed input or a missing modem configuration.
 */
bool radio_proto_decode_config(
    const uint8_t* data,
    size_t len,
    Sx1262Config* config);

#ifdef __cplusplus
}
#endif

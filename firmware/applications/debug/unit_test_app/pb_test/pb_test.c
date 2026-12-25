#include "../test_assert.h"

#include <radio_modem.pb.h>
#include <pb_encode.h>
#include <pb_decode.h>

#include <rpc_framing.h>

typedef struct {
    uint8_t data[RPC_FRAMING_MAX_PAYLOAD];
    size_t len;
    int count;
} PbSink;

static void pb_framing_sink_callback(const uint8_t* payload, size_t len, void* context) {
    PbSink* sink = context;
    memcpy(sink->data, payload, len);
    sink->len = len;
    sink->count++;
}

MU_TEST(test_ping_roundtrip) {
    flipperone_radio_modem_Frame frame = flipperone_radio_modem_Frame_init_default;
    frame.which_frame = flipperone_radio_modem_Frame_request_tag;
    frame.frame.request.id = 0x12345678;
    frame.frame.request.which_request = flipperone_radio_modem_Request_ping_tag;
    frame.frame.request.request.ping.payload.size = 5;
    memcpy(frame.frame.request.request.ping.payload.bytes, "hello", 5);

    uint8_t buffer[128];
    pb_ostream_t ostream = pb_ostream_from_buffer(buffer, sizeof(buffer));
    ASSERT_TRUE(pb_encode(&ostream, flipperone_radio_modem_Frame_fields, &frame));

    flipperone_radio_modem_Frame decoded = flipperone_radio_modem_Frame_init_default;
    pb_istream_t istream = pb_istream_from_buffer(buffer, ostream.bytes_written);
    ASSERT_TRUE(pb_decode(&istream, flipperone_radio_modem_Frame_fields, &decoded));

    ASSERT_EQ_INT(decoded.which_frame, flipperone_radio_modem_Frame_request_tag);
    ASSERT_EQ_INT(decoded.frame.request.id, 0x12345678);
    ASSERT_EQ_INT(decoded.frame.request.which_request, flipperone_radio_modem_Request_ping_tag);
    ASSERT_EQ_INT(decoded.frame.request.request.ping.payload.size, 5);
    ASSERT_EQ_MEM(decoded.frame.request.request.ping.payload.bytes, "hello", 5);
}

MU_TEST(test_radio_config_roundtrip) {
    flipperone_radio_modem_Frame frame = flipperone_radio_modem_Frame_init_default;
    frame.which_frame = flipperone_radio_modem_Frame_request_tag;
    frame.frame.request.id = 1;
    frame.frame.request.which_request = flipperone_radio_modem_Request_set_radio_config_tag;

    flipperone_radio_modem_RadioConfig* config = &frame.frame.request.request.set_radio_config.config;
    frame.frame.request.request.set_radio_config.has_config = true;
    config->modulation = flipperone_radio_modem_Modulation_MODULATION_FSK;
    config->frequency = 433920000UL;
    config->tx_power = -5;
    config->tx_ramp = flipperone_radio_modem_PaRamp_PA_RAMP_200US;
    config->rx_boosted_gain = true;
    config->preamble_length = 32;
    config->fixed_length = true;
    config->payload_length = 64;

    config->which_modem_config = flipperone_radio_modem_RadioConfig_fsk_tag;
    flipperone_radio_modem_FskConfig* fsk = &config->modem_config.fsk;
    fsk->bit_rate = 19200;
    fsk->frequency_deviation = 4800;
    fsk->rx_bandwidth = 29300;
    fsk->shaping = flipperone_radio_modem_FskShaping_FSK_SHAPING_BT_0_5;
    fsk->preamble_detect = flipperone_radio_modem_FskPreambleDetect_FSK_PREAMBLE_DETECT_16;
    fsk->sync_word.size = 4;
    memcpy(fsk->sync_word.bytes, "\x93\x0B\x51\xDE", 4);
    fsk->crc = flipperone_radio_modem_FskCrcType_FSK_CRC_2_BYTE;
    fsk->crc_seed = 0x1234;
    fsk->crc_poly = 0x1021;
    fsk->whitening = true;
    fsk->whitening_seed = 0x01FF;

    uint8_t buffer[256];
    pb_ostream_t ostream = pb_ostream_from_buffer(buffer, sizeof(buffer));
    ASSERT_TRUE(pb_encode(&ostream, flipperone_radio_modem_Frame_fields, &frame));

    flipperone_radio_modem_Frame decoded = flipperone_radio_modem_Frame_init_default;
    pb_istream_t istream = pb_istream_from_buffer(buffer, ostream.bytes_written);
    ASSERT_TRUE(pb_decode(&istream, flipperone_radio_modem_Frame_fields, &decoded));

    const flipperone_radio_modem_RadioConfig* out = &decoded.frame.request.request.set_radio_config.config;
    ASSERT_EQ_INT(out->modulation, flipperone_radio_modem_Modulation_MODULATION_FSK);
    ASSERT_EQ_INT(out->frequency, 433920000UL);
    ASSERT_EQ_INT(out->tx_power, -5);
    ASSERT_EQ_INT(out->preamble_length, 32);
    ASSERT_TRUE(out->fixed_length);
    ASSERT_EQ_INT(out->payload_length, 64);
    ASSERT_EQ_INT(out->which_modem_config, flipperone_radio_modem_RadioConfig_fsk_tag);
    ASSERT_EQ_INT(out->modem_config.fsk.bit_rate, 19200);
    ASSERT_EQ_INT(out->modem_config.fsk.frequency_deviation, 4800);
    ASSERT_EQ_INT(out->modem_config.fsk.rx_bandwidth, 29300);
    ASSERT_EQ_INT(out->modem_config.fsk.sync_word.size, 4);
    ASSERT_EQ_MEM(out->modem_config.fsk.sync_word.bytes, "\x93\x0B\x51\xDE", 4);
    ASSERT_EQ_INT(out->modem_config.fsk.preamble_detect,
                  flipperone_radio_modem_FskPreambleDetect_FSK_PREAMBLE_DETECT_16);
    ASSERT_EQ_INT(out->modem_config.fsk.crc_seed, 0x1234);
    ASSERT_EQ_INT(out->modem_config.fsk.whitening_seed, 0x01FF);
}

MU_TEST(test_rx_packet_event_roundtrip) {
    flipperone_radio_modem_Frame frame = flipperone_radio_modem_Frame_init_default;
    frame.which_frame = flipperone_radio_modem_Frame_event_tag;
    frame.frame.event.which_event = flipperone_radio_modem_Event_rx_packet_tag;

    flipperone_radio_modem_RxPacket* rx = &frame.frame.event.event.rx_packet;
    rx->data.size = 255;
    for(size_t i = 0; i < 255; i++) {
        rx->data.bytes[i] = (uint8_t)i;
    }
    rx->rssi = -90.5f;
    rx->snr = 7.25f;
    rx->frequency_error = -1234;
    rx->timestamp = 0x01020304;
    rx->crc_ok = true;
    rx->sequence = 77;

    uint8_t buffer[RPC_FRAMING_MAX_PAYLOAD];
    pb_ostream_t ostream = pb_ostream_from_buffer(buffer, sizeof(buffer));
    ASSERT_TRUE(pb_encode(&ostream, flipperone_radio_modem_Frame_fields, &frame));

    flipperone_radio_modem_Frame decoded = flipperone_radio_modem_Frame_init_default;
    pb_istream_t istream = pb_istream_from_buffer(buffer, ostream.bytes_written);
    ASSERT_TRUE(pb_decode(&istream, flipperone_radio_modem_Frame_fields, &decoded));

    const flipperone_radio_modem_RxPacket* out = &decoded.frame.event.event.rx_packet;
    ASSERT_EQ_INT(out->data.size, 255);
    ASSERT_EQ_MEM(out->data.bytes, rx->data.bytes, 255);
    ASSERT_TRUE(out->rssi == -90.5f);
    ASSERT_TRUE(out->snr == 7.25f);
    ASSERT_EQ_INT(out->frequency_error, -1234);
    ASSERT_EQ_INT(out->timestamp, 0x01020304);
    ASSERT_TRUE(out->crc_ok);
    ASSERT_EQ_INT(out->sequence, 77);

    /* maximum sized message must fit a framing payload */
    ASSERT_TRUE(ostream.bytes_written <= RPC_FRAMING_MAX_PAYLOAD);
}

MU_TEST(test_pb_over_framing) {
    /* encode a response, push it through the framing layer byte by byte */
    flipperone_radio_modem_Frame frame = flipperone_radio_modem_Frame_init_default;
    frame.which_frame = flipperone_radio_modem_Frame_response_tag;
    frame.frame.response.id = 42;
    frame.frame.response.status = flipperone_radio_modem_Status_STATUS_OK;
    frame.frame.response.which_response = flipperone_radio_modem_Response_send_tag;
    frame.frame.response.response.send.queue_depth = 3;

    uint8_t payload[64];
    pb_ostream_t ostream = pb_ostream_from_buffer(payload, sizeof(payload));
    ASSERT_TRUE(pb_encode(&ostream, flipperone_radio_modem_Frame_fields, &frame));

    uint8_t encoded[RPC_FRAMING_ENCODED_MAX];
    size_t encoded_len = rpc_framing_encode(payload, ostream.bytes_written, encoded, sizeof(encoded));
    ASSERT_TRUE(encoded_len > 0);

    RpcFramingParser parser;
    rpc_framing_parser_init(&parser);

    PbSink sink = {0};

    for(size_t i = 0; i < encoded_len; i++) {
        rpc_framing_parser_feed(&parser, &encoded[i], 1, pb_framing_sink_callback, &sink);
    }

    ASSERT_EQ_INT(sink.count, 1);
    ASSERT_EQ_INT(parser.errors, 0);

    flipperone_radio_modem_Frame decoded = flipperone_radio_modem_Frame_init_default;
    pb_istream_t istream = pb_istream_from_buffer(sink.data, sink.len);
    ASSERT_TRUE(pb_decode(&istream, flipperone_radio_modem_Frame_fields, &decoded));
    ASSERT_EQ_INT(decoded.frame.response.id, 42);
    ASSERT_EQ_INT(decoded.frame.response.response.send.queue_depth, 3);
}

MU_TEST(test_device_info_roundtrip) {
    flipperone_radio_modem_Frame frame = flipperone_radio_modem_Frame_init_default;
    frame.which_frame = flipperone_radio_modem_Frame_response_tag;
    frame.frame.response.which_response = flipperone_radio_modem_Response_device_info_tag;
    flipperone_radio_modem_DeviceInfo* info = &frame.frame.response.response.device_info;
    info->protocol_version = 2;
    info->target = 170;
    info->max_payload = 255;
    info->freq_min_hz = 150000000UL;
    info->freq_max_hz = 960000000UL;
    /* sint32 on purpose: the bottom of the window is negative */
    info->power_min_dbm = -9;
    info->power_max_dbm = 22;

    uint8_t buffer[192];
    pb_ostream_t ostream = pb_ostream_from_buffer(buffer, sizeof(buffer));
    ASSERT_TRUE(pb_encode(&ostream, flipperone_radio_modem_Frame_fields, &frame));

    flipperone_radio_modem_Frame decoded = flipperone_radio_modem_Frame_init_default;
    pb_istream_t istream = pb_istream_from_buffer(buffer, ostream.bytes_written);
    ASSERT_TRUE(pb_decode(&istream, flipperone_radio_modem_Frame_fields, &decoded));

    const flipperone_radio_modem_DeviceInfo* back = &decoded.frame.response.response.device_info;
    ASSERT_EQ_INT(decoded.frame.response.which_response, flipperone_radio_modem_Response_device_info_tag);
    ASSERT_EQ_INT(back->protocol_version, 2);
    ASSERT_EQ_INT(back->target, 170);
    ASSERT_EQ_INT(back->max_payload, 255);
    ASSERT_EQ_INT(back->freq_min_hz, 150000000UL);
    ASSERT_EQ_INT(back->freq_max_hz, 960000000UL);
    ASSERT_EQ_INT(back->power_min_dbm, -9);
    ASSERT_EQ_INT(back->power_max_dbm, 22);
}

MU_TEST_SUITE(pb_suite) {
    MU_RUN_TEST(test_ping_roundtrip);
    MU_RUN_TEST(test_radio_config_roundtrip);
    MU_RUN_TEST(test_rx_packet_event_roundtrip);
    MU_RUN_TEST(test_pb_over_framing);
    MU_RUN_TEST(test_device_info_roundtrip);
}

int run_pb_test(void) {
    MU_RUN_SUITE(pb_suite);
    return MU_EXIT_CODE;
}

/**
 * @file fhss_test.c
 * @brief Hop sequence tests: structure, determinism, channel grid
 */
#include "../test_assert.h"

#include <fhss/fhss.h>

static void make_config(FhssConfig* config, uint8_t channels) {
    fhss_config_defaults(config);
    config->enabled = true;
    config->freq_min = 868000000UL;
    config->freq_max = 869400000UL;
    config->channels = channels;
    config->seed = 0xE1A5;
    config->hop_packets = 1;
}

MU_TEST(test_defaults_and_validation) {
    FhssConfig config;
    fhss_config_defaults(&config);

    ASSERT_TRUE(!config.enabled);
    ASSERT_TRUE(fhss_config_validate(&config));

    ASSERT_EQ_INT(fhss_sync_channel(8), 4);
    ASSERT_EQ_INT(fhss_sync_channel(13), 6);
    ASSERT_EQ_INT(fhss_sequence_length(8), 8);
    ASSERT_EQ_INT(fhss_sequence_length(13), 13);
    ASSERT_EQ_INT(fhss_sequence_length(64), 64);

    FhssConfig bad = config;
    bad.channels = 1;
    ASSERT_TRUE(!fhss_config_validate(&bad));

    bad = config;
    bad.channels = 65;
    ASSERT_TRUE(!fhss_config_validate(&bad));

    bad = config;
    bad.freq_max = bad.freq_min;
    ASSERT_TRUE(!fhss_config_validate(&bad));

    /* 8 channels over 4 kHz is 571 Hz spacing, below the 5 kHz floor */
    bad = config;
    bad.freq_max = bad.freq_min + 4000;
    ASSERT_TRUE(!fhss_config_validate(&bad));

    bad = config;
    bad.freq_min = 100000000UL;
    ASSERT_TRUE(!fhss_config_validate(&bad));

    bad = config;
    bad.hop_packets = 0;
    ASSERT_TRUE(!fhss_config_validate(&bad));

    bad = config;
    bad.hop_packets = 1;
    ASSERT_TRUE(fhss_config_validate(&bad));

    bad = config;
    bad.hop_packets = FHSS_HOP_PACKETS_MAX;
    ASSERT_TRUE(fhss_config_validate(&bad));
}

MU_TEST(test_sequence_structure) {
    static uint8_t sequence[FHSS_SEQUENCE_LEN];
    FhssConfig config;

    for(uint8_t channels = FHSS_CHANNELS_MIN; channels <= 16; channels++) {
        make_config(&config, channels);
        /* keep the grid legal for large channel counts */
        config.freq_max = config.freq_min + (uint32_t)(channels - 1) * 200000UL;

        uint16_t length = fhss_sequence_build(&config, sequence, sizeof(sequence));
        ASSERT_EQ_INT(length, fhss_sequence_length(channels));
        ASSERT_EQ_INT(length % channels, 0);

        for(uint16_t block = 0; block < length; block += channels) {
            /* the sync channel always opens the block */
            ASSERT_EQ_INT(sequence[block], fhss_sync_channel(channels));

            /* and the block contains every channel exactly once */
            uint8_t seen[FHSS_CHANNELS_MAX] = {0};
            for(uint8_t slot = 0; slot < channels; slot++) {
                uint8_t channel = sequence[block + slot];
                ASSERT_TRUE(channel < channels);
                ASSERT_EQ_INT(seen[channel], 0);
                seen[channel] = 1;
            }
        }
    }
}

MU_TEST(test_sequence_deterministic) {
    static uint8_t first[FHSS_SEQUENCE_LEN];
    static uint8_t second[FHSS_SEQUENCE_LEN];
    static uint8_t other[FHSS_SEQUENCE_LEN];
    FhssConfig config;
    make_config(&config, 8);

    uint16_t length = fhss_sequence_build(&config, first, sizeof(first));
    ASSERT_TRUE(length > 0);
    ASSERT_EQ_INT(fhss_sequence_build(&config, second, sizeof(second)), length);
    ASSERT_EQ_MEM(first, second, length);

    /* a different seed has to produce a different order */
    config.seed = 0x12345678;
    ASSERT_EQ_INT(fhss_sequence_build(&config, other, sizeof(other)), length);
    ASSERT_TRUE(memcmp(first, other, length) != 0);

    /* seed 0 is a valid seed, not a degenerate sequence */
    config.seed = 0;
    ASSERT_EQ_INT(fhss_sequence_build(&config, other, sizeof(other)), length);
    ASSERT_TRUE(memcmp(first, other, length) != 0);
}

MU_TEST(test_channel_frequency) {
    FhssConfig config;
    make_config(&config, 8);

    ASSERT_EQ_INT(fhss_channel_frequency(&config, 0), 868000000UL);
    ASSERT_EQ_INT(fhss_channel_frequency(&config, 7), 869400000UL);
    ASSERT_EQ_INT(fhss_channel_frequency(&config, 1), 868200000UL);
    ASSERT_EQ_INT(fhss_channel_frequency(&config, 4), 868800000UL);

    /* a channel index past the grid clamps instead of running past freq_max */
    ASSERT_EQ_INT(fhss_channel_frequency(&config, 200), 869400000UL);

    /* monotonic over the whole grid */
    uint32_t previous = 0;
    for(uint8_t channel = 0; channel < config.channels; channel++) {
        uint32_t frequency = fhss_channel_frequency(&config, channel);
        ASSERT_TRUE(frequency > previous);
        previous = frequency;
    }

    /* 13 channels over 1.4 MHz: 116.6 kHz spacing */
    config.channels = 13;
    ASSERT_EQ_INT(fhss_channel_frequency(&config, 0), 868000000UL);
    ASSERT_EQ_INT(fhss_channel_frequency(&config, 12), 869400000UL);
}

MU_TEST(test_sequence_capacity) {
    static uint8_t tiny[4];
    FhssConfig config;
    make_config(&config, 8);

    /* a buffer that cannot hold a block is refused rather than truncated */
    ASSERT_EQ_INT(fhss_sequence_build(&config, tiny, sizeof(tiny)), 0);

    /* an invalid configuration produces no sequence at all */
    config.channels = 1;
    static uint8_t sequence[FHSS_SEQUENCE_LEN];
    ASSERT_EQ_INT(fhss_sequence_build(&config, sequence, sizeof(sequence)), 0);
}

MU_TEST_SUITE(fhss_suite) {
    MU_RUN_TEST(test_defaults_and_validation);
    MU_RUN_TEST(test_sequence_structure);
    MU_RUN_TEST(test_sequence_deterministic);
    MU_RUN_TEST(test_channel_frequency);
    MU_RUN_TEST(test_sequence_capacity);
}

int run_fhss_test(void) {
    MU_RUN_SUITE(fhss_suite);
    return MU_EXIT_CODE;
}

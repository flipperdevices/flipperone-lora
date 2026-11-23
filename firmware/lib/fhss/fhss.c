/**
 * @file fhss.c
 * @brief Frequency hopping sequence generation
 */
#include "fhss.h"

#include <string.h>

/** xorshift32: deterministic, cheap and identical on every host, which is what
 *  a sequence both link ends have to reproduce needs */
static uint32_t fhss_rng_next(uint32_t* state) {
    uint32_t value = *state;
    value ^= value << 13;
    value ^= value >> 17;
    value ^= value << 5;
    *state = value;
    return value;
}

/** Value in [0, limit) */
static uint32_t fhss_rng_below(uint32_t* state, uint32_t limit) {
    return fhss_rng_next(state) % limit;
}

void fhss_config_defaults(FhssConfig* config) {
    if(config == NULL) {
        return;
    }

    config->enabled = false;
    config->freq_min = 868000000UL;
    config->freq_max = 869400000UL;
    config->channels = 8;
    config->seed = FHSS_SEED_FALLBACK;
    config->hop_packets = 1;
}

bool fhss_config_validate(const FhssConfig* config) {
    if(config == NULL) {
        return false;
    }
    if(config->channels < FHSS_CHANNELS_MIN || config->channels > FHSS_CHANNELS_MAX) {
        return false;
    }
    if(config->freq_min < FHSS_FREQ_MIN_HZ || config->freq_max > FHSS_FREQ_MAX_HZ) {
        return false;
    }
    if(config->freq_max <= config->freq_min) {
        return false;
    }
    uint32_t spacing = (config->freq_max - config->freq_min) / (uint32_t)(config->channels - 1);
    if(spacing < FHSS_MIN_SPACING_HZ) {
        return false;
    }
    if(config->hop_packets < FHSS_HOP_PACKETS_MIN || config->hop_packets > FHSS_HOP_PACKETS_MAX) {
        return false;
    }
    return true;
}

uint8_t fhss_sync_channel(uint8_t channels) {
    return (uint8_t)(channels / 2);
}

uint16_t fhss_sequence_length(uint8_t channels) {
    if(channels < FHSS_CHANNELS_MIN || channels > FHSS_CHANNELS_MAX) {
        return 0;
    }
    return channels;
}

uint32_t fhss_channel_frequency(const FhssConfig* config, uint8_t channel) {
    if(config == NULL || config->channels < FHSS_CHANNELS_MIN) {
        return 0;
    }
    if(channel >= config->channels) {
        channel = (uint8_t)(config->channels - 1);
    }

    uint64_t span = (uint64_t)(config->freq_max - config->freq_min);
    return config->freq_min + (uint32_t)(span * channel / (uint32_t)(config->channels - 1));
}

uint16_t fhss_sequence_build(const FhssConfig* config, uint8_t* sequence, size_t capacity) {
    if(sequence == NULL || !fhss_config_validate(config)) {
        return 0;
    }

    const uint8_t channels = config->channels;
    const uint8_t sync = fhss_sync_channel(channels);
    const uint16_t length = fhss_sequence_length(channels);
    if(length == 0 || length > capacity) {
        return 0;
    }

    /* Start from an ordered block: the sync channel takes slot 0 of every block
     * and slot `sync` carries channel 0, so the block is still a permutation of
     * all channels. */
    for(uint16_t i = 0; i < length; i++) {
        uint8_t slot = (uint8_t)(i % channels);
        if(slot == 0) {
            sequence[i] = sync;
        } else if(slot == sync) {
            sequence[i] = 0;
        } else {
            sequence[i] = slot;
        }
    }

    /* Shuffle the non sync slots of each block: a permutation per block keeps
     * channel occupancy even, which is the whole point of a hopping grid. */
    uint32_t state = (config->seed != 0) ? config->seed : FHSS_SEED_FALLBACK;
    for(uint16_t i = 0; i < length; i++) {
        if((i % channels) == 0) {
            continue;
        }

        uint16_t block = (uint16_t)(i - (i % channels));
        uint8_t other = (uint8_t)(1 + fhss_rng_below(&state, (uint32_t)(channels - 1)));

        uint8_t swap = sequence[i];
        sequence[i] = sequence[block + other];
        sequence[block + other] = swap;
    }

    return length;
}

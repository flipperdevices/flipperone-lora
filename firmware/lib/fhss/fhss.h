/**
 * @file fhss.h
 * @brief Frequency hopping sequence: channel grid, seed driven hop order
 *
 * Pure logic, no hardware and no furi dependency, so the sequence can be unit
 * tested. The algorithm follows ExpressLRS (src/lib/FHSS/FHSS.cpp): the
 * sequence is a list of blocks of `channels` entries, the first entry of every
 * block is the sync channel, the rest of the block is a seeded permutation of
 * the remaining channels. Both ends derive the same sequence from the seed, so
 * nothing has to be transferred over the air.
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Generated sequence length, always a whole number of blocks */
#define FHSS_SEQUENCE_LEN (256U)

#define FHSS_CHANNELS_MIN       (2U)
#define FHSS_CHANNELS_MAX       (64U)
#define FHSS_FREQ_MIN_HZ        (150000000UL)
#define FHSS_FREQ_MAX_HZ        (960000000UL)
#define FHSS_MIN_SPACING_HZ     (5000UL)
#define FHSS_HOP_PACKETS_MIN    (1U)
#define FHSS_HOP_PACKETS_MAX    (255U)

/** Sequence seed used when the configuration asks for 0 (xorshift needs a
 *  non-zero state) */
#define FHSS_SEED_FALLBACK (0x1E5F00D5UL)

typedef struct {
    bool enabled;
    uint32_t freq_min; /**< Hz, frequency of channel 0 */
    uint32_t freq_max; /**< Hz, frequency of channel channels - 1 */
    uint8_t channels; /**< 2..64, evenly spaced over [freq_min, freq_max] */
    uint32_t seed; /**< sequence seed, 0 selects FHSS_SEED_FALLBACK */
    uint8_t hop_packets; /**< 1..255, packets sent on one channel before hopping */
} FhssConfig;

/** Channels 8, 868.0..869.4 MHz, hop after every packet, hopping off */
void fhss_config_defaults(FhssConfig* config);

/** Range and spacing check, returns false on a configuration that cannot work */
bool fhss_config_validate(const FhssConfig* config);

/** Channel index reserved for the sync slot, channels / 2 (ELRS convention) */
uint8_t fhss_sync_channel(uint8_t channels);

/** Entries the sequence will hold: one permutation of the grid.
 *
 *  One block only, so a channel identifies its position in the sequence
 *  uniquely. That is what lets a receiver follow the hops without a sync
 *  payload: hearing a channel tells it exactly which hop the transmitter is on.
 *  A longer, non-repeating sequence needs the hop index to travel over the air
 *  (the ExpressLRS sync packet), which a transparent bridge cannot send.
 */
uint16_t fhss_sequence_length(uint8_t channels);

/** Frequency of a channel index, evenly spaced over [freq_min, freq_max] */
uint32_t fhss_channel_frequency(const FhssConfig* config, uint8_t channel);

/**
 * Build the hop sequence.
 * @param sequence  output buffer of at least FHSS_SEQUENCE_LEN bytes
 * @param capacity  size of the output buffer
 * @return number of entries written, 0 on an invalid configuration
 */
uint16_t fhss_sequence_build(const FhssConfig* config, uint8_t* sequence, size_t capacity);

#ifdef __cplusplus
}
#endif

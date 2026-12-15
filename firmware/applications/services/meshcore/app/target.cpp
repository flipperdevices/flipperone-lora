#include "target.h"

#include <Arduino.h>

FlipperLoraModuleBoard board;
FlipperLoraModuleWrapper radio_driver(board);

VolatileRTCClock rtc_clock;
SensorManager sensors;

bool radio_init(void) {
    return radio_driver.hwInit();
}

namespace {

class MeshcoreRadioRng : public mesh::RNG {
public:
    void random(uint8_t* dest, size_t sz) override {
        radio_driver.randomBytes(dest, sz);
        for(size_t i = 0; i < sz; i++) {
            dest[i] ^= (uint8_t)(::random(0, 256) & 0xFF);
        }
    }
};

} // namespace

mesh::LocalIdentity radio_new_identity(void) {
    MeshcoreRadioRng rng;
    return mesh::LocalIdentity(&rng);
}

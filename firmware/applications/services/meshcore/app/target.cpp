#include "target.h"

#include <Arduino.h>

FlipperLoraModuleBoard board;

/* RadioLib facade: pins and the physical SX1262 live on core 0; this object
 * graph only reaches it through the mesh IPC radio API. */
static ArduinoHal radio_hal(SPI);
static Module radio_module(&radio_hal, RADIOLIB_NC, RADIOLIB_NC, RADIOLIB_NC);
static CustomSX1262 radio(&radio_module);
CustomSX1262Wrapper radio_driver(radio, board);

VolatileRTCClock rtc_clock;
SensorManager sensors;

bool radio_init(void) {
    return radio.std_init();
}

mesh::LocalIdentity radio_new_identity(void) {
    RadioNoiseListener rng(radio);
    return mesh::LocalIdentity(&rng);
}

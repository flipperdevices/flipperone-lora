#include "target.h"

// Core 0 owns the SX1262, its SPI/control lines and the radio front-end
// (power, LNA, band filters, TX LED). Core 1 has no pin mappings and never
// touches board GPIOs; the radio server drives those lines from the IPC
// radio operations.

void FlipperLoraModuleBoard::begin() {
  startup_reason = BD_STARTUP_NORMAL;
}

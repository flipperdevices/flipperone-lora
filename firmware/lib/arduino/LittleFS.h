/*
 * Arduino LittleFS compatibility object (mesh protocol does
 * `#include <LittleFS.h>` and uses the global `LittleFS` object on RP2040).
 */

#pragma once

#include "FS.h"

class LittleFSClass : public fs::FS {};

extern LittleFSClass LittleFS;

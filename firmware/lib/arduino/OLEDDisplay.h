/*
 * Minimal OLED display type stub for Meshtastic builds without a screen.
 *
 * Meshtastic's graphics/Screen.h includes <OLEDDisplay.h> even when
 * HAS_SCREEN is 0 (it defines a no-op Screen class).  The firmware has no
 * display hardware, so only the geometry enum is needed to compile.
 */
#pragma once

typedef enum {
    GEOMETRY_128_64,
    GEOMETRY_128_32,
    GEOMETRY_64_32,
    GEOMETRY_64_48,
    GEOMETRY_128_128,
} OLEDDISPLAY_GEOMETRY;

#define FONT_HEIGHT_SMALL 10
#define FONT_HEIGHT_MEDIUM 16
#define FONT_HEIGHT_LARGE 24

class OLEDDisplay;


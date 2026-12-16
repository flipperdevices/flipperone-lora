/*
 * RTClib stub for the mesh protocol compatibility layer.
 *
 * Arduino protocol firmware such as MyMesh.h includes <RTClib.h> unconditionally, but no RTC is
 * wired to this device: the wrapper uses VolatileRTCClock (millis-based) and
 * AutoDiscoverRTCClock is not compiled. The stub only has to satisfy the
 * include.
 */

#pragma once

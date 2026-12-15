/*
 * RTClib stub for the MeshCore compatibility layer.
 *
 * MeshCore's MyMesh.h includes <RTClib.h> unconditionally, but no RTC is
 * wired to this device: the wrapper uses VolatileRTCClock (millis-based) and
 * AutoDiscoverRTCClock is not compiled. The stub only has to satisfy the
 * include.
 */

#pragma once

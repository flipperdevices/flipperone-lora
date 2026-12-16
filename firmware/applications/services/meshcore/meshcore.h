/**
 * @file meshcore.h
 * @brief MeshCore protocol module for the mesh backend
 */
#pragma once

#include <mesh_backend/mesh_backend.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Protocol descriptor registered with mesh_backend */
extern const MeshBackendApp meshcore_service_app;

#ifdef __cplusplus
}
#endif

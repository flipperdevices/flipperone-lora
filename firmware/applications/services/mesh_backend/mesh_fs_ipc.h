/**
 * @file mesh_fs_ipc.h
 * @brief Client side of the mesh filesystem IPC (core 1 -> core 0)
 *
 * The littlefs driver and the flash live on core 0.  The fs::File shim calls
 * these wrappers on core 1; each one is a single synchronous mesh IPC
 * request executed by the core 0 service thread.
 */
#pragma once

#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

#define MESH_FS_IPC_DATA_MAX MESH_IPC_DATA_MAX
#define MESH_FS_IPC_PATH_MAX MESH_IPC_PATH_MAX

int32_t mesh_fs_ipc_simple(uint32_t op, int32_t arg0, int32_t arg1);
int32_t mesh_fs_ipc_path(uint32_t op, const char* path);
int32_t mesh_fs_ipc_rename(const char* from, const char* to);
int32_t mesh_fs_ipc_write_op(uint32_t op, int32_t arg0, const void* buf, uint32_t len);
int32_t mesh_fs_ipc_read_op(uint32_t op, int32_t arg0, int32_t arg1, void* buf, uint32_t rmax);
int32_t mesh_fs_ipc_open(const char* path, int32_t mode_char, uint32_t* state, char* name, uint32_t name_max);
int32_t mesh_fs_ipc_info(uint32_t* total, uint32_t* used);
uint32_t mesh_fs_ipc_resp_len(void);

#ifdef __cplusplus
}
#endif

/**
 * @file littlefs_port.h
 * @brief littlefs block device on the internal RP2350 flash region
 *
 * The MeshCore filesystem lives in a dedicated flash window (see
 * MESHCORE_FS_FLASH_OFFSET / MESHCORE_FS_FLASH_SIZE in board_config.h),
 * separate from the firmware image and the pico-kvstore bank at the end of
 * flash.  The driver runs on core 0 only; core 1 accesses files through the
 * MeshCore filesystem IPC.
 */
#pragma once

#ifndef LFS_CRC
#define LFS_CRC(c, b, s) lfs_crc32_cb(c, b, s)
#ifdef __cplusplus
extern "C" {
#endif
unsigned int lfs_crc32_cb(unsigned int crc, const void* buffer, unsigned int size);
#ifdef __cplusplus
}
#endif
#endif

#include <board_config.h>
#include <lfs.h>

#ifdef __cplusplus
extern "C" {
#endif

/** littlefs block/erase sector size */
#define MESH_LFS_BLOCK_SIZE 4096u
#define MESH_LFS_READ_SIZE  256u
#define MESH_LFS_PROG_SIZE  256u
#define MESH_LFS_CACHE_SIZE 512u
#define MESH_LFS_LOOKAHEAD  256u
#define MESH_LFS_BLOCK_COUNT (MESHCORE_FS_FLASH_SIZE / MESH_LFS_BLOCK_SIZE)

/** Mount (formatting first if requested); returns true when mounted */
bool mesh_lfs_begin(bool format_on_fail);

/** Mount without formatting; returns 0 on success */
int mesh_lfs_mount(void);

/** Format the filesystem window (leaves it unmounted) */
int mesh_lfs_format(void);

/** True while the filesystem is mounted */
bool mesh_lfs_mounted(void);

/** The mounted littlefs instance */
lfs_t* mesh_lfs_instance(void);

#ifdef __cplusplus
}
#endif

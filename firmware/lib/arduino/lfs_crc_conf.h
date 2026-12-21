/* Injected into lib/littlefs/lfs.c via -include (see CMakeLists): supplies
 * the CRC32 callback for littlefs (LFS_CRC), backed by littlefs_port.c. */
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

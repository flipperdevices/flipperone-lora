#include "littlefs_port.h"

#include <board_config.h>
#include <hardware/flash.h>
#include <hardware/regs/addressmap.h>
#include <pico/flash.h>
#include <pico/types.h>
#include <string.h>

static lfs_t mesh_lfs;
static bool mesh_lfs_is_mounted;
static uint8_t read_buf[MESH_LFS_CACHE_SIZE];
static uint8_t prog_buf[MESH_LFS_CACHE_SIZE];
static uint8_t lookahead_buf[MESH_LFS_LOOKAHEAD];

_Static_assert(MESH_LFS_BLOCK_SIZE == FLASH_SECTOR_SIZE, "littlefs block must be one erase sector");
_Static_assert(MESH_LFS_BLOCK_SIZE == MESH_LFS_READ_SIZE * 16, "unexpected littlefs layout");
_Static_assert(sizeof(read_buf) >= MESH_LFS_CACHE_SIZE, "read_buffer must be >= cache_size");
_Static_assert(sizeof(prog_buf) >= MESH_LFS_CACHE_SIZE, "prog_buffer must be >= cache_size");
_Static_assert(sizeof(lookahead_buf) == MESH_LFS_LOOKAHEAD, "lookahead_buffer must match lookahead_size");
_Static_assert((MESHCORE_FS_FLASH_OFFSET % FLASH_SECTOR_SIZE) == 0, "filesystem offset must be sector aligned");
_Static_assert((MESHCORE_FS_FLASH_SIZE % FLASH_SECTOR_SIZE) == 0, "filesystem size must be sector aligned");
_Static_assert(MESHCORE_FS_FLASH_OFFSET + MESHCORE_FS_FLASH_SIZE <= PICO_FLASH_SIZE_BYTES,
               "MeshCore filesystem exceeds flash");

typedef enum {
    LfsFlashOpProgram = 0,
    LfsFlashOpErase = 1,
} LfsFlashOpType;

typedef struct {
    LfsFlashOpType type;
    size_t offset;
    const uint8_t* data;
    size_t size;
} LfsFlashOp;

static void lfs_flash_op(void* param) {
    LfsFlashOp* op = param;
    if(op->type == LfsFlashOpErase) {
        flash_range_erase(op->offset, op->size);
    } else {
        flash_range_program(op->offset, op->data, op->size);
    }
}

static int lfs_flash_read(
    const struct lfs_config* c,
    lfs_block_t block,
    lfs_off_t off,
    void* buffer,
    lfs_size_t size) {
    (void)c;
    const uint8_t* source = (const uint8_t*)(XIP_BASE + MESHCORE_FS_FLASH_OFFSET +
                                             (block * MESH_LFS_BLOCK_SIZE) + off);
    memcpy(buffer, source, size);
    return LFS_ERR_OK;
}

static int lfs_flash_prog(
    const struct lfs_config* c,
    lfs_block_t block,
    lfs_off_t off,
    const void* buffer,
    lfs_size_t size) {
    (void)c;
    LfsFlashOp op = {
        .type = LfsFlashOpProgram,
        .offset = MESHCORE_FS_FLASH_OFFSET + (block * MESH_LFS_BLOCK_SIZE) + off,
        .data = buffer,
        .size = size,
    };
    int err = flash_safe_execute(lfs_flash_op, &op, 1000U);
    return (err == PICO_OK) ? LFS_ERR_OK : LFS_ERR_IO;
}

static int lfs_flash_erase(const struct lfs_config* c, lfs_block_t block) {
    (void)c;
    LfsFlashOp op = {
        .type = LfsFlashOpErase,
        .offset = MESHCORE_FS_FLASH_OFFSET + (block * MESH_LFS_BLOCK_SIZE),
        .data = NULL,
        .size = MESH_LFS_BLOCK_SIZE,
    };
    int err = flash_safe_execute(lfs_flash_op, &op, 1000U);
    return (err == PICO_OK) ? LFS_ERR_OK : LFS_ERR_IO;
}

static int lfs_flash_sync(const struct lfs_config* c) {
    (void)c;
    return LFS_ERR_OK;
}

static const struct lfs_config mesh_lfs_cfg = {
    .read = lfs_flash_read,
    .prog = lfs_flash_prog,
    .erase = lfs_flash_erase,
    .sync = lfs_flash_sync,
    .read_size = MESH_LFS_READ_SIZE,
    .prog_size = MESH_LFS_PROG_SIZE,
    .block_size = MESH_LFS_BLOCK_SIZE,
    .block_count = MESH_LFS_BLOCK_COUNT,
    .block_cycles = 500,
    .cache_size = MESH_LFS_CACHE_SIZE,
    .lookahead_size = MESH_LFS_LOOKAHEAD,
    .read_buffer = read_buf,
    .prog_buffer = prog_buf,
    .lookahead_buffer = lookahead_buf,
};

int mesh_lfs_mount(void) {
    if(mesh_lfs_is_mounted) {
        return 0;
    }
    int err = lfs_mount(&mesh_lfs, &mesh_lfs_cfg);
    if(err == 0) {
        mesh_lfs_is_mounted = true;
    }
    return err;
}

int mesh_lfs_format(void) {
    if(mesh_lfs_is_mounted) {
        lfs_unmount(&mesh_lfs);
        mesh_lfs_is_mounted = false;
    }
    return lfs_format(&mesh_lfs, &mesh_lfs_cfg);
}

bool mesh_lfs_begin(bool format_on_fail) {
    if(mesh_lfs_mount() == 0) {
        return true;
    }
    if(!format_on_fail) {
        return false;
    }
    if(mesh_lfs_format() != 0) {
        return false;
    }
    return mesh_lfs_mount() == 0;
}

bool mesh_lfs_mounted(void) {
    return mesh_lfs_is_mounted;
}

lfs_t* mesh_lfs_instance(void) {
    return &mesh_lfs;
}

unsigned int lfs_crc32_cb(unsigned int crc, const void* buffer, unsigned int size) {
    const uint8_t* p = (const uint8_t*)buffer;
    while(size--) {
        crc ^= *p++;
        for(int k = 0; k < 8; k++) {
            crc = (crc >> 1) ^ (0xEDB88320u & (-(int32_t)(crc & 1u)));
        }
    }
    return crc;
}

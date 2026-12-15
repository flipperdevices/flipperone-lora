/**
 * @file meshcore_fs_server.cpp
 * @brief Core 0 side of the MeshCore filesystem IPC (littlefs owner)
 *
 * Only this thread touches littlefs and the flash window reserved for the
 * companion.  Core 1 asks for file operations through the MeshCore mailbox;
 * the open-file table below mirrors the handles core 1 holds in its fs::File
 * objects.
 */
#include "meshcore_ipc.h"

#include <LittleFS.h>
#include <littlefs_port.h>

#include <string.h>
#include <utility>

#define MESHCORE_FS_MAX_FILES 12U

static fs::File meshcore_fs_files[MESHCORE_FS_MAX_FILES];

static int32_t meshcore_fs_slot(void) {
    for(uint32_t i = 0; i < MESHCORE_FS_MAX_FILES; i++) {
        if(!meshcore_fs_files[i]) {
            return (int32_t)i;
        }
    }
    return -1;
}

static bool meshcore_fs_valid(int32_t handle) {
    return (handle >= 0) && ((uint32_t)handle < MESHCORE_FS_MAX_FILES) &&
           (bool)meshcore_fs_files[handle];
}

static void meshcore_fs_pack_opened(uint8_t* rbuf, uint32_t* rlen, const fs::File& file) {
    rbuf[0] = file.isDirectory() ? MESHCORE_FS_STATE_DIR : MESHCORE_FS_STATE_FILE;
    const char* name = file.name();
    if(name == NULL) {
        name = "";
    }
    size_t n = strlen(name);
    if(n > MESHCORE_IPC_DATA_MAX - 2U) {
        n = MESHCORE_IPC_DATA_MAX - 2U;
    }
    memcpy(&rbuf[1], name, n);
    rbuf[1U + n] = '\0';
    *rlen = (uint32_t)n + 2U;
}

extern "C" void meshcore_fs_server_init(void) {
    for(uint32_t i = 0; i < MESHCORE_FS_MAX_FILES; i++) {
        if(meshcore_fs_files[i]) {
            meshcore_fs_files[i].close();
        }
    }
}

extern "C" void meshcore_fs_server_reset(void) {
    meshcore_fs_server_init();
}

static bool meshcore_fs_open_filesystem(bool format_on_fail) {
    return mesh_lfs_begin(format_on_fail);
}

extern "C" void meshcore_fs_server_execute(MeshcoreIpcMailbox* mailbox) {
    uint32_t op = (uint32_t)mailbox->arg0;
    int32_t arg0 = mailbox->arg1;
    int32_t arg1 = mailbox->arg2;
    const char* path = mailbox->path;
    const uint8_t* wbuf = mailbox->data;
    uint32_t wlen = mailbox->len;

    int32_t result = -1;
    uint8_t rbuf[MESHCORE_IPC_DATA_MAX];
    uint32_t rlen = 0;

    switch(op) {
    case MeshcoreFsOpBegin:
        result = meshcore_fs_open_filesystem(arg0 != 0) ? 1 : 0;
        break;

    case MeshcoreFsOpFormat:
        (void)mesh_lfs_format();
        result = mesh_lfs_begin(false) ? 0 : -1;
        break;

    case MeshcoreFsOpOpen: {
        if(!mesh_lfs_mounted()) {
            break;
        }
        char mode[2] = {(char)((arg0 != 0) ? arg0 : 'r'), '\0'};
        fs::File file = LittleFS.open(path, mode);
        if(!file) {
            break;
        }
        int32_t slot = meshcore_fs_slot();
        if(slot < 0) {
            break;
        }
        meshcore_fs_pack_opened(rbuf, &rlen, file);
        meshcore_fs_files[slot] = std::move(file);
        result = slot;
        break;
    }

    case MeshcoreFsOpClose:
        if(meshcore_fs_valid(arg0)) {
            meshcore_fs_files[arg0].close();
            result = 0;
        }
        break;

    case MeshcoreFsOpRead: {
        if(!meshcore_fs_valid(arg0)) {
            break;
        }
        uint32_t want = (uint32_t)arg1;
        if(want > MESHCORE_IPC_DATA_MAX) {
            want = MESHCORE_IPC_DATA_MAX;
        }
        int n = meshcore_fs_files[arg0].read(rbuf, want);
        if(n >= 0) {
            rlen = (uint32_t)n;
            result = n;
        }
        break;
    }

    case MeshcoreFsOpWrite:
        if(meshcore_fs_valid(arg0)) {
            result = (int32_t)meshcore_fs_files[arg0].write(wbuf, wlen);
        }
        break;

    case MeshcoreFsOpSeek:
        if(meshcore_fs_valid(arg0)) {
            result = meshcore_fs_files[arg0].seek((uint32_t)arg1) ? 0 : -1;
        }
        break;

    case MeshcoreFsOpTell:
        if(meshcore_fs_valid(arg0)) {
            result = (int32_t)meshcore_fs_files[arg0].position();
        }
        break;

    case MeshcoreFsOpSize:
        if(meshcore_fs_valid(arg0)) {
            result = (int32_t)meshcore_fs_files[arg0].size();
        }
        break;

    case MeshcoreFsOpAvail:
        if(meshcore_fs_valid(arg0)) {
            result = meshcore_fs_files[arg0].available();
        }
        break;

    case MeshcoreFsOpPeek:
        if(meshcore_fs_valid(arg0)) {
            result = meshcore_fs_files[arg0].peek();
        }
        break;

    case MeshcoreFsOpNext: {
        if(!meshcore_fs_valid(arg0)) {
            break;
        }
        fs::File next = meshcore_fs_files[arg0].openNextFile();
        if(!next) {
            break;
        }
        int32_t slot = meshcore_fs_slot();
        if(slot < 0) {
            break;
        }
        meshcore_fs_pack_opened(rbuf, &rlen, next);
        meshcore_fs_files[slot] = std::move(next);
        result = slot;
        break;
    }

    case MeshcoreFsOpExists:
        result = (mesh_lfs_mounted() && LittleFS.exists(path)) ? 1 : 0;
        break;

    case MeshcoreFsOpMkdir:
        result = (mesh_lfs_mounted() && LittleFS.mkdir(path)) ? 0 : -1;
        break;

    case MeshcoreFsOpRemove:
        result = (mesh_lfs_mounted() && LittleFS.remove(path)) ? 0 : -1;
        break;

    case MeshcoreFsOpInfo: {
        FSInfo info;
        if(mesh_lfs_mounted() && LittleFS.info(info)) {
            uint32_t total = (uint32_t)info.totalBytes;
            uint32_t used = (uint32_t)info.usedBytes;
            memcpy(&rbuf[0], &total, 4);
            memcpy(&rbuf[4], &used, 4);
            rlen = 8;
            result = 0;
        }
        break;
    }

    default:
        break;
    }

    mailbox->result = result;
    mailbox->resp_len = rlen;
    if(rlen != 0) {
        if(rlen > MESHCORE_IPC_DATA_MAX) {
            rlen = MESHCORE_IPC_DATA_MAX;
        }
        memcpy(mailbox->data, rbuf, rlen);
        mailbox->resp_len = rlen;
    }
}

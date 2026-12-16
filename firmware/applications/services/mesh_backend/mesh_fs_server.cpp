/**
 * @file mesh_fs_server.cpp
 * @brief Core 0 side of the mesh filesystem IPC (littlefs owner)
 *
 * Only this thread touches littlefs and the flash window reserved for the
 * companion.  Core 1 asks for file operations through the mesh IPC mailbox;
 * the open-file table below mirrors the handles core 1 holds in its fs::File
 * objects.
 *
 * All app paths are rooted at the active MeshBackendApp::fs_root inside the
 * shared littlefs partition: a path "/" from the app maps to the configured
 * root directory (for example "/meshcore"), while NULL or "/" uses the
 * partition root.  Protocol apps therefore cannot see or modify each other's
 * files even though they share one littlefs instance.
 */
#include "mesh_ipc.h"

#include <LittleFS.h>
#include <littlefs_port.h>

#include <string.h>
#include <utility>

#define MESH_FS_MAX_FILES 12U

static fs::File mesh_fs_files[MESH_FS_MAX_FILES];
static char mesh_fs_root[MESH_IPC_PATH_MAX]; /* "" = partition root */

static int32_t mesh_fs_slot(void) {
    for(uint32_t i = 0; i < MESH_FS_MAX_FILES; i++) {
        if(!mesh_fs_files[i]) {
            return (int32_t)i;
        }
    }
    return -1;
}

static bool mesh_fs_valid(int32_t handle) {
    return (handle >= 0) && ((uint32_t)handle < MESH_FS_MAX_FILES) &&
           (bool)mesh_fs_files[handle];
}

static void mesh_fs_pack_opened(uint8_t* rbuf, uint32_t* rlen, const fs::File& file) {
    rbuf[0] = file.isDirectory() ? MESH_FS_STATE_DIR : MESH_FS_STATE_FILE;
    const char* name = file.name();
    if(name == NULL) {
        name = "";
    }
    size_t n = strlen(name);
    if(n > MESH_IPC_DATA_MAX - 2U) {
        n = MESH_IPC_DATA_MAX - 2U;
    }
    memcpy(&rbuf[1], name, n);
    rbuf[1U + n] = '\0';
    *rlen = (uint32_t)n + 2U;
}

/* Canonicalize a path inside the shared filesystem: collapse duplicate
 * slashes and ".", reject ".." components, and emit a leading-slash path
 * (or "/" when no components remain). */
static bool mesh_fs_normalize(const char* path, char* out, size_t out_size) {
    if((path == NULL) || (out_size < 2U)) {
        return false;
    }
    size_t n = 0;
    const char* p = path;
    while(*p != '\0') {
        while(*p == '/') {
            p++;
        }
        if(*p == '\0') {
            break;
        }
        const char* start = p;
        while((*p != '\0') && (*p != '/')) {
            p++;
        }
        size_t len = (size_t)(p - start);
        if((len == 1U) && (start[0] == '.')) {
            continue;
        }
        if((len == 2U) && (start[0] == '.') && (start[1] == '.')) {
            return false;
        }
        if(n + 1U + len > out_size - 1U) {
            return false;
        }
        out[n++] = '/';
        memcpy(out + n, start, len);
        n += len;
    }
    if(n == 0U) {
        out[0] = '/';
        out[1] = '\0';
    } else {
        out[n] = '\0';
    }
    return true;
}

/* Configure the directory used as "/" by the next protocol app.  NULL, ""
 * and "/" select the shared partition root. */
extern "C" bool mesh_fs_server_set_root(const char* root) {
    if((root == NULL) || (root[0] == '\0') ||
       ((root[0] == '/') && (root[1] == '\0'))) {
        mesh_fs_root[0] = '\0';
        return true;
    }

    char canonical[MESH_IPC_PATH_MAX];
    if(!mesh_fs_normalize(root, canonical, sizeof(canonical))) {
        return false;
    }
    if((canonical[0] == '/') && (canonical[1] == '\0')) {
        mesh_fs_root[0] = '\0';
        return true;
    }
    size_t len = strlen(canonical);
    if(len >= sizeof(mesh_fs_root)) {
        return false;
    }
    memcpy(mesh_fs_root, canonical, len + 1U);
    return true;
}

/* Map an app-visible path to the shared littlefs path under mesh_fs_root. */
static bool mesh_fs_map_path(const char* path, char* out, size_t out_size) {
    if((path == NULL) || (path[0] == '\0')) {
        return false;
    }

    char canonical[MESH_IPC_PATH_MAX];
    if(!mesh_fs_normalize(path, canonical, sizeof(canonical))) {
        return false;
    }

    const bool app_root = (canonical[0] == '/') && (canonical[1] == '\0');
    if(mesh_fs_root[0] == '\0') {
        if(!app_root) {
            size_t len = strlen(canonical);
            if(len >= out_size) {
                return false;
            }
            memcpy(out, canonical, len + 1U);
            return true;
        }
        if(out_size < 2U) {
            return false;
        }
        out[0] = '/';
        out[1] = '\0';
        return true;
    }

    size_t root_len = strlen(mesh_fs_root);
    if(app_root) {
        if(root_len >= out_size) {
            return false;
        }
        memcpy(out, mesh_fs_root, root_len + 1U);
        return true;
    }

    size_t app_len = strlen(canonical);
    if(root_len + app_len >= out_size) {
        return false;
    }
    memcpy(out, mesh_fs_root, root_len);
    memcpy(out + root_len, canonical, app_len + 1U);
    return true;
}

/* Create every directory component of mesh_fs_root inside the shared lfs. */
static bool mesh_fs_ensure_root(void) {
    if(!mesh_lfs_mounted()) {
        return false;
    }
    if(mesh_fs_root[0] == '\0') {
        return true;
    }

    lfs_t* lfs = mesh_lfs_instance();
    char path[MESH_IPC_PATH_MAX];
    size_t len = strlen(mesh_fs_root);
    for(size_t i = 1U; i <= len; i++) {
        if((mesh_fs_root[i] != '/') && (mesh_fs_root[i] != '\0')) {
            continue;
        }
        memcpy(path, mesh_fs_root, i);
        path[i] = '\0';
        lfs_info info;
        int err = lfs_stat(lfs, path, &info);
        if(err < 0) {
            if(lfs_mkdir(lfs, path) < 0) {
                return false;
            }
        } else if(info.type != LFS_TYPE_DIR) {
            return false;
        }
    }
    return true;
}

static bool mesh_fs_mounted_with_root(void) {
    return mesh_lfs_mounted() && mesh_fs_ensure_root();
}

/* Recursively remove the children of dir_path but keep dir_path itself. */
static bool mesh_fs_clear_dir(const char* dir_path) {
    lfs_t* lfs = mesh_lfs_instance();
    const size_t dir_len = strlen(dir_path);
    if(dir_len == 0U) {
        return false;
    }

    while(true) {
        lfs_dir_t dir;
        memset(&dir, 0, sizeof(dir));
        if(lfs_dir_open(lfs, &dir, dir_path) < 0) {
            return false;
        }

        lfs_info info;
        bool found = false;
        while(lfs_dir_read(lfs, &dir, &info) > 0) {
            if((info.name[0] == '.') &&
               ((info.name[1] == '\0') ||
                ((info.name[1] == '.') && (info.name[2] == '\0')))) {
                continue;
            }
            found = true;
            break;
        }
        (void)lfs_dir_close(lfs, &dir);
        if(!found) {
            return true;
        }

        size_t name_len = strlen(info.name);
        if(dir_len + 1U + name_len >= MESH_IPC_PATH_MAX) {
            return false;
        }
        char full[MESH_IPC_PATH_MAX];
        memcpy(full, dir_path, dir_len);
        full[dir_len] = '/';
        memcpy(full + dir_len + 1U, info.name, name_len + 1U);

        if(info.type == LFS_TYPE_DIR) {
            if(!mesh_fs_clear_dir(full)) {
                return false;
            }
        }
        if(lfs_remove(lfs, full) < 0) {
            return false;
        }
    }
}

static bool mesh_fs_begin_impl(bool format_on_fail) {
    if(!mesh_lfs_begin(format_on_fail)) {
        return false;
    }
    return mesh_fs_ensure_root();
}

static bool mesh_fs_format_impl(void) {
    if(mesh_fs_root[0] == '\0') {
        (void)mesh_lfs_format();
        return mesh_lfs_begin(false) && mesh_fs_ensure_root();
    }

    if(!mesh_lfs_mounted() && !mesh_lfs_begin(false)) {
        return false;
    }
    if(!mesh_fs_ensure_root()) {
        return false;
    }
    return mesh_fs_clear_dir(mesh_fs_root);
}

extern "C" void mesh_fs_server_init(void) {
    for(uint32_t i = 0; i < MESH_FS_MAX_FILES; i++) {
        if(mesh_fs_files[i]) {
            mesh_fs_files[i].close();
        }
    }
    mesh_fs_root[0] = '\0';
}

extern "C" void mesh_fs_server_reset(void) {
    mesh_fs_server_init();
}

extern "C" void mesh_fs_server_execute(MeshIpcMailbox* mailbox) {
    uint32_t op = (uint32_t)mailbox->arg0;
    int32_t arg0 = mailbox->arg1;
    int32_t arg1 = mailbox->arg2;
    const char* path = mailbox->path;
    const uint8_t* wbuf = mailbox->data;
    uint32_t wlen = mailbox->len;

    int32_t result = -1;
    uint8_t rbuf[MESH_IPC_DATA_MAX];
    uint32_t rlen = 0;

    switch(op) {
    case MeshFsOpBegin:
        result = mesh_fs_begin_impl(arg0 != 0) ? 1 : 0;
        break;

    case MeshFsOpFormat:
        result = mesh_fs_format_impl() ? 0 : -1;
        break;

    case MeshFsOpOpen: {
        char mapped[MESH_IPC_PATH_MAX];
        if(!mesh_fs_mounted_with_root() || !mesh_fs_map_path(path, mapped, sizeof(mapped))) {
            break;
        }
        char mode[2] = {(char)((arg0 != 0) ? arg0 : 'r'), '\0'};
        fs::File file = LittleFS.open(mapped, mode);
        if(!file) {
            break;
        }
        int32_t slot = mesh_fs_slot();
        if(slot < 0) {
            break;
        }
        mesh_fs_pack_opened(rbuf, &rlen, file);
        mesh_fs_files[slot] = std::move(file);
        result = slot;
        break;
    }

    case MeshFsOpClose:
        if(mesh_fs_valid(arg0)) {
            mesh_fs_files[arg0].close();
            result = 0;
        }
        break;

    case MeshFsOpRead: {
        if(!mesh_fs_valid(arg0)) {
            break;
        }
        uint32_t want = (uint32_t)arg1;
        if(want > MESH_IPC_DATA_MAX) {
            want = MESH_IPC_DATA_MAX;
        }
        int n = mesh_fs_files[arg0].read(rbuf, want);
        if(n >= 0) {
            rlen = (uint32_t)n;
            result = n;
        }
        break;
    }

    case MeshFsOpWrite:
        if(mesh_fs_valid(arg0)) {
            result = (int32_t)mesh_fs_files[arg0].write(wbuf, wlen);
        }
        break;

    case MeshFsOpSeek:
        if(mesh_fs_valid(arg0)) {
            result = mesh_fs_files[arg0].seek((uint32_t)arg1) ? 0 : -1;
        }
        break;

    case MeshFsOpTell:
        if(mesh_fs_valid(arg0)) {
            result = (int32_t)mesh_fs_files[arg0].position();
        }
        break;

    case MeshFsOpSize:
        if(mesh_fs_valid(arg0)) {
            result = (int32_t)mesh_fs_files[arg0].size();
        }
        break;

    case MeshFsOpAvail:
        if(mesh_fs_valid(arg0)) {
            result = mesh_fs_files[arg0].available();
        }
        break;

    case MeshFsOpPeek:
        if(mesh_fs_valid(arg0)) {
            result = mesh_fs_files[arg0].peek();
        }
        break;

    case MeshFsOpNext: {
        if(!mesh_fs_valid(arg0)) {
            break;
        }
        fs::File next = mesh_fs_files[arg0].openNextFile();
        if(!next) {
            break;
        }
        int32_t slot = mesh_fs_slot();
        if(slot < 0) {
            break;
        }
        mesh_fs_pack_opened(rbuf, &rlen, next);
        mesh_fs_files[slot] = std::move(next);
        result = slot;
        break;
    }

    case MeshFsOpExists: {
        char mapped[MESH_IPC_PATH_MAX];
        if(!mesh_fs_mounted_with_root() || !mesh_fs_map_path(path, mapped, sizeof(mapped))) {
            result = 0;
            break;
        }
        result = LittleFS.exists(mapped) ? 1 : 0;
        break;
    }

    case MeshFsOpMkdir: {
        char mapped[MESH_IPC_PATH_MAX];
        if(!mesh_fs_mounted_with_root() || !mesh_fs_map_path(path, mapped, sizeof(mapped))) {
            result = -1;
            break;
        }
        result = LittleFS.mkdir(mapped) ? 0 : -1;
        break;
    }

    case MeshFsOpRemove: {
        char mapped[MESH_IPC_PATH_MAX];
        if(!mesh_fs_mounted_with_root() || !mesh_fs_map_path(path, mapped, sizeof(mapped))) {
            result = -1;
            break;
        }
        result = LittleFS.remove(mapped) ? 0 : -1;
        break;
    }

    case MeshFsOpInfo: {
        FSInfo info;
        if(mesh_fs_mounted_with_root() && LittleFS.info(info)) {
            uint32_t total = (uint32_t)info.totalBytes;
            uint32_t used = (uint32_t)info.usedBytes;
            memcpy(&rbuf[0], &total, 4);
            memcpy(&rbuf[4], &used, 4);
            rlen = 8;
            result = 0;
        }
        break;
    }

    case MeshFsOpRename: {
        char from[MESH_IPC_PATH_MAX];
        char to[MESH_IPC_PATH_MAX];
        char to_app[MESH_IPC_PATH_MAX];
        if((wlen == 0U) || (wlen > MESH_IPC_PATH_MAX) || (wbuf[wlen - 1U] != 0U)) {
            result = -1;
            break;
        }
        memcpy(to_app, wbuf, wlen);
        if(!mesh_fs_mounted_with_root() || !mesh_fs_map_path(path, from, sizeof(from)) ||
           !mesh_fs_map_path(to_app, to, sizeof(to))) {
            result = -1;
            break;
        }
        result = LittleFS.rename(from, to) ? 0 : -1;
        break;
    }

    default:
        break;
    }

    mailbox->result = result;
    mailbox->resp_len = rlen;
    if(rlen != 0) {
        if(rlen > MESH_IPC_DATA_MAX) {
            rlen = MESH_IPC_DATA_MAX;
        }
        memcpy(mailbox->data, rbuf, rlen);
        mailbox->resp_len = rlen;
    }
}

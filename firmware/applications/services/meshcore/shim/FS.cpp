#include "FS.h"

#include "littlefs_port.h"

namespace fs {

/* ------------------------------------------------------------------------- *
 * File
 * ------------------------------------------------------------------------- */

/* Pool of Handles backing every open File.  Static rather than heap so the
 * addresses littlefs records in lfs->mlist are stable for the program
 * lifetime and so a failed allocation returns a clean "invalid file" instead
 * of half-opening one. */
File::Handle* File::alloc(lfs_t* lfs) {
    static constexpr int kMaxOpenFiles = 12;
    static Handle pool[kMaxOpenFiles];

    for(int i = 0; i < kMaxOpenFiles; i++) {
        Handle* h = &pool[i];
        if(h->used) {
            continue;
        }
        h->used = true;
        h->lfs = lfs;
        h->state = STATE_INVALID;
        /* the old inline members were value-initialised on every File
         * construction, so hand littlefs a freshly zeroed object too */
        memset(&h->file, 0, sizeof(h->file));
        memset(&h->dir, 0, sizeof(h->dir));
        return h;
    }
    return NULL;
}

void File::release(void) {
    if(File::remote()) {
        /* core 1: the real object lives in the server table on core 0 */
        if(_rid >= 0) {
            fs_rpc_simple(MeshcoreFsOpClose, _rid, 0);
        }
        _rid = -1;
        _rstate = STATE_INVALID;
        return;
    }

    if(_h == NULL) {
        return;
    }
    if(_h->state == STATE_FILE) {
        lfs_file_close(_h->lfs, &_h->file);
    } else if(_h->state == STATE_DIR) {
        lfs_dir_close(_h->lfs, &_h->dir);
    }
    _h->state = STATE_INVALID;
    _h->lfs = NULL;
    _h->used = false;
    _h = NULL;
}

void File::initCommon(const lfs_info& info) {
    /* explicit bounded copy: strncpy here trips -Wstringop-truncation
     * (GCC can prove info.name is exactly LFS_NAME_MAX bytes long) */
    size_t n = strnlen(info.name, sizeof(_name) - 1);
    memcpy(_name, info.name, n);
    _name[n] = '\0';
}

size_t File::write(uint8_t b) {
    return write(&b, 1);
}

size_t File::write(const uint8_t* buffer, size_t size) {
    if(File::remote()) {
        if(_rstate != STATE_FILE) {
            return 0;
        }

        /* chunked at the mailbox payload limit */
        size_t done = 0;
        while(done < size) {
            uint32_t chunk = (uint32_t)(size - done);
            if(chunk > FS_RPC_DATA_MAX) {
                chunk = FS_RPC_DATA_MAX;
            }
            int32_t n = fs_rpc_write_op(MeshcoreFsOpWrite, _rid, buffer + done, chunk);
            if(n <= 0) {
                break;
            }
            done += (size_t)n;
        }
        return done;
    }

    if(state() != STATE_FILE) {
        return 0;
    }
    lfs_ssize_t n = lfs_file_write(_h->lfs, &_h->file, buffer, size);
    return (n < 0) ? 0 : (size_t)n;
}

int File::read(void) {
    uint8_t b;
    return (read(&b, 1) == 1) ? (int)b : -1;
}

int File::read(uint8_t* buffer, size_t size) {
    if(File::remote()) {
        if(_rstate != STATE_FILE) {
            return -1;
        }

        /* chunked at the mailbox payload limit */
        size_t done = 0;
        while(done < size) {
            uint32_t chunk = (uint32_t)(size - done);
            if(chunk > FS_RPC_DATA_MAX) {
                chunk = FS_RPC_DATA_MAX;
            }
            int32_t n = fs_rpc_read_op(MeshcoreFsOpRead, _rid, (int32_t)chunk, buffer + done, chunk);
            if(n < 0) {
                return -1;
            }
            if(n == 0) {
                break; /* EOF */
            }
            done += (size_t)n;
        }
        return (int)done;
    }

    if(state() != STATE_FILE) {
        return -1;
    }
    lfs_ssize_t n = lfs_file_read(_h->lfs, &_h->file, buffer, size);
    return (n < 0) ? -1 : (int)n;
}

int File::available(void) {
    if(File::remote()) {
        if(_rstate != STATE_FILE) {
            return 0;
        }
        int32_t n = fs_rpc_simple(MeshcoreFsOpAvail, _rid, 0);
        return (n < 0) ? 0 : (int)n;
    }

    if(state() != STATE_FILE) {
        return 0;
    }
    lfs_soff_t size = lfs_file_size(_h->lfs, &_h->file);
    lfs_soff_t pos = lfs_file_tell(_h->lfs, &_h->file);
    if((size < 0) || (pos < 0) || (pos > size)) {
        return 0;
    }
    return (int)(size - pos);
}

int File::peek(void) {
    if(File::remote()) {
        if(_rstate != STATE_FILE) {
            return -1;
        }
        return (int)fs_rpc_simple(MeshcoreFsOpPeek, _rid, 0); /* byte or -1 */
    }

    if(state() != STATE_FILE) {
        return -1;
    }
    lfs_soff_t pos = lfs_file_tell(_h->lfs, &_h->file);
    if(pos < 0) {
        return -1;
    }
    uint8_t b;
    lfs_ssize_t n = lfs_file_read(_h->lfs, &_h->file, &b, 1);
    lfs_file_seek(_h->lfs, &_h->file, pos, LFS_SEEK_SET);
    return (n == 1) ? (int)b : -1;
}

bool File::seek(uint32_t pos) {
    if(File::remote()) {
        if(_rstate != STATE_FILE) {
            return false;
        }
        return fs_rpc_simple(MeshcoreFsOpSeek, _rid, (int32_t)pos) == 0;
    }

    if(state() != STATE_FILE) {
        return false;
    }
    return lfs_file_seek(_h->lfs, &_h->file, pos, LFS_SEEK_SET) >= 0;
}

uint32_t File::position(void) const {
    if(File::remote()) {
        if(_rstate != STATE_FILE) {
            return 0;
        }
        int32_t n = fs_rpc_simple(MeshcoreFsOpTell, _rid, 0);
        return (n < 0) ? 0 : (uint32_t)n;
    }

    if(state() != STATE_FILE) {
        return 0;
    }
    lfs_soff_t pos = lfs_file_tell(_h->lfs, &_h->file);
    return (pos < 0) ? 0 : (uint32_t)pos;
}

uint32_t File::size(void) const {
    if(File::remote()) {
        if(_rstate != STATE_FILE) {
            return 0;
        }
        int32_t n = fs_rpc_simple(MeshcoreFsOpSize, _rid, 0);
        return (n < 0) ? 0 : (uint32_t)n;
    }

    if(state() != STATE_FILE) {
        return 0;
    }
    lfs_soff_t size = lfs_file_size(_h->lfs, &_h->file);
    return (size < 0) ? 0 : (uint32_t)size;
}

void File::close(void) {
    release();
}

File File::openNextFile(void) {
    File next;

    if(File::remote()) {
        if(_rstate != STATE_DIR) {
            return next; /* invalid */
        }

        /* response: {u8 state, NUL-terminated name} (see fs_server.cpp) */
        uint8_t resp[1 + LFS_NAME_MAX + 1];
        int32_t h = fs_rpc_read_op(MeshcoreFsOpNext, _rid, 0, resp, sizeof(resp));
        if(h < 0) {
            return next; /* end of directory or error -> invalid */
        }

        uint32_t rlen = fs_rpc_resp_len();
        if(rlen > sizeof(resp)) {
            rlen = (uint32_t)sizeof(resp);
        }

        next._rid = (int16_t)h;
        next._rstate = resp[0];
        if(rlen > 1u) {
            memcpy(next._name, &resp[1], rlen - 1u);
        }
        return next;
    }

    if(state() != STATE_DIR) {
        return next; /* invalid */
    }

    lfs_info info;
    int err = lfs_dir_read(_h->lfs, &_h->dir, &info);
    if(err <= 0) {
        return next; /* end of directory or error -> invalid */
    }

    next._h = File::alloc(_h->lfs);
    if(next._h == NULL) {
        return File();
    }

    if(info.type == LFS_TYPE_DIR) {
        if(lfs_dir_open(_h->lfs, &next._h->dir, info.name) < 0) {
            return File(); /* next's dtor returns the handle to the pool */
        }
        next._h->state = STATE_DIR;
    } else {
        int flags = LFS_O_RDONLY;
        if(lfs_file_open(_h->lfs, &next._h->file, info.name, flags) < 0) {
            return File();
        }
        next._h->state = STATE_FILE;
    }

    next.initCommon(info);

    return next;
}

/* ------------------------------------------------------------------------- *
 * FS
 * ------------------------------------------------------------------------- */

bool FS::begin(bool formatOnFail) {
    if(File::remote()) {
        /* The filesystem is mounted on core 0 on demand through the FS IPC */
        return fs_rpc_simple(MeshcoreFsOpBegin, formatOnFail ? 1 : 0, 0) > 0;
    }

    int err = mesh_lfs_mount();
    if(err != 0) {
        if(!formatOnFail) {
            return false;
        }
        (void)mesh_lfs_format();
        err = mesh_lfs_mount();
    }
    return err == 0;
}

bool FS::format(void) {
    if(File::remote()) {
        return fs_rpc_simple(MeshcoreFsOpFormat, 0, 0) == 0;
    }
    return mesh_lfs_format() == 0;
}

bool FS::exists(const char* path) {
    if(File::remote()) {
        return fs_rpc_path(MeshcoreFsOpExists, path) > 0;
    }

    lfs_info info;
    int err = lfs_stat(mesh_lfs_instance(), path, &info);
    return err >= 0;
}

File FS::open(const char* path, const char* mode) {
    File f;

    if(File::remote()) {
        uint32_t st = MESHCORE_FS_STATE_INVALID;
        int32_t h = fs_rpc_open(path, (mode != NULL) ? (int32_t)(uint8_t)mode[0] : 'r', &st, f._name, sizeof(f._name));
        if(h < 0) {
            return File(); /* invalid */
        }
        f._rid = (int16_t)h;
        f._rstate = (uint8_t)st;
        return f;
    }

    lfs_t* lfs = mesh_lfs_instance();

    /* determine the flags from the Arduino mode string */
    int flags;
    if((mode[0] == 'r') || (mode[0] == 'R')) {
        flags = LFS_O_RDONLY;
    } else if((mode[0] == 'w') || (mode[0] == 'W')) {
        flags = LFS_O_WRONLY | LFS_O_CREAT | LFS_O_TRUNC;
    } else if((mode[0] == 'a') || (mode[0] == 'A')) {
        flags = LFS_O_WRONLY | LFS_O_CREAT | LFS_O_APPEND;
    } else {
        return f; /* invalid */
    }

    /* directories can only be opened for reading (matches the
     * earlephilhower LittleFS semantics used by the CLI rescue 'ls') */
    lfs_info info;
    if((lfs_stat(lfs, path, &info) >= 0) && (info.type == LFS_TYPE_DIR)) {
        if((flags & LFS_O_WRONLY) != 0) {
            return f; /* invalid */
        }
        f._h = File::alloc(lfs);
        if(f._h == NULL) {
            return File();
        }
        int err = lfs_dir_open(lfs, &f._h->dir, path);
        if(err < 0) {
            return File(); /* f's dtor returns the handle to the pool */
        }
        f._h->state = File::STATE_DIR;
        f.initCommon(info);
        return f;
    }

    f._h = File::alloc(lfs);
    if(f._h == NULL) {
        return File();
    }
    int err = lfs_file_open(lfs, &f._h->file, path, flags);
    if(err < 0) {
        return File(); /* invalid */
    }
    f._h->state = File::STATE_FILE;

    /* fill in the file name (basename, like the Arduino core) */
    memset(&info, 0, sizeof(info));
    info.type = LFS_TYPE_REG;
    const char* base = strrchr(path, '/');
    strncpy(info.name, base ? (base + 1) : path, sizeof(info.name) - 1);
    info.name[sizeof(info.name) - 1] = '\0';
    f.initCommon(info);

    return f;
}

bool FS::mkdir(const char* path) {
    if(File::remote()) {
        return fs_rpc_path(MeshcoreFsOpMkdir, path) == 0;
    }

    int err = lfs_mkdir(mesh_lfs_instance(), path);
    return err >= 0;
}

bool FS::remove(const char* path) {
    if(File::remote()) {
        return fs_rpc_path(MeshcoreFsOpRemove, path) == 0;
    }

    int err = lfs_remove(mesh_lfs_instance(), path);
    return err >= 0;
}

bool FS::info(FSInfo& info) {
    if(File::remote()) {
        uint32_t total = 0;
        uint32_t used = 0;
        if(fs_rpc_info(&total, &used) != 0) {
            return false;
        }
        info.totalBytes = total;
        info.usedBytes = used;
        return true;
    }

    lfs_ssize_t blocks = lfs_fs_size(mesh_lfs_instance());
    if(blocks < 0) {
        return false;
    }
    info.totalBytes = MESHCORE_FS_FLASH_SIZE;
    info.usedBytes = (size_t)blocks * MESH_LFS_BLOCK_SIZE;
    return true;
}

} /* namespace fs */

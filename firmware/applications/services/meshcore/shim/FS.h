/*
 * Arduino FS / File compatibility layer backed by littlefs
 * (https://github.com/littlefs-project/littlefs, MIT) over the external
 * SPI NOR flash (see src/extflash.h). Implements the exact fs::FS / File /
 * FSInfo surface MeshCore uses on RP2040 (IdentityStore, DataStore,
 * ClientACL, RegionMap, TransportKeyStore, MyMesh CLI rescue).
 *
 * littlefs runs on core 0 (see mesh/fs_rpc.h): methods invoked on core 1
 * forward every operation over the FS RPC and block until core 0 completed
 * it; methods invoked on core 0 (fs_server.cpp, settings.c) run against
 * the local Handle pool directly.
 */

#pragma once

#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include <utility>

#include "Stream.h"
#include "littlefs_port.h" /* brings in lfs.h + LFS_CRC definition */
#include "meshcore_ipc.h" /* FS IPC codes and shared state */
#include "meshcore_fs_rpc.h" /* core 1 -> core 0 filesystem RPC */
#include "pico.h" /* get_core_num(): the core this runs on */

/** Arduino-style filesystem info (used by DataStore::getStorage*Kb) */
struct FSInfo {
    size_t totalBytes;
    size_t usedBytes;
};

namespace fs {

class File : public Stream {
    friend class FS;

public:
    File() {
    }

    /* littlefs keeps the ADDRESS of the lfs_file_t / lfs_dir_t it is handed
     * in its list of open objects (lfs->mlist) and walks it later during
     * allocation (lfs_fs_traverse), so the objects must live at a stable
     * open-lifetime address and be closed before it is released. They
     * therefore live in a pool Handle (FS.cpp), never inline here, and a
     * File is move-only and uniquely owns its Handle: moves transfer only
     * the pointer (the recorded address never changes), copying is deleted
     * (a copy would leave mlist pointing at the destroyed source -> hard
     * fault in lfs_alloc, observed as mlist->next == 0x10000000), and the
     * destructor always closes so no caller can leak an mlist entry
     * (Arduino File semantics).
     *
     * On core 0 the Handle owns local littlefs objects; on core 1 it merely
     * carries the handle id of the copy living on core 0 behind the FS RPC
     * (mesh/fs_rpc.h). Both travel with the moves. */
    File(File&& other) noexcept
        : Stream(std::move(other))
        , _h(other._h)
        , _rid(other._rid)
        , _rstate(other._rstate) {
        memcpy(_name, other._name, sizeof(_name));
        other._h = NULL;
        other._rid = -1;
        other._rstate = STATE_INVALID;
    }
    File& operator=(File&& other) noexcept {
        if(this != &other) {
            Stream::operator=(std::move(other));
            release();
            _h = other._h;
            _rid = other._rid;
            _rstate = other._rstate;
            memcpy(_name, other._name, sizeof(_name));
            other._h = NULL;
            other._rid = -1;
            other._rstate = STATE_INVALID;
        }
        return *this;
    }
    File(const File&) = delete;
    File& operator=(const File&) = delete;

    ~File() {
        release();
    }

    explicit operator bool() const {
        return state() != STATE_INVALID;
    }

    /** Print/Stream */
    size_t write(uint8_t b) override;
    size_t write(const uint8_t* buffer, size_t size) override;
    int read(void) override;
    int read(uint8_t* buffer, size_t size);
    int available(void) override;
    int peek(void) override;

    /** filesystem specific */
    bool seek(uint32_t pos);
    uint32_t position(void) const;
    uint32_t size(void) const;
    void close(void);

    const char* name(void) const {
        return _name;
    }
    bool isDirectory(void) const {
        return state() == STATE_DIR;
    }
    File openNextFile(void);

private:
    enum : uint8_t {
        STATE_INVALID = 0,
        STATE_FILE,
        STATE_DIR
    };

    /* Core 1 mirrors the remote state with the FS RPC codes (fs_rpc.h);
     * they must stay identical to the enum above. */
    static_assert(
        MESHCORE_FS_STATE_INVALID == STATE_INVALID && MESHCORE_FS_STATE_FILE == STATE_FILE &&
            MESHCORE_FS_STATE_DIR == STATE_DIR,
        "FS RPC state codes must mirror the File state enum");

    /** Stable storage for one open object (see the move ctor comment).
     * Pulled from a fixed pool in FS.cpp: addresses are stable for the
     * program lifetime and allocation cannot fail mid-open. */
    struct Handle {
        lfs_t* lfs;
        uint8_t state;
        bool used;
        lfs_file_t file;
        lfs_dir_t dir;
    };

    Handle* _h = NULL; /* core 0: pool handle (local littlefs) */
    int16_t _rid = -1; /* core 1: remote handle id on core 0 */
    uint8_t _rstate = STATE_INVALID; /* core 1: mirrored remote state */
    char _name[LFS_NAME_MAX + 1] = {};

    static Handle* alloc(lfs_t* lfs);
    void release(void);

    /* True while running on core 1: every method then forwards to core 0
     * through the FS RPC instead of touching the local Handle pool (the
     * littlefs driver and the flash live there, see mesh/fs_rpc.h). */
    static bool remote(void) {
        return get_core_num() != 0u;
    }

    uint8_t state(void) const {
        if(remote()) {
            return _rstate;
        }
        return _h ? _h->state : (uint8_t)STATE_INVALID;
    }

    void initCommon(const lfs_info& info);
};

class FS {
public:
    bool begin(bool formatOnFail = false);
    bool format(void);

    bool exists(const char* path);
    File open(const char* path, const char* mode); /* mode: "r", "w", "a" */
    bool mkdir(const char* path);
    bool remove(const char* path);
    bool info(FSInfo& info);
};

} /* namespace fs */

using fs::File;
using fs::FS;

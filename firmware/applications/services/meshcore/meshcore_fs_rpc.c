#include "meshcore_fs_rpc.h"
#include "meshcore_ipc.h"
#include <string.h>

static uint32_t fs_rpc_last_resp_len;

static int32_t fs_rpc_exec(
    uint32_t op,
    int32_t arg0,
    int32_t arg1,
    const char* path,
    const uint8_t* wbuf,
    uint32_t wlen,
    uint8_t* rbuf,
    uint32_t rmax,
    uint32_t* rlen) {
    return meshcore_ipc_call(
        MeshcoreIpcOpFs, (int32_t)op, arg0, arg1, path, wbuf, wlen, rbuf, rmax, rlen);
}

int32_t fs_rpc_simple(uint32_t op, int32_t arg0, int32_t arg1) {
    uint32_t rlen = 0;
    int32_t result = fs_rpc_exec(op, arg0, arg1, NULL, NULL, 0, NULL, 0, &rlen);
    fs_rpc_last_resp_len = rlen;
    return result;
}

int32_t fs_rpc_path(uint32_t op, const char* path) {
    uint32_t rlen = 0;
    int32_t result = fs_rpc_exec(op, 0, 0, path, NULL, 0, NULL, 0, &rlen);
    fs_rpc_last_resp_len = rlen;
    return result;
}

int32_t fs_rpc_write_op(uint32_t op, int32_t arg0, const void* buf, uint32_t len) {
    const uint8_t* wbuf = buf;
    uint32_t done = 0;
    int32_t result = 0;
    while(done < len) {
        uint32_t chunk = len - done;
        if(chunk > FS_RPC_DATA_MAX) {
            chunk = FS_RPC_DATA_MAX;
        }
        uint32_t rlen = 0;
        result = fs_rpc_exec(op, arg0, (int32_t)chunk, NULL, wbuf + done, chunk, NULL, 0, &rlen);
        fs_rpc_last_resp_len = rlen;
        if(result <= 0) {
            break;
        }
        done += (uint32_t)result;
        if((uint32_t)result != chunk) {
            break;
        }
    }
    return (len == 0U) ? result : (int32_t)done;
}

int32_t fs_rpc_read_op(uint32_t op, int32_t arg0, int32_t arg1, void* buf, uint32_t rmax) {
    uint8_t* out = buf;
    uint32_t want = (uint32_t)arg1;
    if(want > rmax) {
        want = rmax;
    }
    if(want > FS_RPC_DATA_MAX) {
        want = FS_RPC_DATA_MAX;
    }
    uint32_t rlen = 0;
    int32_t result = fs_rpc_exec(op, arg0, (int32_t)want, NULL, NULL, 0, out, want, &rlen);
    fs_rpc_last_resp_len = rlen;
    return result;
}

int32_t fs_rpc_open(const char* path, int32_t mode_char, uint32_t* state, char* name, uint32_t name_max) {
    uint8_t resp[1 + FS_RPC_PATH_MAX];
    uint32_t rlen = 0;
    int32_t result =
        fs_rpc_exec(MeshcoreFsOpOpen, mode_char, 0, path, NULL, 0, resp, sizeof(resp), &rlen);
    fs_rpc_last_resp_len = rlen;
    if(result < 0) {
        return result;
    }
    if(rlen < 1U) {
        return -1;
    }
    *state = resp[0];
    uint32_t i = 0;
    while((i + 1U < name_max) && (i + 1U < rlen) && (resp[1U + i] != 0U)) {
        name[i] = (char)resp[1U + i];
        i++;
    }
    name[i] = '\0';
    return result;
}

int32_t fs_rpc_info(uint32_t* total, uint32_t* used) {
    uint8_t resp[8];
    uint32_t rlen = 0;
    int32_t result =
        fs_rpc_exec(MeshcoreFsOpInfo, 0, 0, NULL, NULL, 0, resp, sizeof(resp), &rlen);
    fs_rpc_last_resp_len = rlen;
    if((result == 0) && (rlen >= 8U)) {
        memcpy(total, &resp[0], 4);
        memcpy(used, &resp[4], 4);
    }
    return result;
}

uint32_t fs_rpc_resp_len(void) {
    return fs_rpc_last_resp_len;
}

#include "mesh_fs_ipc.h"
#include "mesh_ipc.h"
#include <string.h>

static uint32_t mesh_fs_ipc_last_resp_len;

static int32_t mesh_fs_ipc_exec(
    uint32_t op,
    int32_t arg0,
    int32_t arg1,
    const char* path,
    const uint8_t* wbuf,
    uint32_t wlen,
    uint8_t* rbuf,
    uint32_t rmax,
    uint32_t* rlen) {
    return mesh_ipc_call(
        MeshIpcOpFs, (int32_t)op, arg0, arg1, path, wbuf, wlen, rbuf, rmax, rlen);
}

int32_t mesh_fs_ipc_simple(uint32_t op, int32_t arg0, int32_t arg1) {
    uint32_t rlen = 0;
    int32_t result = mesh_fs_ipc_exec(op, arg0, arg1, NULL, NULL, 0, NULL, 0, &rlen);
    mesh_fs_ipc_last_resp_len = rlen;
    return result;
}

int32_t mesh_fs_ipc_path(uint32_t op, const char* path) {
    uint32_t rlen = 0;
    int32_t result = mesh_fs_ipc_exec(op, 0, 0, path, NULL, 0, NULL, 0, &rlen);
    mesh_fs_ipc_last_resp_len = rlen;
    return result;
}

int32_t mesh_fs_ipc_rename(const char* from, const char* to) {
    if((from == NULL) || (to == NULL)) {
        return -1;
    }
    size_t len = strlen(to);
    if(len + 1U > MESH_FS_IPC_DATA_MAX) {
        return -1;
    }
    uint32_t rlen = 0;
    int32_t result = mesh_fs_ipc_exec(
        MeshFsOpRename, 0, 0, from, (const uint8_t*)to, (uint32_t)len + 1U, NULL, 0, &rlen);
    mesh_fs_ipc_last_resp_len = rlen;
    return result;
}

int32_t mesh_fs_ipc_write_op(uint32_t op, int32_t arg0, const void* buf, uint32_t len) {
    const uint8_t* wbuf = buf;
    uint32_t done = 0;
    int32_t result = 0;
    while(done < len) {
        uint32_t chunk = len - done;
        if(chunk > MESH_FS_IPC_DATA_MAX) {
            chunk = MESH_FS_IPC_DATA_MAX;
        }
        uint32_t rlen = 0;
        result = mesh_fs_ipc_exec(op, arg0, (int32_t)chunk, NULL, wbuf + done, chunk, NULL, 0, &rlen);
        mesh_fs_ipc_last_resp_len = rlen;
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

int32_t mesh_fs_ipc_read_op(uint32_t op, int32_t arg0, int32_t arg1, void* buf, uint32_t rmax) {
    uint8_t* out = buf;
    /* arg1 is the read length for File::read; directory iteration and other
     * variable-length responses pass 0 and use the caller's response buffer
     * size as the limit. */
    uint32_t want = (arg1 > 0) ? (uint32_t)arg1 : rmax;
    if(want > rmax) {
        want = rmax;
    }
    if(want > MESH_FS_IPC_DATA_MAX) {
        want = MESH_FS_IPC_DATA_MAX;
    }
    uint32_t rlen = 0;
    int32_t result = mesh_fs_ipc_exec(op, arg0, (int32_t)want, NULL, NULL, 0, out, want, &rlen);
    mesh_fs_ipc_last_resp_len = rlen;
    return result;
}

int32_t mesh_fs_ipc_open(const char* path, int32_t mode_char, uint32_t* state, char* name, uint32_t name_max) {
    uint8_t resp[1 + MESH_FS_IPC_PATH_MAX];
    uint32_t rlen = 0;
    int32_t result =
        mesh_fs_ipc_exec(MeshFsOpOpen, mode_char, 0, path, NULL, 0, resp, sizeof(resp), &rlen);
    mesh_fs_ipc_last_resp_len = rlen;
    if((result < 0) || (rlen < 1U)) {
        return -1;
    }
    if(rlen > sizeof(resp)) {
        rlen = sizeof(resp);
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

int32_t mesh_fs_ipc_info(uint32_t* total, uint32_t* used) {
    uint8_t resp[8];
    uint32_t rlen = 0;
    int32_t result =
        mesh_fs_ipc_exec(MeshFsOpInfo, 0, 0, NULL, NULL, 0, resp, sizeof(resp), &rlen);
    mesh_fs_ipc_last_resp_len = rlen;
    if((result == 0) && (rlen >= 8U)) {
        memcpy(total, &resp[0], 4);
        memcpy(used, &resp[4], 4);
    }
    return result;
}

uint32_t mesh_fs_ipc_resp_len(void) {
    return mesh_fs_ipc_last_resp_len;
}

#include "mesh_settings.h"

#include <littlefs_port.h>
#include <lfs.h>
#include <pico.h>
#include <string.h>

#define MESH_SETTINGS_BUF_SIZE 256U

/* Core 0 only: settings are read at boot / written from the CLI with core 1
 * stopped, so static buffers keep the CLI task stack small. */
static lfs_file_t mesh_settings_file;
static char mesh_settings_in[MESH_SETTINGS_BUF_SIZE];
static char mesh_settings_out[MESH_SETTINGS_BUF_SIZE];

static const char* mesh_settings_mode_name(MeshMode mode) {
    switch(mode) {
    case MeshModeMeshcore:
        return "meshcore";
    case MeshModeMeshtastic:
        return "meshtastic";
    case MeshModeRaw:
    default:
        return "raw";
    }
}

static bool mesh_settings_read(char* buf, size_t size) {
    if(size < 2U) {
        return false;
    }
    if(!mesh_lfs_mounted() && !mesh_lfs_begin(false)) {
        return false;
    }

    lfs_t* lfs = mesh_lfs_instance();
    memset(&mesh_settings_file, 0, sizeof(mesh_settings_file));
    int err = lfs_file_open(lfs, &mesh_settings_file, MESH_SETTINGS_PATH, LFS_O_RDONLY);
    if(err < 0) {
        return false;
    }
    lfs_ssize_t n = lfs_file_read(lfs, &mesh_settings_file, buf, size - 1U);
    (void)lfs_file_close(lfs, &mesh_settings_file);
    if(n < 0) {
        return false;
    }
    buf[n] = '\0';
    return true;
}

static const char* mesh_settings_trim_line(const char* line, size_t* len) {
    while((*len > 0U) && ((line[0] == ' ') || (line[0] == '\t'))) {
        line++;
        (*len)--;
    }
    while((*len > 0U) && ((line[*len - 1U] == ' ') || (line[*len - 1U] == '\t'))) {
        (*len)--;
    }
    return line;
}

static bool mesh_settings_line_is_mode(const char* line, size_t len) {
    line = mesh_settings_trim_line(line, &len);
    return (len >= 5U) && (strncmp(line, "mode=", 5U) == 0);
}

static MeshMode mesh_settings_parse_mode(const char* text) {
    const char* p = text;
    while(*p != '\0') {
        const char* line = p;
        while((*p != '\0') && (*p != '\n') && (*p != '\r')) {
            p++;
        }
        size_t len = (size_t)(p - line);
        while((*p == '\n') || (*p == '\r')) {
            p++;
        }
        line = mesh_settings_trim_line(line, &len);
        if((len >= 5U) && (strncmp(line, "mode=", 5U) == 0)) {
            const char* value = line + 5;
            size_t value_len = len - 5U;
            while((value_len > 0U) && ((value[0] == ' ') || (value[0] == '\t'))) {
                value++;
                value_len--;
            }
            while((value_len > 0U) && ((value[value_len - 1U] == ' ') || (value[value_len - 1U] == '\t'))) {
                value_len--;
            }
            if((value_len == 3U) && (strncmp(value, "raw", 3U) == 0)) {
                return MeshModeRaw;
            }
            if((value_len == 8U) && (strncmp(value, "meshcore", 8U) == 0)) {
                return MeshModeMeshcore;
            }
            if((value_len == 10U) && (strncmp(value, "meshtastic", 10U) == 0)) {
                return MeshModeMeshtastic;
            }
            return MeshModeRaw;
        }
    }
    return MeshModeRaw;
}

MeshMode mesh_settings_mode_load(void) {
    if(!mesh_settings_read(mesh_settings_in, sizeof(mesh_settings_in))) {
        return MeshModeRaw;
    }
    return mesh_settings_parse_mode(mesh_settings_in);
}

bool mesh_settings_mode_save(MeshMode mode) {
    if(mode > MeshModeMeshtastic) {
        return false;
    }
    if(get_core_num() != 0u) {
        return false;
    }
    if(mesh_settings_mode_load() == mode) {
        return true;
    }

    /* Create the filesystem on first use; reading above never formats. */
    if(!mesh_lfs_begin(true)) {
        return false;
    }
    lfs_t* lfs = mesh_lfs_instance();

    /* Preserve any other keys/lines in the settings file. */
    size_t out_len = 0U;
    if(mesh_settings_read(mesh_settings_in, sizeof(mesh_settings_in))) {
        const char* p = mesh_settings_in;
        while(*p != '\0') {
            const char* line = p;
            while((*p != '\0') && (*p != '\n') && (*p != '\r')) {
                p++;
            }
            size_t len = (size_t)(p - line);
            while((*p == '\n') || (*p == '\r')) {
                p++;
            }
            if(mesh_settings_line_is_mode(line, len) || (len == 0U)) {
                continue;
            }
            if(out_len + len + 1U >= sizeof(mesh_settings_out)) {
                return false;
            }
            memcpy(&mesh_settings_out[out_len], line, len);
            out_len += len;
            mesh_settings_out[out_len++] = '\n';
        }
    }

    const char* name = mesh_settings_mode_name(mode);
    size_t name_len = strlen(name);
    if(out_len + 5U + name_len + 1U >= sizeof(mesh_settings_out)) {
        return false;
    }
    memcpy(&mesh_settings_out[out_len], "mode=", 5U);
    out_len += 5U;
    memcpy(&mesh_settings_out[out_len], name, name_len);
    out_len += name_len;
    mesh_settings_out[out_len++] = '\n';

    memset(&mesh_settings_file, 0, sizeof(mesh_settings_file));
    int err = lfs_file_open(
        lfs, &mesh_settings_file, MESH_SETTINGS_PATH, LFS_O_WRONLY | LFS_O_CREAT | LFS_O_TRUNC);
    if(err < 0) {
        return false;
    }
    lfs_ssize_t written = lfs_file_write(lfs, &mesh_settings_file, mesh_settings_out, out_len);
    int close_err = lfs_file_close(lfs, &mesh_settings_file);
    return (written == (lfs_ssize_t)out_len) && (close_err == 0);
}

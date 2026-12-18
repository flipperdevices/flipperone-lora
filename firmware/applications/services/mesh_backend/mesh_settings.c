#include "mesh_settings.h"

#include <furi.h>
#include <littlefs_port.h>
#include <lfs.h>
#include <pico.h>
#include <radio/radio_proto.h>

#include <pb_decode.h>
#include <pb_encode.h>
#include <radio_modem.pb.h>

#include <string.h>

#define MESH_SETTINGS_BUF_SIZE 512U

/* Core 0 only: settings are read at boot / written from core 0 service and CLI
 * threads with core 1 stopped, so static buffers keep the caller stacks small. */
static lfs_file_t mesh_settings_file;
static uint8_t mesh_settings_file_buf[MESH_SETTINGS_BUF_SIZE];
static uint8_t mesh_settings_out[MESH_SETTINGS_BUF_SIZE];
static FuriMutex* mesh_settings_mutex = NULL;

void mesh_settings_init(void) {
    if(mesh_settings_mutex != NULL) {
        return;
    }

    FuriMutex* mutex = furi_mutex_alloc(FuriMutexTypeNormal);
    furi_check(mutex != NULL);
    mesh_settings_mutex = mutex;
}

static void mesh_settings_lock(void) {
    mesh_settings_init();
    furi_check(furi_mutex_acquire(mesh_settings_mutex, FuriWaitForever) == FuriStatusOk);
}

static void mesh_settings_unlock(void) {
    furi_check(furi_mutex_release(mesh_settings_mutex) == FuriStatusOk);
}

static bool mesh_settings_read_locked(uint8_t* buf, size_t size, size_t* out_len) {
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
    *out_len = (size_t)n;
    return true;
}

static bool mesh_settings_write_locked(const uint8_t* data, size_t len) {
    lfs_t* lfs = mesh_lfs_instance();
    memset(&mesh_settings_file, 0, sizeof(mesh_settings_file));
    int err = lfs_file_open(
        lfs, &mesh_settings_file, MESH_SETTINGS_PATH, LFS_O_WRONLY | LFS_O_CREAT | LFS_O_TRUNC);
    if(err < 0) {
        return false;
    }
    lfs_ssize_t written = lfs_file_write(lfs, &mesh_settings_file, data, len);
    int close_err = lfs_file_close(lfs, &mesh_settings_file);
    return (written == (lfs_ssize_t)len) && (close_err == 0);
}

/* Read and decode /settings.conf; caller holds the lock. */
static bool mesh_settings_decode_locked(flipperone_radio_modem_DeviceSettings* settings) {
    memset(settings, 0, sizeof(*settings));
    settings->version = MESH_SETTINGS_VERSION;

    size_t len = 0U;
    if(!mesh_settings_read_locked(mesh_settings_file_buf, sizeof(mesh_settings_file_buf), &len) ||
       (len == 0U)) {
        return false;
    }

    pb_istream_t stream = pb_istream_from_buffer(mesh_settings_file_buf, len);
    if(!pb_decode(&stream, flipperone_radio_modem_DeviceSettings_fields, settings)) {
        memset(settings, 0, sizeof(*settings));
        settings->version = MESH_SETTINGS_VERSION;
        return false;
    }
    return true;
}

/* Encode and write /settings.conf; caller holds the lock. */
static bool mesh_settings_save_locked(const flipperone_radio_modem_DeviceSettings* settings) {
    if(!mesh_lfs_begin(true)) {
        return false;
    }

    memset(mesh_settings_out, 0, sizeof(mesh_settings_out));
    pb_ostream_t stream = pb_ostream_from_buffer(mesh_settings_out, sizeof(mesh_settings_out));
    if(!pb_encode(&stream, flipperone_radio_modem_DeviceSettings_fields, settings)) {
        return false;
    }
    const size_t out_len = stream.bytes_written;

    size_t old_len = 0U;
    if(mesh_settings_read_locked(mesh_settings_file_buf, sizeof(mesh_settings_file_buf), &old_len) &&
       (old_len == out_len) && (memcmp(mesh_settings_file_buf, mesh_settings_out, out_len) == 0)) {
        return true;
    }
    return mesh_settings_write_locked(mesh_settings_out, out_len);
}

static bool mesh_settings_mode_from_proto(flipperone_radio_modem_DeviceMode in, MeshMode* out) {
    switch(in) {
    case flipperone_radio_modem_DeviceMode_DEVICE_MODE_RAW:
        *out = MeshModeRaw;
        return true;
    case flipperone_radio_modem_DeviceMode_DEVICE_MODE_MESHCORE:
        *out = MeshModeMeshcore;
        return true;
    case flipperone_radio_modem_DeviceMode_DEVICE_MODE_MESHTASTIC:
        *out = MeshModeMeshtastic;
        return true;
    default:
        return false;
    }
}

static flipperone_radio_modem_DeviceMode mesh_settings_mode_to_proto(MeshMode mode) {
    switch(mode) {
    case MeshModeMeshcore:
        return flipperone_radio_modem_DeviceMode_DEVICE_MODE_MESHCORE;
    case MeshModeMeshtastic:
        return flipperone_radio_modem_DeviceMode_DEVICE_MODE_MESHTASTIC;
    case MeshModeRaw:
    default:
        return flipperone_radio_modem_DeviceMode_DEVICE_MODE_RAW;
    }
}

static bool mesh_settings_frontend_mode_from_proto(
    flipperone_radio_modem_FrontendMode in,
    RadioFrontendMode* out) {
    switch(in) {
    case flipperone_radio_modem_FrontendMode_FRONTEND_MODE_AUTO:
        *out = RadioFrontendModeAuto;
        return true;
    case flipperone_radio_modem_FrontendMode_FRONTEND_MODE_ON:
        *out = RadioFrontendModeOn;
        return true;
    case flipperone_radio_modem_FrontendMode_FRONTEND_MODE_OFF:
        *out = RadioFrontendModeOff;
        return true;
    default:
        return false;
    }
}

static bool mesh_settings_frontend_mode_to_proto(
    RadioFrontendMode in,
    flipperone_radio_modem_FrontendMode* out) {
    switch(in) {
    case RadioFrontendModeAuto:
        *out = flipperone_radio_modem_FrontendMode_FRONTEND_MODE_AUTO;
        return true;
    case RadioFrontendModeOn:
        *out = flipperone_radio_modem_FrontendMode_FRONTEND_MODE_ON;
        return true;
    case RadioFrontendModeOff:
        *out = flipperone_radio_modem_FrontendMode_FRONTEND_MODE_OFF;
        return true;
    default:
        return false;
    }
}

static bool mesh_settings_frontend_filter_from_proto(
    flipperone_radio_modem_FrontendFilter in,
    RadioFrontendFilter* out) {
    switch(in) {
    case flipperone_radio_modem_FrontendFilter_FRONTEND_FILTER_ISOLATE:
        *out = RadioFrontendFilterIsolate;
        return true;
    case flipperone_radio_modem_FrontendFilter_FRONTEND_FILTER_915:
        *out = RadioFrontendFilter915;
        return true;
    case flipperone_radio_modem_FrontendFilter_FRONTEND_FILTER_868:
        *out = RadioFrontendFilter868;
        return true;
    case flipperone_radio_modem_FrontendFilter_FRONTEND_FILTER_BYPASS:
        *out = RadioFrontendFilterBypass;
        return true;
    default:
        return false;
    }
}

static bool mesh_settings_frontend_filter_to_proto(
    RadioFrontendFilter in,
    flipperone_radio_modem_FrontendFilter* out) {
    switch(in) {
    case RadioFrontendFilterIsolate:
        *out = flipperone_radio_modem_FrontendFilter_FRONTEND_FILTER_ISOLATE;
        return true;
    case RadioFrontendFilter915:
        *out = flipperone_radio_modem_FrontendFilter_FRONTEND_FILTER_915;
        return true;
    case RadioFrontendFilter868:
        *out = flipperone_radio_modem_FrontendFilter_FRONTEND_FILTER_868;
        return true;
    case RadioFrontendFilterBypass:
        *out = flipperone_radio_modem_FrontendFilter_FRONTEND_FILTER_BYPASS;
        return true;
    default:
        return false;
    }
}

MeshMode mesh_settings_mode_load(void) {
    mesh_settings_lock();
    flipperone_radio_modem_DeviceSettings settings;
    const bool loaded = mesh_settings_decode_locked(&settings);
    mesh_settings_unlock();

    MeshMode mode = MeshModeRaw;
    if(loaded && !mesh_settings_mode_from_proto(settings.mode, &mode)) {
        mode = MeshModeRaw;
    }
    return mode;
}

bool mesh_settings_mode_save(MeshMode mode) {
    if((mode > MeshModeMeshtastic) || (get_core_num() != 0u)) {
        return false;
    }

    mesh_settings_lock();
    flipperone_radio_modem_DeviceSettings settings;
    (void)mesh_settings_decode_locked(&settings);
    settings.version = MESH_SETTINGS_VERSION;
    settings.mode = mesh_settings_mode_to_proto(mode);
    const bool ok = mesh_settings_save_locked(&settings);
    mesh_settings_unlock();
    return ok;
}

bool mesh_settings_radio_load(Sx1262Config* config) {
    if(config == NULL) {
        return false;
    }

    mesh_settings_lock();
    flipperone_radio_modem_DeviceSettings settings;
    const bool loaded = mesh_settings_decode_locked(&settings);
    mesh_settings_unlock();

    if(!loaded || !settings.has_radio) {
        return false;
    }
    if((settings.radio.which_modem_config != flipperone_radio_modem_RadioConfig_lora_tag) &&
       (settings.radio.which_modem_config != flipperone_radio_modem_RadioConfig_fsk_tag)) {
        return false;
    }

    radio_proto_config_from(&settings.radio, config);
    return true;
}

bool mesh_settings_radio_save(const Sx1262Config* config) {
    if((config == NULL) || (get_core_num() != 0u)) {
        return false;
    }

    mesh_settings_lock();
    flipperone_radio_modem_DeviceSettings settings;
    (void)mesh_settings_decode_locked(&settings);
    settings.version = MESH_SETTINGS_VERSION;
    radio_proto_config_to(config, &settings.radio);
    settings.has_radio = true;
    const bool ok = mesh_settings_save_locked(&settings);
    mesh_settings_unlock();
    return ok;
}

bool mesh_settings_frontend_load(
    RadioFrontendMode* fe_mode,
    RadioFrontendMode* lna_mode,
    bool* filter_auto,
    RadioFrontendFilter* filter) {
    if((fe_mode == NULL) || (lna_mode == NULL) || (filter_auto == NULL) || (filter == NULL)) {
        return false;
    }

    *fe_mode = RadioFrontendModeAuto;
    *lna_mode = RadioFrontendModeAuto;
    *filter_auto = true;
    *filter = RadioFrontendFilterBypass;

    mesh_settings_lock();
    flipperone_radio_modem_DeviceSettings settings;
    const bool loaded = mesh_settings_decode_locked(&settings);
    mesh_settings_unlock();

    if(!loaded || !settings.has_frontend) {
        return false;
    }

    RadioFrontendMode parsed_fe;
    RadioFrontendMode parsed_lna;
    RadioFrontendFilter parsed_filter;
    if(!mesh_settings_frontend_mode_from_proto(settings.frontend.fe_mode, &parsed_fe) ||
       !mesh_settings_frontend_mode_from_proto(settings.frontend.lna_mode, &parsed_lna) ||
       !mesh_settings_frontend_filter_from_proto(settings.frontend.filter, &parsed_filter)) {
        return false;
    }

    *fe_mode = parsed_fe;
    *lna_mode = parsed_lna;
    *filter_auto = settings.frontend.filter_auto;
    *filter = settings.frontend.filter_auto ? RadioFrontendFilterBypass : parsed_filter;
    return true;
}

bool mesh_settings_frontend_save(
    RadioFrontendMode fe_mode,
    RadioFrontendMode lna_mode,
    bool filter_auto,
    RadioFrontendFilter filter) {
    if(get_core_num() != 0u) {
        return false;
    }

    flipperone_radio_modem_FrontendMode proto_fe;
    flipperone_radio_modem_FrontendMode proto_lna;
    flipperone_radio_modem_FrontendFilter proto_filter;
    if(!mesh_settings_frontend_mode_to_proto(fe_mode, &proto_fe) ||
       !mesh_settings_frontend_mode_to_proto(lna_mode, &proto_lna) ||
       !mesh_settings_frontend_filter_to_proto(filter, &proto_filter)) {
        return false;
    }

    mesh_settings_lock();
    flipperone_radio_modem_DeviceSettings settings;
    (void)mesh_settings_decode_locked(&settings);
    settings.version = MESH_SETTINGS_VERSION;
    settings.has_frontend = true;
    settings.frontend.fe_mode = proto_fe;
    settings.frontend.lna_mode = proto_lna;
    settings.frontend.filter_auto = filter_auto;
    settings.frontend.filter =
        filter_auto ? flipperone_radio_modem_FrontendFilter_FRONTEND_FILTER_BYPASS : proto_filter;
    const bool ok = mesh_settings_save_locked(&settings);
    mesh_settings_unlock();
    return ok;
}

bool mesh_settings_power_load(FuriHalPowerIdle* idle, uint32_t* clock_mhz) {
    if((idle == NULL) || (clock_mhz == NULL)) {
        return false;
    }

    mesh_settings_lock();
    flipperone_radio_modem_DeviceSettings settings;
    const bool loaded = mesh_settings_decode_locked(&settings);
    mesh_settings_unlock();

    if(!loaded || !settings.has_power) {
        return false;
    }
    switch(settings.power.sleep) {
    case flipperone_radio_modem_PowerSleep_POWER_SLEEP_OFF:
        *idle = FuriHalPowerIdleOff;
        break;
    case flipperone_radio_modem_PowerSleep_POWER_SLEEP_DEEP:
        *idle = FuriHalPowerIdleDeep;
        break;
    default:
        *idle = FuriHalPowerIdleWfi;
        break;
    }
    *clock_mhz = settings.power.clock_mhz;
    return true;
}

bool mesh_settings_power_save(FuriHalPowerIdle idle, uint32_t clock_mhz) {
    if(get_core_num() != 0u) {
        return false;
    }

    mesh_settings_lock();
    flipperone_radio_modem_DeviceSettings settings;
    (void)mesh_settings_decode_locked(&settings);
    settings.version = MESH_SETTINGS_VERSION;
    settings.has_power = true;
    settings.power.sleep = (idle == FuriHalPowerIdleOff)  ? flipperone_radio_modem_PowerSleep_POWER_SLEEP_OFF :
                           (idle == FuriHalPowerIdleDeep) ? flipperone_radio_modem_PowerSleep_POWER_SLEEP_DEEP :
                                                            flipperone_radio_modem_PowerSleep_POWER_SLEEP_WFI;
    settings.power.clock_mhz = clock_mhz;
    const bool ok = mesh_settings_save_locked(&settings);
    mesh_settings_unlock();
    return ok;
}

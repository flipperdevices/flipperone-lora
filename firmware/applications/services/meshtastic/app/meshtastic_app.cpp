/**
 * @file meshtastic_app.cpp
 * @brief Meshtastic core 1 application glue
 *
 * The upstream Meshtastic firmware is compiled unmodified as a static
 * library.  Its normal Arduino setup()/loop() entry points are invoked on
 * core 1; hardware calls (GPIO, SPI, littlefs) reach core 0 through the mesh
 * backend IPC.  This file only supplies the RP2350 platform hooks that the
 * official RP2xxx platform layer would otherwise provide.
 */
#include <Arduino.h>
#include <mesh_backend/mesh_ipc.h>
#include <PowerFSM.h>
#include <mesh/RadioLibInterface.h>
#include <modules/NeighborInfoModule.h>
#include <modules/SerialModule.h>
#include <SerialConsole.h>
#include <mesh/MeshService.h>
#include <sleep.h>

#include <pico/unique_id.h>
#include <pico/time.h>
#include <hardware/sync.h>

extern void setup(void);
extern void loop(void);
void earlyInitVariant();

static bool meshtastic_initialized;

/* RadioInterface::init() subscribes its observers on every call; MeshRadio is its declared friend */
class MeshRadio {
public:
    static void unsubscribe(RadioInterface* radio) {
        radio->configChangedObserver.unobserve(&service->configChanged);
        radio->preflightSleepObserver.unobserve(&preflightSleep);
        radio->notifyDeepSleepObserver.unobserve(&notifyDeepSleep);
    }
};

extern "C" bool meshtastic_app_prepare(void) {
    return true;
}

extern "C" void meshtastic_app_run(void) {
    if(!meshtastic_initialized) {
        setup();
        meshtastic_initialized = true;
    } else {
        earlyInitVariant();
        if(RadioLibInterface::instance != NULL) {
            /* The firmware objects live in the shared heap across a core 1 stop;
             * only the radio hardware and its interface state have to be brought
             * back up after mesh_backend handed the modem over again. */
            MeshRadio::unsubscribe(RadioLibInterface::instance);
            (void)RadioLibInterface::instance->init();
        }
    }

    mesh_ipc_shared.core1_ready = 1;
    __dmb();
    mesh_ipc_call(MeshIpcOpCore1Ready, 0, 0, 0, NULL, NULL, 0, NULL, 0, NULL);

    bool host_was_connected = mesh_ipc_serial_host_connected();
    while(1) {
        mesh_ipc_poll();
        loop();
        yield();
        mesh_ipc_poll();

        /* port closed: end the session so packets stay queued for the next client */
        const bool host_connected = mesh_ipc_serial_host_connected();
        if(host_was_connected && !host_connected && console != NULL && console->isConnected()) {
            console->close();
        }
        host_was_connected = host_connected;
    }
}

extern "C" void meshtastic_app_cleanup(void) {
    mesh_ipc_shared.core1_ready = 0;
    __dmb();
}

/* ------------------------------------------------------------------------- *
 * Platform hooks (normally provided by src/platform/rp2xx0/main-rp2xx0.cpp)
 * ------------------------------------------------------------------------- */

void earlyInitVariant() {
    /* Radio front-end power, LNA, band filters and TX LED are owned by the
     * core 0 radio service; core 1 has no board GPIO to initialize. */
}

void rp2040Setup() {
    pico_unique_board_id_t id;
    pico_get_unique_board_id(&id);
    uint32_t seed = ((uint32_t)id.id[4] << 24) | ((uint32_t)id.id[5] << 16) |
                    ((uint32_t)id.id[6] << 8) | (uint32_t)id.id[7];
    seed ^= (uint32_t)time_us_32();
    if(seed == 0) {
        seed = 0x9E3779B9u;
    }
    randomSeed(seed);
}

void getMacAddr(uint8_t* dmac) {
    pico_unique_board_id_t id;
    pico_get_unique_board_id(&id);
    dmac[0] = id.id[2];
    dmac[1] = id.id[3];
    dmac[2] = id.id[4];
    dmac[3] = id.id[5];
    dmac[4] = id.id[6];
    dmac[5] = id.id[7];
}

void setBluetoothEnable(bool enable) {
    (void)enable;
}

void updateBatteryLevel(uint8_t level) {
    (void)level;
}

void enterDfuMode() {
    mesh_ipc_call(MeshIpcOpSystemReboot, 0, 0, 0, NULL, NULL, 0, NULL, 0, NULL);
}

void cpuDeepSleep(uint32_t msecs) {
    (void)msecs;
}

void powerHAL_init() {
}

void powerHAL_platformInit() {
}

bool powerHAL_isPowerLevelSafe() {
    return true;
}

bool powerHAL_isVBUSConnected() {
    return true;
}

/* With MESHTASTIC_EXCLUDE_POWER_FSM the fake FSM only carries serial state. */
FakeFsm powerFSM;
void PowerFSM_setup() {
}

/* Buzzer is not present on the radio module; keep the upstream call sites
 * linked without compiling the buzzer driver. */
void playBeep() {
}
void playLongBeep() {
}
void playStartMelody() {
}
void playShutdownMelody() {
}
void playGPSEnableBeep() {
}
void playGPSDisableBeep() {
}
void playComboTune() {
}
void play4ClickDown() {
}
void play4ClickUp() {
}
void playBoop() {
}
void playChirp() {
}
void playClick() {
}
void playLongPressLeadUp() {
}
bool playNextLeadUpNote() {
    return false;
}
void resetLeadUpSequence() {
}

/* Services not built for the headless radio module, kept as link stubs.
 * NeighborInfo is excluded from the modules list; NodeDB still guards a
 * pointer call on its reset path. */
NeighborInfoModule* neighborInfoModule = nullptr;
void NeighborInfoModule::resetNeighbors() {
}

bool SerialModule::isValidConfig(const meshtastic_ModuleConfig_SerialConfig& config) {
    (void)config;
    return true;
}

bool shouldWakeOnReceivedMessage() {
    return false;
}

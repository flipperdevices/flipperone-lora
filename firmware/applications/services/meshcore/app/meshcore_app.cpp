/**
 * @file meshcore_app.cpp
 * @brief MeshCore companion application: runs on core 1 over the Arduino shim
 *
 * The C++ object graph (DataStore, MyMesh, serial interfaces) is constructed
 * on core 0 before core 1 is launched.  Every hardware access goes through the
 * mesh backend IPC API to core 0; both cores share the single Furi heap
 * protected by a hardware spinlock (see mesh_backend/mesh_core1.c).
 */
#include <Arduino.h>
#include <LittleFS.h>
#include <Mesh.h>
#include <helpers/ArduinoSerialInterface.h>
#include <helpers/MultiSerialInterface.h>
#include <helpers/SimpleMeshTables.h>

#include "DataStore.h"
#include "MyMesh.h"
#include "target.h"
#include <mesh_backend/mesh_ipc.h>

#include "hardware/sync.h"

struct MeshApp {
    DataStore store;
    StdRNG fast_rng;
    SimpleMeshTables tables;
    MyMesh mesh;
    MultiSerialInterface interface_manager;
    ArduinoSerialInterface usb_serial_interface;

    MeshApp()
        : store(LittleFS, rtc_clock)
        , mesh(radio_driver, fast_rng, rtc_clock, tables, store) {
    }
};

static MeshApp* mesh_app;

static void meshcore_app_report_error(const char* message) {
    size_t len = strlen(message);
    if(len >= sizeof(mesh_ipc_shared.core1_message)) {
        len = sizeof(mesh_ipc_shared.core1_message) - 1;
    }
    memcpy(mesh_ipc_shared.core1_message, message, len);
    mesh_ipc_shared.core1_message[len] = '\0';
    mesh_ipc_shared.core1_error = 1;
    __dmb();
    mesh_ipc_call(MeshIpcOpCore1Error, 0, 0, 0, message, NULL, 0, NULL, 0, NULL);
}

extern "C" bool meshcore_app_prepare(void) {
    if(mesh_app != NULL) {
        return true;
    }
    mesh_app = new MeshApp();
    return mesh_app != NULL;
}

extern "C" void meshcore_app_run(void) {
    if(mesh_app == NULL) {
        meshcore_app_report_error("MeshCore app not prepared");
        while(1) {
            __wfi();
        }
    }

    /* Board pins and the receive front-end start in a known state; this is
     * the same step as MeshCore's companion_radio setup(). */
    board.begin();

    if(!radio_init()) {
        meshcore_app_report_error("radio init failed");
        while(1) {
            __wfi();
        }
    }

    mesh_app->fast_rng.begin(radio_driver.getRngSeed());

    if(!LittleFS.begin(true)) {
        meshcore_app_report_error("filesystem mount failed");
        while(1) {
            __wfi();
        }
    }

    mesh_app->store.begin();
    mesh_app->mesh.begin();

    mesh_app->usb_serial_interface.begin(Serial);
    (void)mesh_app->interface_manager.removeInterface(&mesh_app->usb_serial_interface);
    mesh_app->interface_manager.addInterface(InterfaceType::USB, &mesh_app->usb_serial_interface);
    mesh_app->mesh.startInterface(mesh_app->interface_manager);

    sensors.begin();
    board.onBootComplete();

    mesh_ipc_shared.core1_ready = 1;
    __dmb();
    mesh_ipc_call(MeshIpcOpCore1Ready, 0, 0, 0, NULL, NULL, 0, NULL, 0, NULL);

    while(1) {
        mesh_ipc_poll();
        mesh_app->mesh.loop();
        mesh_app->interface_manager.loop();
        sensors.loop();
        rtc_clock.tick();
        mesh_ipc_poll();
        if(!mesh_app->mesh.hasPendingWork() && (Serial.available() == 0)) {
            mesh_ipc_idle();
        }
    }
}

/* MeshApp stays allocated: MeshCore creates its clock and packet pool with new and never frees them */
extern "C" void meshcore_app_cleanup(void) {
    mesh_ipc_shared.core1_ready = 0;
    __dmb();
}

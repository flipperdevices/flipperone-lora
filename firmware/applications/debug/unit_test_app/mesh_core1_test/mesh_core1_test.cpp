#include "mesh_core1_test.h"
#include "../test_assert.h"

#include <Arduino.h>
#include <LittleFS.h>
#include <mesh_backend/mesh_backend.h>
#include <mesh_backend/mesh_ipc.h>

#include <furi.h>
#include <hardware/sync.h>
#include <stdlib.h>
#include <string.h>

#define TEST_MAGIC 0x5A17C0DEu

static volatile uint32_t test_core1_marker;
static volatile uint32_t test_ipc_ok;
static volatile uint32_t test_heap_ok;
static volatile uint32_t test_arduino_ok;
static volatile uint32_t test_fs_ok;
static volatile uint32_t test_fs_stage;
static volatile uint32_t test_fs_requested;
static volatile uint32_t test_cleanup_called;

namespace {

bool core1_run_fs_test(void) {
    bool ok = LittleFS.begin(true);
    if(!ok) {
        test_fs_stage = 2;
        return false;
    }

    /* The app sees "/" mapped to the shared filesystem root; files outside it
     * must not be visible, and the fixture file inside it must be visible. */
    if(!LittleFS.exists("/")) {
        ok = false;
        test_fs_stage = 21;
    }
    if(LittleFS.exists("/outside.txt")) {
        ok = false;
        test_fs_stage = 22;
    }
    if(!LittleFS.exists("/inside.txt")) {
        ok = false;
        test_fs_stage = 23;
    }
    if(LittleFS.exists("/../outside.txt")) {
        ok = false;
        test_fs_stage = 24;
    }

    /* format() must clear only this app's root, not the shared partition. */
    if(!LittleFS.format()) {
        ok = false;
        test_fs_stage = 25;
    }
    if(LittleFS.exists("/inside.txt")) {
        ok = false;
        test_fs_stage = 26;
    }

    const char message[] = "hello fs ipc";
    const size_t message_len = sizeof(message) - 1U;
    {
        File marker = LittleFS.open("/mapped_marker.tmp", "w");
        if(!marker) {
            ok = false;
            test_fs_stage = 27;
        } else if(marker.write((const uint8_t*)"mapped", 6U) != 6U) {
            ok = false;
            test_fs_stage = 28;
        }
        marker.close();
    }

    File file = LittleFS.open("/unittest.tmp", "w");
    if(!file) {
        test_fs_stage = 3;
        return false;
    }
    size_t written = file.write((const uint8_t*)message, message_len);
    file.close();
    if(written != message_len) {
        test_fs_stage = 4;
        return false;
    }

    file = LittleFS.open("/unittest.tmp", "r");
    if(!file) {
        test_fs_stage = 5;
        return false;
    }

    char buf[32] = {0};
    int read_count = file.read((uint8_t*)buf, sizeof(buf));
    if((read_count != (int)message_len) || (memcmp(buf, message, message_len) != 0)) {
        test_fs_stage = 6;
        file.close();
        return false;
    }
    if(file.size() != message_len) {
        ok = false;
        test_fs_stage = 7;
    }
    if(!file.seek(6) || (file.position() != 6U)) {
        ok = false;
        test_fs_stage = 8;
    }
    if(file.available() != (int)(message_len - 6U)) {
        ok = false;
        test_fs_stage = 9;
    }
    if(file.peek() != 'f') {
        ok = false;
        test_fs_stage = 10;
    }
    uint8_t two[2] = {0};
    if((file.read(two, sizeof(two)) != 2) || (two[0] != 'f') || (two[1] != 's')) {
        ok = false;
        test_fs_stage = 11;
    }
    file.close();

    if(!LittleFS.mkdir("/unittest_dir")) {
        ok = false;
        test_fs_stage = 12;
    }
    if(!LittleFS.mkdir("/unittest_dir/sub")) {
        ok = false;
        test_fs_stage = 13;
    }

    File dir = LittleFS.open("/unittest_dir", "r");
    bool found_sub = false;
    if(!dir || !dir.isDirectory()) {
        ok = false;
        test_fs_stage = 14;
    } else {
        File entry = dir.openNextFile();
        while(entry) {
            if(strcmp(entry.name(), "sub") == 0) {
                found_sub = true;
            }
            entry = dir.openNextFile();
        }
        dir.close();
        if(!found_sub) {
            ok = false;
            test_fs_stage = 15;
        }
    }

    if(!LittleFS.rename("/unittest.tmp", "/unittest_moved.tmp")) {
        ok = false;
        test_fs_stage = 30;
    }
    if(LittleFS.exists("/unittest.tmp") || !LittleFS.exists("/unittest_moved.tmp")) {
        ok = false;
        test_fs_stage = 31;
    }
    if(!LittleFS.remove("/unittest_moved.tmp")) {
        ok = false;
        test_fs_stage = 32;
    }
    if(LittleFS.exists("/unittest_moved.tmp")) {
        ok = false;
        test_fs_stage = 33;
    }
    if(!LittleFS.remove("/unittest_dir/sub")) {
        ok = false;
        test_fs_stage = 17;
    }
    if(!LittleFS.remove("/unittest_dir")) {
        ok = false;
        test_fs_stage = 18;
    }
    if(LittleFS.exists("/unittest.tmp")) {
        ok = false;
        test_fs_stage = 19;
    }

    FSInfo info;
    if(!LittleFS.info(info) || (info.totalBytes == 0U) || (info.usedBytes > info.totalBytes)) {
        ok = false;
        test_fs_stage = 20;
    }

    /* Best-effort cleanup even when an earlier check failed. */
    (void)LittleFS.remove("/unittest.tmp");
    (void)LittleFS.remove("/unittest_moved.tmp");
    (void)LittleFS.remove("/unittest_dir/sub");
    (void)LittleFS.remove("/unittest_dir");

    return ok;
}

void test_app_run(void) {
    uint32_t start = millis();
    delay(2);
    uint32_t elapsed = millis() - start;
    test_arduino_ok = ((elapsed >= 1U) && (elapsed < 1000U)) ? 1U : 0U;

    int32_t ping = mesh_ipc_call(
        MeshIpcOpPing, 0x12345678, 0, 0, NULL, NULL, 0, NULL, 0, NULL);
    test_ipc_ok = (ping == 0) ? 1U : 0U;

    bool heap_ok = false;
    uint8_t* block = (uint8_t*)malloc(256);
    if(block != NULL) {
        memset(block, 0xA5, 256);
        heap_ok = (block[0] == 0xA5U) && (block[255] == 0xA5U);
        free(block);
    }
    test_heap_ok = heap_ok ? 1U : 0U;

    if(test_fs_requested != 0U) {
        test_fs_stage = 0;
        test_fs_ok = core1_run_fs_test() ? 1U : (0x100U + test_fs_stage);
    }

    test_core1_marker = TEST_MAGIC;
    __dmb();
    (void)mesh_ipc_call(MeshIpcOpCore1Ready, 0, 0, 0, NULL, NULL, 0, NULL, 0, NULL);

    while(1) {
        mesh_ipc_poll();
    }
}

bool test_app_prepare(void) {
    test_core1_marker = 0;
    test_ipc_ok = 0;
    test_heap_ok = 0;
    test_arduino_ok = 0;
    test_fs_ok = 0;
    test_fs_stage = 0;
    test_cleanup_called = 0;
    return true;
}

void test_app_cleanup(void) {
    test_cleanup_called = 1;
}

const MeshBackendApp test_app = {
    .name = "core1-test",
    .fs_root = "/unittest",
    .uses_radio = false,
    .prepare = test_app_prepare,
    .run = test_app_run,
    .cleanup = test_app_cleanup,
};

bool run_test_app(bool request_fs) {
    MeshBackend* backend = (MeshBackend*)furi_record_open(RECORD_MESH_BACKEND);
    bool ok = !mesh_backend_service_is_active(backend);

    if(ok) {
        test_fs_requested = request_fs ? 1U : 0U;
        ok = mesh_backend_service_start(backend, &test_app);
    }

    if(ok) {
        uint32_t start = furi_get_tick();
        while(!mesh_backend_service_is_ready(backend) && ((furi_get_tick() - start) < 3000U)) {
            furi_delay_ms(5);
        }
        ok = mesh_backend_service_is_ready(backend);
    }

    if(mesh_backend_service_is_active(backend)) {
        if(!mesh_backend_service_stop(backend)) {
            ok = false;
        }
    }

    furi_record_close(RECORD_MESH_BACKEND);
    return ok;
}

bool write_local_file(const char* path, const char* text) {
    File file = LittleFS.open(path, "w");
    if(!file) {
        return false;
    }
    size_t len = strlen(text);
    size_t written = file.write((const uint8_t*)text, len);
    file.close();
    return written == len;
}

void cleanup_root_fixture(void) {
    (void)LittleFS.remove("/unittest/mapped_marker.tmp");
    (void)LittleFS.remove("/unittest/inside.txt");
    (void)LittleFS.remove("/unittest/unittest.tmp");
    (void)LittleFS.remove("/unittest/unittest_moved.tmp");
    (void)LittleFS.remove("/unittest/unittest_dir/sub");
    (void)LittleFS.remove("/unittest/unittest_dir");
    (void)LittleFS.remove("/outside.txt");
    (void)LittleFS.remove("/unittest");
}

bool prepare_root_fixture(void) {
    if(!LittleFS.begin(true)) {
        return false;
    }
    cleanup_root_fixture();
    if(!LittleFS.mkdir("/unittest")) {
        return false;
    }
    if(!write_local_file("/unittest/inside.txt", "inside")) {
        return false;
    }
    return write_local_file("/outside.txt", "outside");
}

} // namespace

MU_TEST(test_second_core_runs_arduino_ipc_and_heap) {
    if(mesh_backend_is_active()) {
        return; /* never disturb a running protocol */
    }

    ASSERT_TRUE(run_test_app(false));
    ASSERT_EQ_INT(test_core1_marker, (int)TEST_MAGIC);
    ASSERT_EQ_INT(test_ipc_ok, 1);
    ASSERT_EQ_INT(test_heap_ok, 1);
    ASSERT_EQ_INT(test_arduino_ok, 1);
    ASSERT_EQ_INT(test_cleanup_called, 1);
}

MU_TEST(test_second_core_fs_ipc_and_littlefs) {
    if(mesh_backend_is_active()) {
        return; /* never disturb a running protocol */
    }

    ASSERT_TRUE(prepare_root_fixture());
    bool started = run_test_app(true);
    bool mapped_marker = LittleFS.exists("/unittest/mapped_marker.tmp");
    bool not_at_partition_root = !LittleFS.exists("/mapped_marker.tmp");
    bool outside_preserved = LittleFS.exists("/outside.txt");
    bool inside_cleared = !LittleFS.exists("/unittest/inside.txt");
    cleanup_root_fixture();

    ASSERT_TRUE(started);
    ASSERT_EQ_INT(test_core1_marker, (int)TEST_MAGIC);
    ASSERT_EQ_INT(test_ipc_ok, 1);
    ASSERT_EQ_INT(test_heap_ok, 1);
    ASSERT_EQ_INT(test_arduino_ok, 1);
    ASSERT_EQ_INT(test_fs_ok, 1);
    ASSERT_EQ_INT(test_cleanup_called, 1);
    ASSERT_TRUE(mapped_marker);
    ASSERT_TRUE(not_at_partition_root);
    ASSERT_TRUE(outside_preserved);
    ASSERT_TRUE(inside_cleared);
}

MU_TEST_SUITE(mesh_core1_suite) {
    MU_RUN_TEST(test_second_core_runs_arduino_ipc_and_heap);
    MU_RUN_TEST(test_second_core_fs_ipc_and_littlefs);
}

extern "C" int run_mesh_core1_test(void) {
    MU_RUN_SUITE(mesh_core1_suite);
    return MU_EXIT_CODE;
}

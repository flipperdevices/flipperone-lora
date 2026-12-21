#include "arduino_test.h"
#include "../test_assert.h"

#include <Arduino.h>
#include <ArduinoJson.h>
#include <ErriezCRC32.h>
#include <RTClib.h>
#include <mesh_backend/mesh_backend.h>
#include <mesh_backend/mesh_ipc.h>

#include <string.h>

namespace {

class CapturePrint : public Print {
public:
    CapturePrint() {
        _buf[0] = '\0';
        _len = 0;
    }

    size_t write(uint8_t b) override {
        if(_len + 1U < sizeof(_buf)) {
            _buf[_len++] = (char)b;
            _buf[_len] = '\0';
            return 1;
        }
        return 0;
    }

    const char* data() const {
        return _buf;
    }

private:
    char _buf[192];
    size_t _len;
};

class MemoryStream : public Stream {
public:
    MemoryStream(const char* data)
        : _data(data)
        , _len(strlen(data))
        , _pos(0) {
    }

    size_t write(uint8_t) override {
        return 0;
    }

    int available() override {
        return (_pos < _len) ? (int)(_len - _pos) : 0;
    }

    int read() override {
        return (_pos < _len) ? (int)(uint8_t)_data[_pos++] : -1;
    }

    int peek() override {
        return (_pos < _len) ? (int)(uint8_t)_data[_pos] : -1;
    }

private:
    const char* _data;
    size_t _len;
    size_t _pos;
};

} // namespace

MU_TEST(test_arduino_print_formatting) {
    CapturePrint p;
    p.print('=');
    p.print(42);
    p.print(' ');
    p.print(255, HEX);
    p.print(' ');
    p.print(-7);
    p.println();
    ASSERT_TRUE(strcmp(p.data(), "=42 FF -7\r\n") == 0);

    CapturePrint q;
    q.printf("%s:%d", "v", 9);
    ASSERT_TRUE(strcmp(q.data(), "v:9") == 0);
}

MU_TEST(test_arduino_string_operations) {
    String s("ab");
    s += "cd";
    ASSERT_EQ_INT(s.length(), 4);
    ASSERT_TRUE(strcmp(s.c_str(), "abcd") == 0);

    String t = s + 5;
    ASSERT_TRUE(strcmp(t.c_str(), "abcd5") == 0);

    String u = String("x") + String("y");
    ASSERT_TRUE(strcmp(u.c_str(), "xy") == 0);
    ASSERT_TRUE(s == "abcd");
    ASSERT_TRUE(s != "ab");
    ASSERT_TRUE(!s.isEmpty());

    String empty;
    ASSERT_TRUE(empty.isEmpty());
    empty += 'z';
    ASSERT_EQ_INT(empty.length(), 1);
}

MU_TEST(test_arduino_string_extended) {
    String s("  Hello_Mesh  ");
    s.trim();
    ASSERT_TRUE(s == "Hello_Mesh");
    ASSERT_TRUE(s.startsWith("Hello"));
    ASSERT_TRUE(s.startsWith(String("Hello")));
    ASSERT_TRUE(s.endsWith("Mesh"));
    ASSERT_TRUE(s.endsWith(String("_Mesh")));
    ASSERT_EQ_INT(s.indexOf('_'), 5);
    ASSERT_EQ_INT(s.indexOf("Mesh"), 6);
    ASSERT_TRUE(s.substring(6) == "Mesh");
    ASSERT_TRUE(s.substring(6, 8) == "Me");
    s.toLowerCase();
    ASSERT_TRUE(s == "hello_mesh");
    s.toUpperCase();
    ASSERT_TRUE(s == "HELLO_MESH");

    String n("123");
    ASSERT_EQ_INT(n.toInt(), 123);
    n.remove(1, 1);
    ASSERT_TRUE(n == "13");
    n.replace("3", "7");
    ASSERT_TRUE(n == "17");
}

MU_TEST(test_arduino_crc32) {
    const char* vector = "123456789";
    ASSERT_TRUE(crc32Buffer(vector, strlen(vector)) == 0xCBF43926u);
    ASSERT_TRUE(crc32Buffer("", 0) == 0x00000000u);
}

MU_TEST(test_arduino_print_string) {
    CapturePrint p;
    String s("abc");
    p.print(s);
    p.print(' ');
    p.println(s);
    ASSERT_TRUE(strcmp(p.data(), "abc abc\r\n") == 0);
}

MU_TEST(test_arduino_helpers_and_random) {
    char buf[32];
    ASSERT_TRUE(strcmp(ltoa(-123, buf, 10), "-123") == 0);
    ASSERT_TRUE(strcmp(ultoa(255, buf, 16), "ff") == 0);
    ASSERT_EQ_INT(map(5, 0, 10, 0, 100), 50);
    ASSERT_EQ_INT(constrain(150, 0, 100), 100);
    ASSERT_EQ_INT(constrain(-5, 0, 100), 0);
    ASSERT_EQ_INT(max((u_int32_t)(100 * 2.0), (u_int32_t)100), 200);
    ASSERT_EQ_INT(min((u_int32_t)7, (u_int32_t)3), 3);

    randomSeed(123);
    long r1 = random(1000);
    randomSeed(123);
    long r2 = random(1000);
    ASSERT_EQ_INT(r1, r2);
    ASSERT_TRUE(r1 >= 0 && r1 < 1000);
    long r3 = random(5, 10);
    ASSERT_TRUE(r3 >= 5 && r3 < 10);
}

MU_TEST(test_arduino_time_and_streams) {
    unsigned long start = millis();
    delay(2);
    unsigned long elapsed = millis() - start;
    ASSERT_TRUE(elapsed >= 1 && elapsed < 1000);

    unsigned long us = micros();
    delayMicroseconds(100);
    ASSERT_TRUE((unsigned long)(micros() - us) >= 50);

    MemoryStream stream("abc");
    ASSERT_EQ_INT(stream.available(), 3);
    ASSERT_EQ_INT(stream.peek(), 'a');
    uint8_t buf[4] = {0};
    ASSERT_EQ_INT(stream.readBytes(buf, 2), 2);
    ASSERT_EQ_MEM(buf, "ab", 2);
    ASSERT_EQ_INT(stream.readBytes(buf + 2, 1), 1);
    ASSERT_EQ_INT(buf[2], 'c');
    ASSERT_EQ_INT(stream.available(), 0);
}

MU_TEST(test_arduino_serial_ipc_bridge) {
    if(mesh_backend_is_active()) {
        return; /* never disturb a running protocol */
    }

    mesh_ipc_reset();
    ASSERT_EQ_INT(Serial.available(), 0);
    ASSERT_EQ_INT(Serial.peek(), -1);
    ASSERT_EQ_INT(Serial.read(), -1);

    const uint8_t rx[2] = {'x', 'y'};
    ASSERT_EQ_INT(mesh_ipc_ring_write(&mesh_ipc_shared.h2m, rx, sizeof(rx)), 2);
    ASSERT_EQ_INT(Serial.available(), 2);
    ASSERT_EQ_INT(Serial.peek(), 'x');
    ASSERT_EQ_INT(Serial.read(), 'x');
    ASSERT_EQ_INT(Serial.read(), 'y');
    ASSERT_EQ_INT(Serial.available(), 0);

    const uint8_t tx[2] = {'o', 'k'};
    ASSERT_EQ_INT(Serial.write(tx, sizeof(tx)), 2);
    ASSERT_EQ_INT(mesh_ipc_ring_available(&mesh_ipc_shared.m2h), 2);
    uint8_t out[2] = {0};
    ASSERT_EQ_INT(mesh_ipc_ring_read(&mesh_ipc_shared.m2h, out, sizeof(out)), 2);
    ASSERT_EQ_MEM(out, tx, sizeof(tx));
}

MU_TEST(test_arduino_json_stub) {
    JsonObject object;
    object["telemetry"] = 42;
    JsonVariant variant;
    variant = String("value");
    ASSERT_EQ_INT(variant.to<int>(), 0);

    JsonArray array;
    JsonVariant element = array.add<JsonVariant>();
    element = 7;
    ASSERT_EQ_INT(element.to<int>(), 0);
}

MU_TEST(test_arduino_bus_stubs) {
    SPI.begin();
    SPI.beginTransaction(SPISettings(1000000, MSBFIRST, SPI_MODE0));
    ASSERT_EQ_INT(SPI.transfer(0x55), 0);
    uint8_t data[2] = {1, 2};
    SPI.transfer(data, sizeof(data));
    SPI.endTransaction();
    SPI.end();

    Wire.begin();
    ASSERT_EQ_INT(Wire.endTransmission(), 4);
    ASSERT_EQ_INT(Wire.available(), 0);
    ASSERT_EQ_INT(Wire.read(), -1);
}

MU_TEST_SUITE(arduino_suite) {
    MU_RUN_TEST(test_arduino_print_formatting);
    MU_RUN_TEST(test_arduino_string_operations);
    MU_RUN_TEST(test_arduino_string_extended);
    MU_RUN_TEST(test_arduino_crc32);
    MU_RUN_TEST(test_arduino_print_string);
    MU_RUN_TEST(test_arduino_helpers_and_random);
    MU_RUN_TEST(test_arduino_time_and_streams);
    MU_RUN_TEST(test_arduino_serial_ipc_bridge);
    MU_RUN_TEST(test_arduino_json_stub);
    MU_RUN_TEST(test_arduino_bus_stubs);
}

extern "C" int run_arduino_test(void) {
    MU_RUN_SUITE(arduino_suite);
    return MU_EXIT_CODE;
}

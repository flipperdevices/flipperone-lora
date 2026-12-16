#include "../test_assert.h"

#include <mesh_backend/mesh_backend.h>
#include <mesh_backend/mesh_ipc.h>

#include <string.h>

MU_TEST(test_ring_empty_and_roundtrip) {
    MeshIpcRing ring;
    memset(&ring, 0, sizeof(ring));
    mesh_ipc_ring_reset(&ring);

    ASSERT_EQ_INT(mesh_ipc_ring_available(&ring), 0);
    ASSERT_EQ_INT(mesh_ipc_ring_space(&ring), MESH_IPC_RING_SIZE);

    uint8_t data[32];
    for(size_t i = 0; i < sizeof(data); i++) data[i] = (uint8_t)(i + 1U);
    ASSERT_EQ_INT(mesh_ipc_ring_write(&ring, data, sizeof(data)), sizeof(data));
    ASSERT_EQ_INT(mesh_ipc_ring_available(&ring), sizeof(data));
    ASSERT_EQ_INT(mesh_ipc_ring_space(&ring), MESH_IPC_RING_SIZE - sizeof(data));

    uint8_t out[sizeof(data)];
    memset(out, 0, sizeof(out));
    ASSERT_EQ_INT(mesh_ipc_ring_read(&ring, out, sizeof(out)), sizeof(out));
    ASSERT_EQ_MEM(out, data, sizeof(data));
    ASSERT_EQ_INT(mesh_ipc_ring_available(&ring), 0);
}

MU_TEST(test_ring_wraparound_and_clamping) {
    MeshIpcRing ring;
    memset(&ring, 0, sizeof(ring));
    mesh_ipc_ring_reset(&ring);

    uint8_t fill[MESH_IPC_RING_SIZE];
    for(size_t i = 0; i < sizeof(fill); i++) fill[i] = (uint8_t)i;
    ASSERT_EQ_INT(mesh_ipc_ring_write(&ring, fill, sizeof(fill)), MESH_IPC_RING_SIZE);
    ASSERT_EQ_INT(mesh_ipc_ring_write(&ring, fill, 1), 0);
    ASSERT_EQ_INT(mesh_ipc_ring_available(&ring), MESH_IPC_RING_SIZE);

    uint8_t part[100];
    ASSERT_EQ_INT(mesh_ipc_ring_read(&ring, part, sizeof(part)), sizeof(part));
    ASSERT_EQ_MEM(part, fill, sizeof(part));

    /* Write across the physical end of the ring. */
    uint8_t more[100];
    for(size_t i = 0; i < sizeof(more); i++) more[i] = (uint8_t)(0x80U + i);
    ASSERT_EQ_INT(mesh_ipc_ring_write(&ring, more, sizeof(more)), sizeof(more));

    /* Drain the rest of the original data and check the wrap data. */
    uint8_t drain[MESH_IPC_RING_SIZE];
    size_t expected = MESH_IPC_RING_SIZE - sizeof(part) + sizeof(more);
    ASSERT_EQ_INT(mesh_ipc_ring_available(&ring), expected);
    ASSERT_EQ_INT(mesh_ipc_ring_read(&ring, drain, sizeof(drain)), expected);
    ASSERT_EQ_MEM(drain, fill + sizeof(part), MESH_IPC_RING_SIZE - sizeof(part));
    ASSERT_EQ_MEM(drain + MESH_IPC_RING_SIZE - sizeof(part), more, sizeof(more));

    /* Reading more than available only returns what is there. */
    ASSERT_EQ_INT(mesh_ipc_ring_read(&ring, drain, sizeof(drain)), 0);
}

MU_TEST(test_ipc_reset_clears_shared_state) {
    if(mesh_backend_is_active()) {
        return; /* never disturb a running protocol */
    }

    mesh_ipc_shared.mailbox.req_seq = 7;
    mesh_ipc_shared.mailbox.result = 42;
    mesh_ipc_shared.mailbox.path[0] = 'x';
    mesh_ipc_shared.radio_irq_seq = 9;
    mesh_ipc_shared.core1_error = 1;
    mesh_ipc_shared.core1_message[0] = 'e';
    mesh_ipc_ring_write(&mesh_ipc_shared.h2m, (const uint8_t*)"abc", 3);
    mesh_ipc_ring_write(&mesh_ipc_shared.m2h, (const uint8_t*)"def", 3);

    mesh_ipc_reset();

    ASSERT_EQ_INT(mesh_ipc_shared.mailbox.req_seq, 0);
    ASSERT_EQ_INT(mesh_ipc_shared.mailbox.result, 0);
    ASSERT_EQ_INT(mesh_ipc_shared.mailbox.path[0], 0);
    ASSERT_EQ_INT(mesh_ipc_shared.radio_irq_seq, 0);
    ASSERT_EQ_INT(mesh_ipc_shared.core1_error, 0);
    ASSERT_EQ_INT(mesh_ipc_shared.core1_message[0], 0);
    ASSERT_EQ_INT(mesh_ipc_ring_available(&mesh_ipc_shared.h2m), 0);
    ASSERT_EQ_INT(mesh_ipc_ring_available(&mesh_ipc_shared.m2h), 0);
}

MU_TEST(test_mailbox_struct_bounds) {
    /* Every radio/FS mailbox payload must fit in one IPC frame. */
    ASSERT_TRUE(sizeof(MeshRadioParams) <= MESH_IPC_DATA_MAX);
    ASSERT_TRUE(sizeof(MeshRadioRxPacket) <= MESH_IPC_DATA_MAX);
    ASSERT_TRUE(MESH_RADIO_MAX_PAYLOAD <= MESH_IPC_DATA_MAX);
    ASSERT_TRUE(MESH_IPC_PATH_MAX <= MESH_IPC_DATA_MAX);
}

MU_TEST_SUITE(ipc_suite) {
    MU_RUN_TEST(test_ring_empty_and_roundtrip);
    MU_RUN_TEST(test_ring_wraparound_and_clamping);
    MU_RUN_TEST(test_ipc_reset_clears_shared_state);
    MU_RUN_TEST(test_mailbox_struct_bounds);
}

int run_ipc_test(void) {
    MU_RUN_SUITE(ipc_suite);
    return MU_EXIT_CODE;
}

#include "meshtastic_test.h"
#include "../test_assert.h"

#include <meshtastic/meshtastic.h>
#include <string.h>

MU_TEST(test_meshtastic_service_descriptor) {
    ASSERT_TRUE(meshtastic_service_app.name != NULL);
    ASSERT_TRUE(strcmp(meshtastic_service_app.name, "Meshtastic") == 0);
    ASSERT_TRUE(meshtastic_service_app.fs_root != NULL);
    ASSERT_TRUE(strcmp(meshtastic_service_app.fs_root, "/meshtastic") == 0);
    ASSERT_TRUE(meshtastic_service_app.uses_radio);
    ASSERT_TRUE(meshtastic_service_app.prepare != NULL);
    ASSERT_TRUE(meshtastic_service_app.run != NULL);
    ASSERT_TRUE(meshtastic_service_app.cleanup != NULL);
}

MU_TEST_SUITE(meshtastic_suite) {
    MU_RUN_TEST(test_meshtastic_service_descriptor);
}

extern "C" int run_meshtastic_test(void) {
    MU_RUN_SUITE(meshtastic_suite);
    return MU_EXIT_CODE;
}

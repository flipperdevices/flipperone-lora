# Generated Cmake Pico project file

cmake_minimum_required(VERSION 3.13)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

set(FIRMWARE_TARGET 150 CACHE STRING "Firmware target number")
set(FIRMWARE_ORIGIN "Official" CACHE STRING "Firmware origin")
set(TARGET_HARDWARE "f${FIRMWARE_TARGET}")

# Initialise pico_sdk from installed location
# (note this can come from environment, CMake cache etc)

# == DO NOT EDIT THE FOLLOWING LINES for the Raspberry Pi Pico VS Code Extension to work ==
if(WIN32)
    set(USERHOME $ENV{USERPROFILE})
else()
    set(USERHOME $ENV{HOME})
endif()
set(sdkVersion 2.2.0)
set(toolchainVersion 14_2_Rel1)
set(picotoolVersion 2.2.0-a4)
set(picoVscode ${USERHOME}/.pico-sdk/cmake/pico-vscode.cmake)
if (EXISTS ${picoVscode})
    include(${picoVscode})
endif()
# ====================================================================================

# TODO: custom board with RP2350_B_
set(PICO_BOARD pico2 CACHE STRING "Board type")
# The radio module carries a 2 MB QSPI flash (pico2 defaults to 4 MB).
set(PICO_FLASH_SIZE_BYTES 2097152 CACHE STRING "Flash size in bytes")
set(TINYUSB_OPT_OS OPT_OS_FREERTOS CACHE STRING "TinyUSB OS option")
set(LOG 0 CACHE STRING "TinyUSB debug level (used by tinyusb family.cmake)")

# Pull in Raspberry Pi Pico SDK (must be before project)
include("lib/sdk/pico_sdk_import.cmake")

project(flipperone_radio_modem C CXX ASM)

# Initialise the Raspberry Pi Pico SDK
pico_sdk_init()

# Enable warnings and treat as errors
add_compile_options(-fno-strict-aliasing)
add_compile_options(-Werror -Wall)

# FreeRTOS has some warnings that we need to disable for now
# TODO: disable these only for FreeRTOS files, not the whole project
add_compile_options(-Wno-unused-variable)
add_compile_options(-Wno-unused-but-set-variable)

# clay.c has some warnings also
add_compile_options(-Wno-unknown-pragmas)

# Add executable. Default name is the project name, version 0.1
file(GLOB_RECURSE SOURCES
    "lib/corelibs/lib/furi/*.c*"
    "lib/corelibs/lib/furi/core/*.c*"
    "lib/corelibs/lib/version/*.c*"
    "lib/toolbox/*.c*"
    "targets/${TARGET_HARDWARE}/furi_hal/*.c*"
    "targets/${TARGET_HARDWARE}/furi_bsp/*.c*"
    "lib/tusb/*.c*"
    "lib/arduino/*.c*"
    "applications/*.c"
    "applications/main/*.c"
    "applications/services/*.c"
    "applications/services/*.cpp"
    "applications/debug/unit_test_app/*.c*"
    "targets/${TARGET_HARDWARE}/src/*.c*"
)

add_executable(${PROJECT_NAME}
    ${SOURCES}
)

include(lib/corelibs/lib/version/CMakeLists.txt)

target_compile_definitions(${PROJECT_NAME} PRIVATE
    PICO_DEFAULT_UART_TX_PIN=0
    PICO_DEFAULT_UART_RX_PIN=1
    PICO_DEFAULT_UART_BAUD_RATE=230400
    PARAM_ASSERTIONS_ENABLE_ALL=1
    USE_PRINTF
    USE_DBG_PRINTF
    PICO_USE_MALLOC_MUTEX=0
    # Set PICO_FLASH_ASSUME_CORE1_SAFE=0: core 1 runs mesh protocol code from
    # XIP flash, so flash safety uses the coordinated core 1 pause implemented
    # in applications/services/mesh_backend/mesh_flash_safety.c instead.
    PICO_FLASH_ASSUME_CORE1_SAFE=0
    #PICO_USE_SW_SPIN_LOCKS=0
)

# Route newlib's reentrant allocators (_malloc_r and friends) to the Furi heap.
# pico_malloc only wraps malloc/free/calloc/realloc. Newlib internal users
# (stdio buffering via __smakebuf_r, %f formatting via _dtoa_r, strdup, fopen,
# etc.) go through the _r variants, which otherwise fall back to _sbrk over
# the .heap section that overlaps the start of the Furi heap. memmgr.c already
# provides __wrap__malloc_r/__wrap__free_r/__wrap__calloc_r/__wrap__realloc_r.
# Newlib reentrant allocators (_malloc_r and friends) and pico_malloc's
# malloc/free/calloc/realloc wrappers all end up in the Furi heap through
# pvPortMalloc/vPortFree.  Both cores share that single Furi heap; wrappers in
# mesh_core1.c serialize it with a hardware spinlock and skip FreeRTOS
# scheduler calls on core 1.  The introspection entry points that walk the
# free list take the same lock as alloc/free.
target_link_options(${PROJECT_NAME} PRIVATE
    "LINKER:--wrap=_malloc_r"
    "LINKER:--wrap=_free_r"
    "LINKER:--wrap=_calloc_r"
    "LINKER:--wrap=_realloc_r"
    "LINKER:--wrap=pvPortMalloc"
    "LINKER:--wrap=vPortFree"
    "LINKER:--wrap=vTaskSuspendAll"
    "LINKER:--wrap=xTaskResumeAll"
    "LINKER:--wrap=furi_thread_get_current_id"
    "LINKER:--wrap=memmgr_heap_get_max_free_block"
    "LINKER:--wrap=memmgr_heap_printf_free_blocks"
)

pico_set_program_name(${PROJECT_NAME} "${PROJECT_NAME}")
pico_set_program_version(${PROJECT_NAME} "0.1")

# Modify the below lines to enable/disable output over UART/USB
pico_enable_stdio_uart(${PROJECT_NAME} 0)
pico_enable_stdio_usb(${PROJECT_NAME} 0)

# Mesh protocol backend and the generic Arduino compatibility shim
set(MESH_BACKEND_DIR ${CMAKE_CURRENT_LIST_DIR}/applications/services/mesh_backend)
set(ARDUINO_DIR ${CMAKE_CURRENT_LIST_DIR}/lib/arduino)

# MeshCore protocol service: upstream submodule and its dependencies
set(MESHCORE_DIR ${CMAKE_CURRENT_LIST_DIR}/lib/meshcore)
set(LITTLEFS_DIR ${CMAKE_CURRENT_LIST_DIR}/lib/littlefs)
set(CAYENNE_DIR ${CMAKE_CURRENT_LIST_DIR}/lib/cayennelpp)
set(BASE64_DIR ${CMAKE_CURRENT_LIST_DIR}/lib/base64)
set(CRYPTO_DIR ${CMAKE_CURRENT_LIST_DIR}/lib/crypto)

set(MESHCORE_APP_DIR ${CMAKE_CURRENT_LIST_DIR}/applications/services/meshcore/app)

set(MESHCORE_COMPILE_DEFINITIONS
    RP2040_PLATFORM=1
    ARDUINO=10819
    ARDUINO_ARCH_RP2040=1
    P_LORA_NSS=13
    P_LORA_SCLK=10
    P_LORA_MOSI=11
    P_LORA_MISO=12
    P_LORA_DIO_1=5
    P_LORA_BUSY=4
    P_LORA_RESET=2
    P_LORA_FE_EN=6
    P_LORA_LNA_EN=7
    P_LORA_FILTER_A=9
    P_LORA_FILTER_B=8
    P_LORA_TX_LED=15
    SX126X_DIO2_AS_RF_SWITCH=true
    SX126X_DIO3_TCXO_VOLTAGE=1.8f
    SX126X_CURRENT_LIMIT=140
    SX126X_RX_BOOSTED_GAIN=1
    SX126X_REGISTER_PATCH=1
    LORA_FREQ=869.618f
    LORA_BW=62.5f
    LORA_SF=8
    LORA_CR=5
    LORA_TX_POWER=22
    MAX_CONTACTS=100
    MAX_GROUP_CHANNELS=8
    ENABLE_USB_INTERFACE=1
    DISABLE_POWERSAVE=1
)

set(MESHCORE_INCLUDE_DIRS
    ${MESHCORE_APP_DIR}
    ${ARDUINO_DIR}
    ${MESHCORE_DIR}/src
    ${MESHCORE_DIR}/examples/companion_radio
    ${MESHCORE_DIR}/lib/ed25519
    ${LITTLEFS_DIR}
    ${CAYENNE_DIR}/src
    ${BASE64_DIR}/src
    ${CRYPTO_DIR}/libraries/Crypto
    ${CMAKE_CURRENT_LIST_DIR}/targets/${TARGET_HARDWARE}/config
    ${CMAKE_CURRENT_LIST_DIR}/lib/drivers
    ${CMAKE_CURRENT_LIST_DIR}/applications/services
    ${CMAKE_CURRENT_LIST_DIR}/applications/services/meshcore
    ${CMAKE_CURRENT_LIST_DIR}/lib/corelibs/lib/furi
    ${CMAKE_CURRENT_LIST_DIR}/lib/corelibs/lib
    ${CMAKE_CURRENT_LIST_DIR}/lib
)

set(MESHCORE_LIB_SOURCES
    ${MESHCORE_DIR}/src/Utils.cpp
    ${MESHCORE_DIR}/src/Packet.cpp
    ${MESHCORE_DIR}/src/Identity.cpp
    ${MESHCORE_DIR}/src/Dispatcher.cpp
    ${MESHCORE_DIR}/src/Mesh.cpp
    ${MESHCORE_DIR}/src/helpers/StaticPoolPacketManager.cpp
    ${MESHCORE_DIR}/src/helpers/IdentityStore.cpp
    ${MESHCORE_DIR}/src/helpers/ClientACL.cpp
    ${MESHCORE_DIR}/src/helpers/RegionMap.cpp
    ${MESHCORE_DIR}/src/helpers/TransportKeyStore.cpp
    ${MESHCORE_DIR}/src/helpers/TxtDataHelpers.cpp
    ${MESHCORE_DIR}/src/helpers/AdvertDataHelpers.cpp
    ${MESHCORE_DIR}/src/helpers/ConfigSerializer.cpp
    ${MESHCORE_DIR}/src/helpers/DynamicConfigSerializer.cpp
    ${MESHCORE_DIR}/src/helpers/BaseChatMesh.cpp
    ${MESHCORE_DIR}/src/helpers/ArduinoSerialInterface.cpp
    ${MESHCORE_DIR}/src/helpers/CommonRadioPrefs.cpp
    ${MESHCORE_DIR}/src/helpers/CommonGpsPrefs.cpp
    ${MESHCORE_DIR}/examples/companion_radio/MyMesh.cpp
    ${MESHCORE_DIR}/examples/companion_radio/DataStore.cpp
    ${MESHCORE_APP_DIR}/FlipperLoraModuleBoard.cpp
    ${MESHCORE_DIR}/lib/ed25519/add_scalar.c
    ${MESHCORE_DIR}/lib/ed25519/fe.c
    ${MESHCORE_DIR}/lib/ed25519/ge.c
    ${MESHCORE_DIR}/lib/ed25519/key_exchange.c
    ${MESHCORE_DIR}/lib/ed25519/keypair.c
    ${MESHCORE_DIR}/lib/ed25519/sc.c
    ${MESHCORE_DIR}/lib/ed25519/seed.c
    ${MESHCORE_DIR}/lib/ed25519/sha512.c
    ${MESHCORE_DIR}/lib/ed25519/sign.c
    ${MESHCORE_DIR}/lib/ed25519/verify.c
    ${CAYENNE_DIR}/src/CayenneLPP.cpp
    ${LITTLEFS_DIR}/lfs.c
)

file(GLOB_RECURSE CRYPTO_SOURCES ${CRYPTO_DIR}/libraries/Crypto/*.cpp)
list(FILTER CRYPTO_SOURCES EXCLUDE REGEX "UTF8")

set(MESHCORE_LIB_SOURCES
    ${MESHCORE_LIB_SOURCES}
    ${CRYPTO_SOURCES}
)

# lfs.c needs the CRC32 callback declaration (LFS_CRC)
set_property(SOURCE ${LITTLEFS_DIR}/lfs.c APPEND PROPERTY COMPILE_OPTIONS
    "-include;${ARDUINO_DIR}/lfs_crc_conf.h")

add_library(meshcore_core STATIC ${MESHCORE_LIB_SOURCES})
target_compile_definitions(meshcore_core PRIVATE ${MESHCORE_COMPILE_DEFINITIONS})
target_include_directories(meshcore_core PRIVATE ${MESHCORE_INCLUDE_DIRS})
target_compile_options(meshcore_core PRIVATE -w)
target_link_libraries(meshcore_core PRIVATE pico_stdlib hardware_spi hardware_gpio hardware_sync hardware_timer pico_multicore)

# Glue code includes MeshCore headers that are not warning-clean under the
# firmware's global -Werror.
file(GLOB MESHCORE_GLUE_SOURCES ${MESHCORE_APP_DIR}/*.cpp)
set_source_files_properties(${MESHCORE_GLUE_SOURCES} PROPERTIES COMPILE_OPTIONS "-w")

target_compile_definitions(${PROJECT_NAME} PRIVATE ${MESHCORE_COMPILE_DEFINITIONS})

# Add the standard include files to the build
target_include_directories(${PROJECT_NAME} PRIVATE
    ${CMAKE_CURRENT_LIST_DIR}/applications
    ${CMAKE_CURRENT_LIST_DIR}/applications/main
    ${CMAKE_CURRENT_LIST_DIR}/applications/services
    ${ARDUINO_DIR}
    ${CMAKE_CURRENT_LIST_DIR}/lib/toolbox
    ${CMAKE_CURRENT_LIST_DIR}/lib/corelibs/lib/furi
    ${CMAKE_CURRENT_LIST_DIR}/lib/corelibs/lib/version
    ${CMAKE_CURRENT_LIST_DIR}/lib/tusb
    ${CMAKE_CURRENT_LIST_DIR}/lib/protobuf
    ${CMAKE_CURRENT_LIST_DIR}/lib/nanopb
    ${CMAKE_CURRENT_LIST_DIR}/targets/${TARGET_HARDWARE}/src
    ${CMAKE_CURRENT_LIST_DIR}/targets/${TARGET_HARDWARE}/furi_hal
    ${CMAKE_CURRENT_LIST_DIR}/targets/${TARGET_HARDWARE}/furi_bsp
    ${CMAKE_CURRENT_LIST_DIR}/targets/${TARGET_HARDWARE}/config
    ${CMAKE_CURRENT_LIST_DIR}/lib/corelibs/lib
    ${CMAKE_CURRENT_LIST_DIR}/lib/freertos
    ${CMAKE_CURRENT_LIST_DIR}/lib/corelibs/lib/mlib
    ${CMAKE_CURRENT_LIST_DIR}/lib
    ${MESHCORE_INCLUDE_DIRS}
)

add_subdirectory(${CMAKE_CURRENT_LIST_DIR}/lib/uart_pio)
add_subdirectory(${CMAKE_CURRENT_LIST_DIR}/lib/corelibs/lib)
add_subdirectory(${CMAKE_CURRENT_LIST_DIR}/lib/freertos)
add_subdirectory(${CMAKE_CURRENT_LIST_DIR}/lib/cli)
add_subdirectory(${CMAKE_CURRENT_LIST_DIR}/lib/containers)
add_subdirectory(${CMAKE_CURRENT_LIST_DIR}/lib/drivers)
add_subdirectory(${CMAKE_CURRENT_LIST_DIR}/lib/framing)
add_subdirectory(${CMAKE_CURRENT_LIST_DIR}/lib/fhss)
add_subdirectory(${CMAKE_CURRENT_LIST_DIR}/lib/protobuf)

# Add the standard library to the build
target_link_libraries(${PROJECT_NAME}
    meshcore_core
    cmsis_core
    pico_stdlib
    hardware_pwm
    hardware_adc
    hardware_dma
    hardware_spi
    hardware_uart
    hardware_watchdog
    hardware_clocks
    pico_unique_id
    uart_pio
    tinyusb_device
    cli
    containers
    drivers
    framing
    fhss
    protobuf
    freertos
    mlib
)

# Execute from XIP flash: the combined firmware + MeshCore code no longer
# fits in RAM alongside the Furi heap and the core 1 stack.
pico_set_binary_type(${PROJECT_NAME} default)

pico_add_extra_outputs(${PROJECT_NAME})

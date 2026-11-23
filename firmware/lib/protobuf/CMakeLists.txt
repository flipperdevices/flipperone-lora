# Generated protobuf bindings (nanopb) and the runtime glue.
#
# The schema itself is shared and lives at `protobuf/` in the repository root
# (`radio_modem.proto` + `.options`); the C code generated from it is checked in
# here so the firmware builds without protoc. Regenerate with
# `scripts/gen_proto.sh`.
#
# The nanopb runtime is a git submodule in lib/nanopb.

project("protobuf")

set(NANOPB_DIR ${CMAKE_CURRENT_LIST_DIR}/../nanopb)

add_library(${PROJECT_NAME} INTERFACE)

set(INCLUDES
    ${CMAKE_CURRENT_SOURCE_DIR}
    ${NANOPB_DIR}
)

target_sources(
    ${PROJECT_NAME}
    INTERFACE
        ${NANOPB_DIR}/pb_common.c
        ${NANOPB_DIR}/pb_encode.c
        ${NANOPB_DIR}/pb_decode.c
        ${CMAKE_CURRENT_SOURCE_DIR}/radio_modem.pb.c)

target_include_directories(${PROJECT_NAME} INTERFACE ${INCLUDES})

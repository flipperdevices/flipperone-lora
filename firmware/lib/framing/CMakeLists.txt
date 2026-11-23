project("framing")
add_library(${PROJECT_NAME} INTERFACE)
set(INCLUDES ${CMAKE_CURRENT_SOURCE_DIR})
target_sources(
    ${PROJECT_NAME}
    INTERFACE ${CMAKE_CURRENT_SOURCE_DIR}/cobs.c
              ${CMAKE_CURRENT_SOURCE_DIR}/crc16.c
              ${CMAKE_CURRENT_SOURCE_DIR}/rpc_framing.c)
target_include_directories(${PROJECT_NAME} INTERFACE ${INCLUDES})

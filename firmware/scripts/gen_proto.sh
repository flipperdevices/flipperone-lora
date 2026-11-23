#!/usr/bin/env bash
# Regenerate protobuf bindings from ../protobuf/*.proto
#
# Firmware (nanopb): lib/protobuf/*.pb.{c,h}
# Host (python):     ../flipper_apps/common/radiomodem/generated/*_pb2.py
#
# Requirements:
#   - protoc (protobuf compiler)
#   - python3 with the 'protobuf' package (for the nanopb generator)
#   - nanopb submodule initialized in lib/nanopb (runtime + generator/)

set -euo pipefail

FIRMWARE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT_DIR="$(cd "${FIRMWARE_DIR}/.." && pwd)"
PROTO_DIR="${ROOT_DIR}/protobuf"
NANOPB_DIR="${FIRMWARE_DIR}/lib/nanopb"
OUT_C_DIR="${FIRMWARE_DIR}/lib/protobuf"
OUT_PY_DIR="${ROOT_DIR}/flipper_apps/common/radiomodem/generated"

PYTHON_BIN="${PYTHON_BIN:-python3}"

mkdir -p "${OUT_C_DIR}" "${OUT_PY_DIR}"

# Generate C (nanopb)
(cd "${PROTO_DIR}" && "${PYTHON_BIN}" "${NANOPB_DIR}/generator/nanopb_generator.py" \
    --output-dir="${OUT_C_DIR}" \
    radio_modem.proto)

# Generate Python
protoc \
    --proto_path="${PROTO_DIR}" \
    --python_out="${OUT_PY_DIR}" \
    radio_modem.proto

echo "Generated:"
ls -l "${OUT_C_DIR}" "${OUT_PY_DIR}"

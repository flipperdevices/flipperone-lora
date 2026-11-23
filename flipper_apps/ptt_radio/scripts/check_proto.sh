#!/usr/bin/env bash
# Fail when the Rust client's copy of the RPC schema drifts from the firmware's.
#
# The crate keeps its own copy because a build must not reach outside its
# directory; the original is the one `protobuf/` carries, and the two are
# meant to be the same file.
set -euo pipefail
HERE=$(cd "$(dirname "$0")/.." && pwd)
FIRMWARE="$HERE/../../protobuf/radio_modem.proto"
COPY="$HERE/crates/radiomodem/proto/radio_modem.proto"

if [ ! -f "$FIRMWARE" ]; then
  echo "the firmware schema is not there: $FIRMWARE" >&2
  exit 1
fi
if diff -u "$FIRMWARE" "$COPY"; then
  echo "proto: identical"
else
  echo "proto: the copy has drifted; sync it with" >&2
  echo "  cp $FIRMWARE $COPY" >&2
  exit 1
fi

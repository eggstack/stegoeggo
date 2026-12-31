#!/bin/sh
# Build the C ABI cdylib, compile the C11 test suite, and run it.
# Usage: bindings/c/scripts/run-c-tests.sh

set -eu

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
. "$ROOT/bindings/c/scripts/build-env.sh"
OUT_DIR="${TMPDIR:-/tmp}/stegoeggo-c-tests"
mkdir -p "$OUT_DIR"

build_cdylib

cc -std=c11 -Wall -Wextra -Werror "$CRATE_DIR/tests/test_c_abi.c" \
  -I"$CRATE_DIR/include" -L"$(dirname "$LIB")" -lstegoeggo_c \
  -o "$OUT_DIR/test_c_abi"
cc -std=c11 -Wall -Wextra -Werror "$CRATE_DIR/tests/c_parity_protect.c" \
  -I"$CRATE_DIR/include" -L"$(dirname "$LIB")" -lstegoeggo_c \
  -o "$OUT_DIR/c_parity_protect"
cc -std=c11 -Wall -Wextra -Werror "$CRATE_DIR/tests/c_parity_verify.c" \
  -I"$CRATE_DIR/include" -L"$(dirname "$LIB")" -lstegoeggo_c \
  -o "$OUT_DIR/c_parity_verify"

c++ -std=c++17 -Wall -Wextra -Werror -fsyntax-only \
  -I"$CRATE_DIR/include" "$CRATE_DIR/tests/cxx_smoke.cpp"

case "$(uname -s)" in
  Darwin) export DYLD_LIBRARY_PATH="$(dirname "$LIB"):${DYLD_LIBRARY_PATH:-}" ;;
  *) export LD_LIBRARY_PATH="$(dirname "$LIB"):${LD_LIBRARY_PATH:-}" ;;
esac
"$OUT_DIR/test_c_abi"
echo "C tests OK"

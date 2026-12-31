#!/bin/sh
# Rust<->C parity: C protects/Rust verifies, and Rust protects/C verifies.
# Usage: bindings/c/scripts/parity.sh [fixture-png]

set -eu

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
. "$ROOT/bindings/c/scripts/build-env.sh"
WORK="${TMPDIR:-/tmp}/stegoeggo-c-parity"
mkdir -p "$WORK"

FIXTURE="${1:-$ROOT/tests/fixtures/conformance/canonical/canonical_complete.png}"
if [ ! -f "$FIXTURE" ]; then
  echo "error: fixture not found: $FIXTURE" >&2
  exit 2
fi

build_cdylib
cargo build --manifest-path "$ROOT/Cargo.toml" -p stegoeggo-cli --locked
CLI="$ROOT/target/debug/stegoeggo"

cc -std=c11 -Wall -Wextra -Werror "$CRATE_DIR/tests/c_parity_protect.c" \
  -I"$CRATE_DIR/include" -L"$(dirname "$LIB")" -lstegoeggo_c \
  -o "$WORK/c_parity_protect"
cc -std=c11 -Wall -Wextra -Werror "$CRATE_DIR/tests/c_parity_verify.c" \
  -I"$CRATE_DIR/include" -L"$(dirname "$LIB")" -lstegoeggo_c \
  -o "$WORK/c_parity_verify"

case "$(uname -s)" in
  Darwin) export DYLD_LIBRARY_PATH="$(dirname "$LIB"):${DYLD_LIBRARY_PATH:-}" ;;
  *) export LD_LIBRARY_PATH="$(dirname "$LIB"):${LD_LIBRARY_PATH:-}" ;;
esac

SEED=424242
TS="2026-01-01T00:00:00Z"

"$WORK/c_parity_protect" "$FIXTURE" "$WORK/c_protected.png" "$SEED" "$TS"
"$WORK/c_parity_protect" "$FIXTURE" "$WORK/c_protected_again.png" "$SEED" "$TS"
if cmp -s "$WORK/c_protected.png" "$WORK/c_protected_again.png"; then
  echo "parity: C protect is deterministic for seed $SEED"
else
  echo "error: C protect is not deterministic" >&2
  exit 1
fi
if "$WORK/c_parity_verify" "$WORK/c_protected.png" | grep -q "status=0"; then
  echo "parity: C verifies C output (Verified)"
else
  echo "error: C does not verify its own output" >&2
  exit 1
fi
if "$CLI" verify "$WORK/c_protected.png" >/dev/null 2>&1; then
  echo "parity: Rust CLI verifies C output"
else
  echo "error: Rust CLI does not verify C output" >&2
  exit 1
fi

"$CLI" protect --rights-policy prohibited-ai-ml-training --preset legal-notice-with-stego \
  --seed "$SEED" -o "$WORK/rust_protected.png" "$FIXTURE" >/dev/null 2>&1
if "$WORK/c_parity_verify" "$WORK/rust_protected.png" | grep -q "status=0"; then
  echo "parity: C verifies Rust CLI output (Verified)"
else
  echo "error: C does not verify Rust CLI output" >&2
  exit 1
fi

echo "Rust<->C parity OK"

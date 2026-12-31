#!/usr/bin/env bash
# Conformance wrapper around stegoeggo-conformance.
# Exit: 0 pass, 1 usage/conformance failure, 2 config/strict preflight/build failure,
# 3 digest, 4 coverage, 5 internal.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

HARNESS=""
STRICT=""
JSON_PATH=""
FIXTURES_DIR="$ROOT_DIR/tests/fixtures/conformance"
MANIFEST_PATH="$ROOT_DIR/tests/fixtures/conformance/manifest.toml"
FORMAT_ARGS=()

while [ $# -gt 0 ]; do
    case "$1" in
        --strict) STRICT="--strict"; shift ;;
        --json)
            if [ -z "${2:-}" ]; then
                echo "Error: --json requires a path"
                exit 1
            fi
            JSON_PATH="$2"; shift 2 ;;
        --fixtures)
            if [ -z "${2:-}" ]; then
                echo "Error: --fixtures requires a path"
                exit 1
            fi
            FIXTURES_DIR="$2"; shift 2 ;;
        --manifest)
            if [ -z "${2:-}" ]; then
                echo "Error: --manifest requires a path"
                exit 1
            fi
            MANIFEST_PATH="$2"; shift 2 ;;
        --format)
            if [ -z "${2:-}" ]; then
                echo "Error: --format requires a format (png, jpeg, webp)"
                exit 1
            fi
            FORMAT_ARGS=(--format "$2"); shift 2 ;;
        --all-formats) FORMAT_ARGS=(); shift ;;
        -h|--help)
            echo "Usage: $0 [--strict] [--json PATH] [--fixtures PATH] [--manifest PATH] [--format FMT] [--all-formats]"
            exit 0
            ;;
        *)
            echo "Warning: unknown argument '$1' (ignored)"
            shift
            ;;
    esac
done

find_harness() {
    if command -v stegoeggo-conformance &>/dev/null; then
        echo "stegoeggo-conformance"
    elif [ -x "$ROOT_DIR/target/release/stegoeggo-conformance" ]; then
        echo "$ROOT_DIR/target/release/stegoeggo-conformance"
    elif [ -x "$ROOT_DIR/target/debug/stegoeggo-conformance" ]; then
        echo "$ROOT_DIR/target/debug/stegoeggo-conformance"
    else
        echo ""
    fi
}

check_tool() {
    local tool="$1"
    local install_hint="$2"
    if command -v "$tool" &>/dev/null; then
        return 0
    fi
    if [ -n "$STRICT" ]; then
        echo "Error: $tool is required in strict mode but not found."
        echo "Install with: $install_hint"
        exit 2
    fi
    echo -e "${YELLOW}Warning: $tool not found. Some checks will be skipped.${NC}"
    return 0
}

check_harness() {
    HARNESS=$(find_harness)
    if [ -z "$HARNESS" ]; then
        echo "Building conformance harness..."
        if ! cargo build --release \
            --manifest-path "$ROOT_DIR/Cargo.toml" \
            --package stegoeggo \
            --features conformance \
            --bin stegoeggo-conformance 2>&1; then
            echo "Error: failed to build conformance harness"
            exit 2
        fi
        HARNESS="$ROOT_DIR/target/release/stegoeggo-conformance"
    fi
}

check_tool "exiftool" "brew install exiftool (macOS) or apt install libimage-exiftool-perl (Linux)"
check_tool "xmllint" "brew install libxml2 (macOS) or apt install libxml2-utils (Linux)"
check_tool "convert" "brew install imagemagick (macOS) or apt install imagemagick (Linux)"
check_tool "vips" "brew install vips (macOS) or apt install libvips-tools (Linux)"

if [ ! -d "$FIXTURES_DIR" ]; then
    if [ -n "$STRICT" ]; then
        echo -e "${RED}Error: fixtures directory not found at $FIXTURES_DIR${NC}" >&2
        exit 2
    fi
    echo -e "${YELLOW}Warning: fixtures directory not found at $FIXTURES_DIR${NC}"
    echo "No fixtures to check. Conformance suite is empty."
    exit 0
fi

check_harness

HARNESS_ARGS=(--fixtures "$FIXTURES_DIR")
if [ -n "$STRICT" ]; then
    HARNESS_ARGS+=(--strict)
fi
if [ "${#FORMAT_ARGS[@]}" -gt 0 ]; then
    HARNESS_ARGS+=("${FORMAT_ARGS[@]}")
fi
if [ -n "$JSON_PATH" ]; then
    HARNESS_ARGS+=(--json "$JSON_PATH")
fi
if [ -f "$MANIFEST_PATH" ]; then
    HARNESS_ARGS+=(--manifest "$MANIFEST_PATH")
fi

echo "Running conformance harness..."
echo ""

set +e
"$HARNESS" "${HARNESS_ARGS[@]}"
EXIT_CODE=$?
set -e

echo ""
echo "=== Summary ==="
if [ "$EXIT_CODE" -eq 0 ]; then
    echo -e "${GREEN}All conformance checks passed.${NC}"
    exit 0
elif [ "$EXIT_CODE" -eq 1 ]; then
    echo -e "${RED}One or more conformance checks failed.${NC}"
    if [ -n "$JSON_PATH" ] && [ -f "$JSON_PATH" ]; then
        echo "JSON report: $JSON_PATH"
    fi
    exit 1
elif [ "$EXIT_CODE" -eq 2 ]; then
    echo -e "${RED}Configuration error.${NC}"
    exit 2
elif [ "$EXIT_CODE" -eq 3 ]; then
    echo -e "${RED}Fixture digest verification failed.${NC}"
    exit 3
elif [ "$EXIT_CODE" -eq 4 ]; then
    echo -e "${RED}Coverage minimums not met.${NC}"
    exit 4
elif [ "$EXIT_CODE" -eq 5 ]; then
    echo -e "${RED}Conformance harness internal error.${NC}"
    exit 5
else
    echo -e "${RED}Conformance harness encountered an error (exit code $EXIT_CODE).${NC}"
    exit "$EXIT_CODE"
fi

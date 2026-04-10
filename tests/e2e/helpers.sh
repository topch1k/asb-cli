#!/usr/bin/env bash
#
# Shared helpers for e2e test scripts.
# Source this file at the top of each test file:
#   source "$(dirname "$0")/helpers.sh"
#
set -euo pipefail

TEST_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$TEST_DIR/../.."
CONFIG="$TEST_DIR/test-config.yaml"
CLI="$ROOT_DIR/target/debug/asb-cli"

PASS=0
FAIL=0

pass() { PASS=$((PASS + 1)); echo "  ✓ $1"; }
fail() { FAIL=$((FAIL + 1)); echo "  ✗ $1"; echo "    $2"; }

# Print summary and exit with appropriate code.
# Call at the end of each test file.
summary() {
    local TOTAL=$((PASS + FAIL))
    echo ""
    echo "  Results: $PASS/$TOTAL passed"
    if [ $FAIL -gt 0 ]; then
        echo "  $FAIL test(s) FAILED"
        return 1
    fi
    return 0
}

# Ensure the emulator is reachable. Aborts if not.
require_emulator() {
    if ! curl -sf http://localhost:5300/health > /dev/null 2>&1; then
        echo "ERROR: Emulator is not reachable on port 5300."
        echo "Start it first: ./scripts/emulator-start.sh"
        exit 1
    fi
}

# Ensure the CLI binary exists. Builds if missing.
require_cli() {
    if [ ! -f "$CLI" ]; then
        echo "Building asb-cli..."
        cargo build -p asb-cli --manifest-path "$ROOT_DIR/Cargo.toml" 2>&1 | tail -1
    fi
}

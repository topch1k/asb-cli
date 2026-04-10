#!/usr/bin/env bash
#
# Run all e2e test suites against the Azure Service Bus emulator.
#
# Prerequisites:
#   1. Emulator running: ./scripts/emulator-start.sh
#   2. CLI built (auto-builds if missing)
#
# Usage:
#   ./tests/e2e/run-all.sh              # run everything
#   ./tests/e2e/test-queue.sh           # run a single suite
#
set -euo pipefail

TEST_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$TEST_DIR/../.."

echo "Building asb-cli..."
cargo build -p asb-cli --manifest-path "$ROOT_DIR/Cargo.toml" 2>&1 | tail -1
echo ""

# Emulator health gate
if ! curl -sf http://localhost:5300/health > /dev/null 2>&1; then
    echo "ERROR: Emulator is not reachable on port 5300."
    echo "Start it first: ./scripts/emulator-start.sh"
    exit 1
fi
echo "✓ Emulator is reachable"
echo ""

TOTAL_PASS=0
TOTAL_FAIL=0
SUITES=0
FAILED_SUITES=()

for suite in "$TEST_DIR"/test-*.sh; do
    name=$(basename "$suite" .sh)
    echo "═══════════════════════════════════════"
    echo "  Running: $name"
    echo "═══════════════════════════════════════"

    if bash "$suite"; then
        SUITES=$((SUITES + 1))
    else
        SUITES=$((SUITES + 1))
        FAILED_SUITES+=("$name")
    fi
    echo ""
done

echo "═══════════════════════════════════════"
echo "  Suites run: $SUITES"
if [ ${#FAILED_SUITES[@]} -gt 0 ]; then
    echo "  FAILED suites: ${FAILED_SUITES[*]}"
    exit 1
else
    echo "  All suites passed!"
fi

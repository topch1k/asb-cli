#!/usr/bin/env bash
#
# Run functional tests against the Azure Service Bus emulator.
#
# Prerequisites:
#   1. Emulator running: ./scripts/emulator-start.sh
#   2. CLI built:        cargo build -p asb-cli
#
# Usage: ./scripts/test-all.sh
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$SCRIPT_DIR/.."
CONFIG="$SCRIPT_DIR/test-config.yaml"
CLI="$ROOT_DIR/target/debug/asb-cli"

PASS=0
FAIL=0

pass() { PASS=$((PASS + 1)); echo "  ✓ $1"; }
fail() { FAIL=$((FAIL + 1)); echo "  ✗ $1"; echo "    $2"; }

# ─── Build ─────────────────────────────────────────────────────────────────────
echo "Building asb-cli..."
cargo build -p asb-cli --manifest-path "$ROOT_DIR/Cargo.toml" 2>&1 | tail -1
echo ""

# ─── Emulator health check ────────────────────────────────────────────────────
echo "=== Emulator health check ==="
if curl -sf http://localhost:5300/health > /dev/null 2>&1; then
    pass "emulator is reachable on port 5300"
else
    fail "emulator is NOT reachable" "Start it first: ./scripts/emulator-start.sh"
    echo ""
    echo "Aborting: emulator not running."
    exit 1
fi
echo ""

# ─── Templates ─────────────────────────────────────────────────────────────────
echo "=== Template commands ==="

OUTPUT=$("$CLI" --config "$CONFIG" template list 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ] && echo "$OUTPUT" | grep -q "example"; then
    pass "template list"
else
    fail "template list" "$OUTPUT"
fi

OUTPUT=$("$CLI" --config "$CONFIG" template show example 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ] && echo "$OUTPUT" | grep -q "eventType"; then
    pass "template show example"
else
    fail "template show example" "$OUTPUT"
fi
echo ""

# ─── Queue: send ───────────────────────────────────────────────────────────────
echo "=== Queue: send ==="

OUTPUT=$("$CLI" --config "$CONFIG" queue send --queue test-queue --body '{"test":"queue-message-1"}' 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ] && echo "$OUTPUT" | grep -q "sent"; then
    pass "queue send (inline body)"
else
    fail "queue send (inline body)" "$OUTPUT"
fi

OUTPUT=$("$CLI" --config "$CONFIG" queue send --queue test-queue --template example 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ] && echo "$OUTPUT" | grep -q "sent"; then
    pass "queue send (template)"
else
    fail "queue send (template)" "$OUTPUT"
fi
echo ""

# ─── Queue: peek ───────────────────────────────────────────────────────────────
echo "=== Queue: peek ==="

OUTPUT=$("$CLI" --config "$CONFIG" queue peek --queue test-queue --count 1 --timeout 10 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ]; then
    pass "queue peek (non-destructive read)"
else
    fail "queue peek" "$OUTPUT"
fi
echo ""

# ─── Queue: receive ────────────────────────────────────────────────────────────
echo "=== Queue: receive ==="

OUTPUT=$("$CLI" --config "$CONFIG" queue receive --queue test-queue --count 2 --timeout 10 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ]; then
    pass "queue receive (2 messages)"
else
    fail "queue receive" "$OUTPUT"
fi
echo ""

# ─── Queue: session-aware ─────────────────────────────────────────────────────
echo "=== Queue: session-aware ==="

OUTPUT=$("$CLI" --config "$CONFIG" queue send --queue test-session-queue --session sess-1 --body '{"session":"message-1"}' 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ]; then
    pass "queue send with session"
else
    fail "queue send with session" "$OUTPUT"
fi
echo ""

# ─── Topic: send ──────────────────────────────────────────────────────────────
echo "=== Topic: send ==="

OUTPUT=$("$CLI" --config "$CONFIG" topic send --topic test-topic --body '{"test":"topic-message-1"}' 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ] && echo "$OUTPUT" | grep -q "sent"; then
    pass "topic send (inline body)"
else
    fail "topic send (inline body)" "$OUTPUT"
fi

OUTPUT=$("$CLI" --config "$CONFIG" topic send --topic test-topic --template example 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ] && echo "$OUTPUT" | grep -q "sent"; then
    pass "topic send (template)"
else
    fail "topic send (template)" "$OUTPUT"
fi
echo ""

# ─── Topic: peek subscription ─────────────────────────────────────────────────
echo "=== Topic: peek subscription ==="

OUTPUT=$("$CLI" --config "$CONFIG" topic peek --topic test-topic --subscription sub-1 --count 1 --timeout 10 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ]; then
    pass "topic peek sub-1"
else
    fail "topic peek sub-1" "$OUTPUT"
fi
echo ""

# ─── Topic: receive from subscription ─────────────────────────────────────────
echo "=== Topic: receive from subscription ==="

OUTPUT=$("$CLI" --config "$CONFIG" topic receive --topic test-topic --subscription sub-1 --count 2 --timeout 10 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ]; then
    pass "topic receive sub-1 (2 messages)"
else
    fail "topic receive sub-1" "$OUTPUT"
fi

OUTPUT=$("$CLI" --config "$CONFIG" topic receive --topic test-topic --subscription sub-2 --count 2 --timeout 10 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ]; then
    pass "topic receive sub-2 (2 messages)"
else
    fail "topic receive sub-2" "$OUTPUT"
fi
echo ""

# ─── Topic: list subscriptions ─────────────────────────────────────────────────
echo "=== Topic: list subscriptions ==="

OUTPUT=$("$CLI" --config "$CONFIG" topic list-subscriptions --topic test-topic 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ] && echo "$OUTPUT" | grep -q "sub-1"; then
    pass "topic list-subscriptions"
else
    # Management API may not be supported in all emulator versions
    echo "  ⚠ topic list-subscriptions (may not be supported by emulator)"
    echo "    $OUTPUT"
fi
echo ""

# ─── Queue: info ───────────────────────────────────────────────────────────────
echo "=== Queue: info ==="

OUTPUT=$("$CLI" --config "$CONFIG" queue info --queue test-queue 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ] && echo "$OUTPUT" | grep -q "Entity:" && echo "$OUTPUT" | grep -q "Active:"; then
    pass "queue info (test-queue)"
else
    fail "queue info (test-queue)" "$OUTPUT"
fi
echo ""

# ─── Topic: info ──────────────────────────────────────────────────────────────
echo "=== Topic: info ==="

OUTPUT=$("$CLI" --config "$CONFIG" topic info --topic test-topic 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ] && echo "$OUTPUT" | grep -q "Entity:" && echo "$OUTPUT" | grep -q "Active:"; then
    pass "topic info (test-topic)"
else
    fail "topic info (test-topic)" "$OUTPUT"
fi

OUTPUT=$("$CLI" --config "$CONFIG" topic info --topic test-topic --subscription sub-1 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ] && echo "$OUTPUT" | grep -q "Entity:" && echo "$OUTPUT" | grep -q "Active:"; then
    pass "topic info --subscription sub-1"
else
    fail "topic info --subscription sub-1" "$OUTPUT"
fi
echo ""

# ─── Queue: info after send (verify counts) ───────────────────────────────────
echo "=== Info: message count verification ==="

# Send a message and verify active count increases
"$CLI" --config "$CONFIG" queue send --queue test-queue --body '{"test":"info-count-check"}' > /dev/null 2>&1
OUTPUT=$("$CLI" --config "$CONFIG" queue info --queue test-queue 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ]; then
    ACTIVE=$(echo "$OUTPUT" | grep "Active:" | awk '{print $NF}')
    if [ "$ACTIVE" -gt 0 ] 2>/dev/null; then
        pass "queue info shows active messages after send (count=$ACTIVE)"
    else
        fail "queue info active count" "Expected >0, got: $ACTIVE"
    fi
else
    fail "queue info after send" "$OUTPUT"
fi

# Drain the message we just sent
"$CLI" --config "$CONFIG" queue receive --queue test-queue --count 1 --timeout 5 > /dev/null 2>&1
echo ""

# ─── Queue: receive with timeout (empty queue) ────────────────────────────────
echo "=== Edge cases ==="

OUTPUT=$("$CLI" --config "$CONFIG" queue receive --queue test-queue --count 1 --timeout 3 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ]; then
    pass "queue receive on empty queue (times out gracefully)"
else
    fail "queue receive on empty queue" "$OUTPUT"
fi

# Mutual exclusion: --body and --template
OUTPUT=$("$CLI" --config "$CONFIG" queue send --queue test-queue --body '{}' --template example 2>&1) && RC=$? || RC=$?
if [ $RC -ne 0 ]; then
    pass "--body and --template are mutually exclusive"
else
    fail "--body/--template mutual exclusion" "expected failure but got success"
fi
echo ""

# ─── Summary ───────────────────────────────────────────────────────────────────
TOTAL=$((PASS + FAIL))
echo "═══════════════════════════════════════"
echo "  Results: $PASS/$TOTAL passed"
if [ $FAIL -gt 0 ]; then
    echo "  $FAIL test(s) FAILED"
    exit 1
else
    echo "  All tests passed!"
fi

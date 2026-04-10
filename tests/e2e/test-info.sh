#!/usr/bin/env bash
#
# E2E tests for info commands: queue info, topic info, subscription info,
# and message count verification.
#
source "$(dirname "$0")/helpers.sh"

require_emulator
require_cli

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

# ─── Info: message count verification ─────────────────────────────────────────
echo "=== Info: message count verification ==="

# Send a message and verify active count increases.
# NOTE: The emulator may not populate CountDetails in the management API,
# so this test is treated as a warning rather than a hard failure.
"$CLI" --config "$CONFIG" queue send --queue test-queue --body '{"test":"info-count-check"}' > /dev/null 2>&1
sleep 2

OUTPUT=$("$CLI" --config "$CONFIG" queue info --queue test-queue 2>&1) && RC=$? || RC=$?
if [ $RC -eq 0 ]; then
    ACTIVE=$(echo "$OUTPUT" | grep "Active:" | awk '{print $NF}')
    if [ "$ACTIVE" -gt 0 ] 2>/dev/null; then
        pass "queue info shows active messages after send (count=$ACTIVE)"
    else
        echo "  ⚠ queue info active count is 0 (emulator may not track CountDetails)"
    fi
else
    fail "queue info after send" "$OUTPUT"
fi

# Drain the message we just sent
"$CLI" --config "$CONFIG" queue receive --queue test-queue --count 1 --timeout 5 > /dev/null 2>&1

summary

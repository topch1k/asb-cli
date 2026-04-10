#!/usr/bin/env bash
#
# E2E tests for queue commands: send, peek, receive, sessions.
#
source "$(dirname "$0")/helpers.sh"

require_emulator
require_cli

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

summary

#!/usr/bin/env bash
#
# E2E tests for topic commands: send, peek, receive, list-subscriptions.
#
source "$(dirname "$0")/helpers.sh"

require_emulator
require_cli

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

summary

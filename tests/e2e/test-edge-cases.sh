#!/usr/bin/env bash
#
# E2E tests for edge cases and error handling.
#
source "$(dirname "$0")/helpers.sh"

require_emulator
require_cli

echo "=== Edge cases ==="

# Receive from empty queue should time out gracefully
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

summary

#!/usr/bin/env bash
#
# E2E tests for template commands.
#
source "$(dirname "$0")/helpers.sh"

require_emulator
require_cli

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

summary

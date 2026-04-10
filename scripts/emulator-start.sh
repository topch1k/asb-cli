#!/usr/bin/env bash
#
# Start the Azure Service Bus emulator.
# Run from the repository root: ./scripts/emulator-start.sh
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
DOCKER_DIR="$SCRIPT_DIR/../docker"

echo "Starting Azure Service Bus emulator..."
docker compose -f "$DOCKER_DIR/docker-compose.yaml" up -d

echo ""
echo "Waiting for emulator to become healthy..."

MAX_WAIT=120
ELAPSED=0
while [ $ELAPSED -lt $MAX_WAIT ]; do
    if curl -sf http://localhost:5300/health > /dev/null 2>&1; then
        echo "Emulator is ready! (took ${ELAPSED}s)"
        exit 0
    fi
    sleep 5
    ELAPSED=$((ELAPSED + 5))
    echo "  ...waiting (${ELAPSED}s)"
done

echo "ERROR: Emulator did not become healthy within ${MAX_WAIT}s"
echo "Check logs: docker logs servicebus-emulator"
exit 1

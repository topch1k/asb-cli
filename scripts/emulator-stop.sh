#!/usr/bin/env bash
#
# Stop the Azure Service Bus emulator.
# Run from the repository root: ./scripts/emulator-stop.sh
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
DOCKER_DIR="$SCRIPT_DIR/../docker"

echo "Stopping Azure Service Bus emulator..."
docker compose -f "$DOCKER_DIR/docker-compose.yaml" down
echo "Emulator stopped."

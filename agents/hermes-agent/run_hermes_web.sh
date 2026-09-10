#!/usr/bin/env bash
# ==============================================================================
# Hermes Agent Web Dashboard Launcher (Port 9119)
# ==============================================================================
set -e

docker rm -f hermes-dashboard 2>/dev/null || true

echo "🌐 Starting Hermes Web Dashboard on http://127.0.0.1:9119 ..."

docker run -d --rm \
  --name hermes-dashboard \
  --net=host \
  --memory="1g" \
  -v "${HOME}/.hermes:/root/.hermes" \
  -v "${HOME}/.hermes_workspace:/workspace" \
  hermes-spark:latest dashboard --skip-build --host 127.0.0.1 --port 9119 --no-open

echo "✓ Dashboard active at http://127.0.0.1:9119"
echo "  To view logs: docker logs -f hermes-dashboard"
echo "  To stop:      docker rm -f hermes-dashboard"

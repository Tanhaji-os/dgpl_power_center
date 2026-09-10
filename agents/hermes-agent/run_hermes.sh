#!/usr/bin/env bash
# ==============================================================================
# Interactive Hermes Agent Launcher
# ==============================================================================
set -e

docker run -it --rm \
  --name hermes-agent-cli \
  --net=host \
  --memory="1g" \
  -v "${HOME}/.hermes:/root/.hermes" \
  -v "${HOME}/.hermes_workspace:/workspace" \
  hermes-spark:latest "$@"

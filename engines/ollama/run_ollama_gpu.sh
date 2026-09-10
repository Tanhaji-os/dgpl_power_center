#!/usr/bin/env bash
# ==============================================================================
# Ollama Fleet GPU Server Runner (Port 11434)
# ==============================================================================
set -e

# Stop spark server if running to prevent CUDA OOM
docker rm -f spark-cuda-server 2>/dev/null || true

# Start or restart Ollama container with GPU acceleration
if docker ps -a --format '{{.Names}}' | grep -q "^ollama$"; then
  docker restart ollama
else
  docker run -d --rm \
    --name ollama \
    --gpus all \
    --cpuset-cpus="0-7" \
    -p 11434:11434 \
    -e OLLAMA_NUM_THREADS=8 \
    -e OLLAMA_NUM_PARALLEL=1 \
    -e OLLAMA_FLASH_ATTENTION=1 \
    -v /save_data/ollama:/root/.ollama \
    ollama/ollama:latest
fi

echo "✓ Ollama active on http://127.0.0.1:11434 (Full 4GB GPU VRAM available)"

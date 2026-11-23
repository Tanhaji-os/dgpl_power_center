#!/usr/bin/env bash
# ==============================================================================
# Spark-X2.5-4B CUDA llama-server Runner (Port 8085)
# Optimized for RTX 2050 (4GB VRAM), Flash Attention, Q4 KV Cache, 64k Context
# ==============================================================================
set -e

MODEL_PATH="${1:-${HOME:-/tmp}/Desktop/Spark-X2.5-4B-Q4_K_M.gguf}"

if [ ! -f "$MODEL_PATH" ]; then
  echo "❌ Model file not found at: $MODEL_PATH"
  exit 1
fi

MODEL_DIR="$(dirname "$MODEL_PATH")"
MODEL_FILE="$(basename "$MODEL_PATH")"

docker rm -f spark-cuda-server 2>/dev/null || true

docker run -d --rm \
  --name spark-cuda-server \
  --gpus all \
  --cpuset-cpus="0-7" \
  --memory="1g" \
  -p 8085:8080 \
  -v "${MODEL_DIR}:/models:ro" \
  ghcr.io/ggml-org/llama.cpp:server-cuda \
  -m "/models/${MODEL_FILE}" \
  --host 0.0.0.0 \
  --port 8080 \
  -ngl 99 \
  -fa 1 \
  -ctk q4_0 \
  -ctv q4_0 \
  -c 65536 \
  -t 8

echo "🚀 Spark-X2.5-4B GPU Server active on http://127.0.0.1:8085/v1"
echo "  Context Length: 65,536 tokens | VRAM: ~3.65 GB | RAM Limit: 1 GB"

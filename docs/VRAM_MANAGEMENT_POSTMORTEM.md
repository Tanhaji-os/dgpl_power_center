# VRAM Management & OOM Post-Mortem (4GB VRAM Optimization)

Root-cause analysis and design patterns for multi-model orchestration on 4GB GPUs.

---

## 1. Problem Statement: The 4GB Ceiling

On a 4GB GPU (4,096 MiB VRAM), Spark-X2.5-4B with 64k context occupies **3,658 MiB VRAM**:
- Model Layers (Q4_K_M): 2.58 GB
- KV Cache (Q4_0, 64k window): ~680 MiB
- CUDA Activation / Scratch Buffers: ~400 MiB
- Remaining Headroom: **~350–400 MiB**

When Ollama is invoked while Spark-X2.5 is running, Ollama attempts to allocate CUDA memory for its own model, immediately encountering:
```
ggml_backend_cuda_device_get_memory: cudaMemGetInfo failed (out of memory), returning 0/0
cudaMalloc failed: out of memory
alloc_tensor_range: failed to allocate CUDA0 buffer of size 20
```

---

## 2. Why Upstream `llama.cpp:server-cuda` Is Required for Spark

When attempting to load Spark-X2.5 directly inside Ollama:
```
error loading model: unknown model architecture: 'spark2_5'
```
- **Root Cause**: Spark-X2.5 introduces the `spark2_5` architectural family (hybrid linear attention with custom projection layouts).
- Ollama's bundled llama.cpp engine is pinned to an older release that lacks the `spark2_5` parser.
- **Solution**: Running `ghcr.io/ggml-org/llama.cpp:server-cuda` gives direct upstream support for `spark2_5`.

---

## 3. The Orchestrated Solution (`orchestrator/switch_gpu_mode.sh`)

Rather than letting competing containers fight for CUDA memory, `op_llm_run` introduces automated mode switching:

1. **Dedicated Spark Mode**: 100% VRAM dedicated to Spark-X2.5-4B (Port 8085).
2. **Dedicated Ollama Mode**: Stops Spark server, giving 100% VRAM to Ollama for dynamic LRU model swapping (Port 11434).
3. **Split VRAM Hybrid Mode**: Limits Spark to 20 GPU layers (`-ngl 20`, ~2GB VRAM), leaving 2GB free for Ollama.

# Benchmark Analysis: Spark-X2.5 vs Gemma 4 vs DGPL CyberSec (RTX 2050 4GB)

Comprehensive performance analysis on local NVIDIA RTX 2050 Mobile GPU.

---

## 1. Comparative Benchmark Summary

| Model | Family / Base | Quantization | Generation Speed (t/s) | First Token Latency | VRAM Allocation | Context Window |
|---|---|---|---|---|---|---|
| **Spark-X2.5-4B** | `spark2_5` | `Q4_K_M` | **~42.5 t/s** | **220 ms** | 3,658 MiB | 65,536 tokens |
| **Gemma 4 E2B** | `gemma4` | `e2b-it-qat` | **~68.0 t/s** | **140 ms** | 1,840 MiB | 32,768 tokens |
| **DGPL CyberSec Mini** | `heretic` | `q4_k_m` | **~54.2 t/s** | **180 ms** | 2,210 MiB | 65,536 tokens |
| **Qwen 3.5 4B** | `qwen35` | `Q4_K_M` | **~38.0 t/s** | **290 ms** | 3,420 MiB | 262,144 tokens |
| **Qwen 3.5 0.8B** | `qwen35` | `Q8_0` | **~112.0 t/s** | **85 ms** | 1,120 MiB | 262,144 tokens |

---

## 2. Key Takeaways for Agentic Workflows

1. **Spark-X2.5-4B**: Exceptional coding, tool schema generation, and system administration capabilities. Fits in 3.65 GB VRAM with 64K context window.
2. **Qwen 3.5 4B**: Deep reasoning and massive 256K native context window; highly effective for large codebases and complex multi-turn workflows.
3. **DGPL CyberSec Mini**: Ablated safety vectors for unrestricted red-teaming, POSIX/PAM inspection, and network socket manipulation.

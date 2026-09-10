# Multi-Provider Configuration & Web Dashboard Guide

Complete manual for configuring multi-model endpoints and operating the Hermes Web Dashboard.

---

## 1. Multi-Provider Registry (`~/.hermes/config.yaml`)

```yaml
model:
  default: "Spark-X2.5-4B-Q4_K_M.gguf"
  provider: "spark"
  base_url: "http://127.0.0.1:8085/v1"
  context_length: 65536
  streaming: true

providers:
  spark:
    name: "spark"
    api: "http://127.0.0.1:8085/v1"
    transport: "chat_completions"
    models:
      - "Spark-X2.5-4B-Q4_K_M.gguf"
    default_model: "Spark-X2.5-4B-Q4_K_M.gguf"
    context_length: 65536

  ollama:
    name: "ollama"
    api: "http://127.0.0.1:11434/v1"
    transport: "chat_completions"
    models:
      - "dgpl-cybersec-mini:latest"
      - "spark:latest"
      - "qwen3.5:4b"
      - "qwen3.5:2b"
      - "qwen3.5:0.8b"
      - "qwen2.5:1.5b"
      - "granite4:3b"
      - "granite4:1b"
      - "granite4:350m"
      - "ministral-3:3b"
      - "olmo-3:7b-instruct"
      - "olmo-3:7b-think"
      - "rnj-1:8b"
      - "qwen3:4b"
      - "deepseek-ocr:3b"
      - "qwen3-vl:4b"
      - "qwen3-vl:2b"
    discover_models: true
```

---

## 2. Model Switching Commands

Inside interactive Hermes CLI (`bash agents/hermes-agent/run_hermes.sh`):

- Switch model interactively:
  ```
  /model
  ```

From standard CLI / scripts:
```bash
# Query Spark-X2.5 (Port 8085)
bash agents/hermes-agent/run_hermes.sh chat -q "Explain async Python in 3 bullets"

# Query DGPL CyberSec Mini via Ollama (Port 11434)
bash agents/hermes-agent/run_hermes.sh chat --provider ollama -m "dgpl-cybersec-mini:latest" -q "Review PAM configuration"

# Query Qwen 3.5 via Ollama (Port 11434)
bash agents/hermes-agent/run_hermes.sh chat --provider ollama -m "qwen3.5:4b" -q "Review this architecture"
```

---

## 3. Web Dashboard UI (`http://127.0.0.1:9119`)

- Access the local Hermes Web Dashboard in your browser: [http://127.0.0.1:9119](http://127.0.0.1:9119).
- Select `ollama` in the model picker to choose `dgpl-cybersec-mini:latest`, `qwen3.5:4b`, etc.
- Real-time tool execution, live file previews, and reasoning streams.

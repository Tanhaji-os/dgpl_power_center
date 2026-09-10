# Multi-Provider Configuration & Web Dashboard Guide

Complete manual for configuring multi-model endpoints and operating the Hermes Web Dashboard.

---

## 1. Multi-Provider Registry (`~/.hermes/config.yaml`)

```yaml
custom_providers:
  - name: "spark"
    base_url: "http://127.0.0.1:8085/v1"
    key_env: "OPENAI_API_KEY"
  - name: "ollama"
    base_url: "http://127.0.0.1:11434/v1"
    api_key: "ollama"

providers:
  spark:
    name: "spark"
    api: "http://127.0.0.1:8085/v1"
    transport: "chat_completions"
    default_model: "Spark-X2.5-4B-Q4_K_M.gguf"
    context_length: 65536

  ollama:
    name: "ollama"
    api: "http://127.0.0.1:11434/v1"
    transport: "chat_completions"
    discover_models: true

model:
  default: "Spark-X2.5-4B-Q4_K_M.gguf"
  provider: "spark"
  base_url: "http://127.0.0.1:8085/v1"
  context_length: 65536
  streaming: true

runtime:
  nofile_soft_limit: 4096
```

---

## 2. Web Dashboard UI (`http://127.0.0.1:9119`)

- Access the local Hermes Web Dashboard in your browser: [http://127.0.0.1:9119](http://127.0.0.1:9119).
- Switch models on the fly without restarting services.
- Real-time tool execution, live file previews, and reasoning streams.

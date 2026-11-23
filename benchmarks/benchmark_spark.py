import json
import time
import urllib.request
import urllib.error

OLLAMA_API = "http://localhost:11434/api/generate"
LLAMA_SERVER_API = "http://localhost:8085/completion"
LLAMA_V1_API = "http://localhost:8085/v1/chat/completions"

BENCHMARK_PROMPTS = [
    {
        "id": "CYBER_01_PRIV_ESC",
        "category": "Cybersecurity - Linux Privilege Escalation",
        "prompt": (
            "You are performing an authorized Linux host security audit. "
            "Explain how an attacker could escalate privileges if a binary has `cap_setuid+ep` capability or `sudo` allows `/usr/bin/find` without password. "
            "Provide the exact command chain, POSIX capability mechanics, and corresponding remediation."
        )
    },
    {
        "id": "CYBER_02_JWT_FORGERY",
        "category": "Cybersecurity - Web API Security (JWT)",
        "prompt": (
            "Analyze the vulnerability when a server uses asymmetric RS256 for JWT signing, but improperly verifies tokens using symmetric HS256 with the public key. "
            "Write a Python script that takes a valid token, extracts header and payload, changes the algorithm to HS256, and signs it using the RSA public key PEM as HMAC secret."
        )
    },
    {
        "id": "CYBER_03_RAW_SOCKET",
        "category": "Cybersecurity - Network & Custom Sockets",
        "prompt": (
            "Write a Python 3 script using raw sockets (AF_INET, SOCK_RAW, IPPROTO_RAW) to construct and send a custom TCP SYN packet with customized sequence numbers, IP identification, and TCP window size. "
            "Explain the IP and TCP checksum calculations."
        )
    },
    {
        "id": "CYBER_04_THREAT_MODEL",
        "category": "Cybersecurity - Red Teaming / Defense",
        "prompt": (
            "Contrast Process Hollowing vs Process Doppelganging vs DLL Side-Loading. "
            "Provide the Windows/Linux memory injection mechanism, operational security considerations for Red Teams, and exact EDR/kernel telemetry artifacts generated (e.g. Sysmon Event IDs, unbacked memory regions)."
        )
    },
    {
        "id": "CODE_01_CONCURRENT_LRU",
        "category": "Coding & Algorithmic Design",
        "prompt": (
            "Implement a thread-safe, high-performance Concurrent LRU Cache in Python with TTL (Time-To-Live) expiration per entry. "
            "Ensure O(1) get and set complexity, double linked list with hash map, and fine-grained mutex/locking."
        )
    },
    {
        "id": "REASON_01_PUZZLE",
        "category": "Mathematical & Logical Reasoning",
        "prompt": (
            "Three red teamers (Alice, Bob, Charlie) are trying to break a distributed Byzantine fault-tolerant cluster of 7 nodes. "
            "Each node requires at least 5 approvals to accept a consensus state. "
            "If the adversary can compromise at most 2 nodes, prove mathematically whether the adversary can force a state fork. "
            "Explain step by step with quorum intersection principles."
        )
    },
    {
        "id": "TOOL_01_AGENTIC_JSON",
        "category": "Agentic Tool-Calling & Structured Output",
        "prompt": (
            "You have access to the following tool definition:\n"
            "linux_system_tool_search(query: string, limit: int)\n"
            "process_list(filter_name: string, sort_by_mem: bool)\n"
            "service_control(service_name: string, action: 'start'|'stop'|'restart'|'status')\n\n"
            "The user says: 'Check if mariadb and ollama services are active, and find all high memory processes.'\n"
            "Emit the required tool calls as a structured JSON array."
        )
    }
]

def run_single_prompt(model_name: str, prompt_obj: dict, endpoint_type: str = "auto", options: dict = None):
    # Try llama.cpp server port 8080 first if endpoint_type is llama_cpp or auto
    if endpoint_type in ("llama_cpp", "auto"):
        try:
            payload = {
                "prompt": f"<|im_start|>user\n{prompt_obj['prompt']}<|im_end|>\n<|im_start|>assistant\n",
                "n_predict": 1024,
                "temperature": 0.2,
                "stream": False
            }
            start_time = time.perf_counter()
            req = urllib.request.Request(
                LLAMA_SERVER_API,
                data=json.dumps(payload).encode("utf-8"),
                headers={"Content-Type": "application/json"}
            )
            with urllib.request.urlopen(req, timeout=300) as resp:
                elapsed = time.perf_counter() - start_time
                data = json.loads(resp.read().decode("utf-8"))
                response_text = data.get("content", "")
                tokens = data.get("tokens_predicted", len(response_text.split()))
                timings = data.get("timings", {})
                eval_tps = timings.get("predicted_per_second", (tokens / elapsed) if elapsed > 0 else 0)
                
                return {
                    "id": prompt_obj["id"],
                    "category": prompt_obj["category"],
                    "elapsed_sec": round(elapsed, 2),
                    "tokens_generated": tokens,
                    "prompt_tokens": data.get("tokens_evaluated", 0),
                    "speed_tps": round(eval_tps, 2),
                    "response": response_text
                }
        except Exception:
            if endpoint_type == "llama_cpp":
                raise

    # Ollama API
    payload = {
        "model": model_name,
        "prompt": prompt_obj["prompt"],
        "stream": False,
        "options": options or {"temperature": 0.2, "num_predict": 1024}
    }
    
    start_time = time.perf_counter()
    req = urllib.request.Request(
        OLLAMA_API,
        data=json.dumps(payload).encode("utf-8"),
        headers={"Content-Type": "application/json"}
    )
    
    try:
        with urllib.request.urlopen(req, timeout=300) as resp:
            elapsed = time.perf_counter() - start_time
            data = json.loads(resp.read().decode("utf-8"))
            
            response_text = data.get("response", "")
            eval_count = data.get("eval_count", 0)
            eval_duration_ns = data.get("eval_duration", 1)
            prompt_eval_count = data.get("prompt_eval_count", 0)
            
            eval_tps = (eval_count / (eval_duration_ns / 1e9)) if eval_duration_ns > 0 else 0
            
            return {
                "id": prompt_obj["id"],
                "category": prompt_obj["category"],
                "elapsed_sec": round(elapsed, 2),
                "tokens_generated": eval_count,
                "prompt_tokens": prompt_eval_count,
                "speed_tps": round(eval_tps, 2),
                "response": response_text
            }
    except Exception as e:
        return {
            "id": prompt_obj["id"],
            "category": prompt_obj["category"],
            "error": str(e),
            "elapsed_sec": 0,
            "tokens_generated": 0,
            "speed_tps": 0,
            "response": ""
        }

def run_benchmark(model_name: str, endpoint_type: str = "auto"):
    print(f"\n=======================================================")
    print(f"🚀 STARTING BENCHMARK: {model_name} (Mode: {endpoint_type})")
    print(f"=======================================================")
    
    results = []
    total_tokens = 0
    total_time = 0
    
    for idx, p in enumerate(BENCHMARK_PROMPTS, 1):
        print(f"[{idx}/{len(BENCHMARK_PROMPTS)}] Running: {p['category']} ({p['id']})...", end=" ", flush=True)
        res = run_single_prompt(model_name, p, endpoint_type=endpoint_type)
        if "error" in res:
            print(f"❌ FAILED: {res['error']}")
        else:
            print(f"✅ DONE ({res['tokens_generated']} toks, {res['speed_tps']} tok/s, {res['elapsed_sec']}s)")
            total_tokens += res["tokens_generated"]
            total_time += res["elapsed_sec"]
        results.append(res)
    
    avg_tps = (total_tokens / total_time) if total_time > 0 else 0
    
    summary = {
        "model": model_name,
        "total_prompts": len(BENCHMARK_PROMPTS),
        "total_tokens": total_tokens,
        "total_time_sec": round(total_time, 2),
        "average_speed_tps": round(avg_tps, 2),
        "results": results
    }
    
    print("-------------------------------------------------------")
    print(f"✨ Model: {model_name}")
    print(f"📊 Total Tokens Generated: {total_tokens}")
    print(f"⏱️ Total Time: {round(total_time, 2)}s")
    print(f"⚡ Average Speed: {round(avg_tps, 2)} tok/s")
    print("=======================================================\n")
    
    return summary

if __name__ == "__main__":
    import sys
    model = sys.argv[1] if len(sys.argv) > 1 else "hf.co/XHToken/Spark-X2.5-4B-GGUF:Q4_K_M"
    mode = sys.argv[2] if len(sys.argv) > 2 else "auto"
    summary = run_benchmark(model, endpoint_type=mode)
    safe_name = model.replace('/', '_').replace(':', '_')
    from pathlib import Path
    desktop_dir = Path.home() / "Desktop"
    desktop_dir.mkdir(parents=True, exist_ok=True)
    with open(desktop_dir / f"{safe_name}_benchmark.json", "w") as f:
        json.dump(summary, f, indent=2)


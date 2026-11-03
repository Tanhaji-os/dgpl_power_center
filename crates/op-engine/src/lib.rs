use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatus {
    pub spark_running: bool,
    pub ollama_running: bool,
    pub hermes_running: bool,
    pub active_containers: Vec<String>,
}

pub struct EngineOrchestrator;

impl EngineOrchestrator {
    /// Inspect running Docker containers related to LLM inference
    pub fn get_status() -> EngineStatus {
        let mut spark_running = false;
        let mut ollama_running = false;
        let mut hermes_running = false;
        let mut active_containers = Vec::new();

        if let Ok(output) = Command::new("docker").args(["ps", "--format", "{{.Names}}"]).output() {
            let names = String::from_utf8_lossy(&output.stdout);
            for name in names.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) {
                active_containers.push(name.to_string());
                match name {
                    "spark-cuda-server" => spark_running = true,
                    "ollama" => ollama_running = true,
                    "hermes-dashboard" => hermes_running = true,
                    _ => {}
                }
            }
        }

        EngineStatus {
            spark_running,
            ollama_running,
            hermes_running,
            active_containers,
        }
    }

    /// Stop all inference containers to release VRAM and memory
    pub fn stop_all() -> Result<Vec<String>, String> {
        let targets = ["spark-cuda-server", "hermes-dashboard", "ollama", "lfm3-openai-api"];
        let mut stopped = Vec::new();

        for target in targets {
            let status = Command::new("docker").args(["rm", "-f", target]).output();
            if let Ok(out) = status {
                if out.status.success() {
                    stopped.push(target.to_string());
                }
            }
        }

        Ok(stopped)
    }

    /// Start Spark llama-server container with CUDA acceleration
    pub fn start_spark(model_path_opt: Option<&str>) -> Result<String, String> {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        let default_model = format!("{}/Desktop/Spark-X2.5-4B-Q4_K_M.gguf", home);
        let model_path_str = model_path_opt.unwrap_or(&default_model);
        let model_path = Path::new(model_path_str);

        if !model_path.is_file() {
            return Err(format!("Model file not found at: {}", model_path.display()));
        }

        let fallback_dir = PathBuf::from(&home).join("Desktop");
        let model_dir = model_path.parent().unwrap_or(&fallback_dir);
        let model_file = model_path.file_name().unwrap().to_string_lossy();

        // 1. Remove any existing spark container
        let _ = Command::new("docker").args(["rm", "-f", "spark-cuda-server"]).output();

        // 2. Restart Ollama if running to purge its VRAM allocations
        let _ = Command::new("docker").args(["restart", "ollama"]).output();

        // 3. Launch Spark container
        let status = Command::new("docker")
            .args([
                "run",
                "-d",
                "--rm",
                "--name",
                "spark-cuda-server",
                "--gpus",
                "all",
                "--cpuset-cpus=0-7",
                "--memory=1g",
                "-p",
                "8085:8080",
                "-v",
                &format!("{}:/models:ro", model_dir.display()),
                "ghcr.io/ggml-org/llama.cpp:server-cuda",
                "-m",
                &format!("/models/{}", model_file),
                "--host",
                "0.0.0.0",
                "--port",
                "8080",
                "-ngl",
                "99",
                "-fa",
                "1",
                "-ctk",
                "q4_0",
                "-ctv",
                "q4_0",
                "-c",
                "65536",
                "-t",
                "8",
            ])
            .status()
            .map_err(|e| format!("Failed to spawn docker: {}", e))?;

        if !status.success() {
            return Err("Docker run spark-cuda-server failed".to_string());
        }

        Ok("🚀 Spark-X2.5-4B active on http://127.0.0.1:8085/v1 (65k context, ~3.65 GB VRAM)".to_string())
    }

    /// Start or restart Ollama container with full GPU allocation
    pub fn start_ollama() -> Result<String, String> {
        // Stop spark to prevent CUDA OOM
        let _ = Command::new("docker").args(["rm", "-f", "spark-cuda-server"]).output();

        let ps_out = Command::new("docker")
            .args(["ps", "-a", "--format", "{{.Names}}"])
            .output()
            .map_err(|e| e.to_string())?;

        let names = String::from_utf8_lossy(&ps_out.stdout);
        if names.lines().any(|l| l.trim() == "ollama") {
            let status = Command::new("docker")
                .args(["restart", "ollama"])
                .status()
                .map_err(|e| e.to_string())?;

            if !status.success() {
                return Err("Failed to restart ollama container".to_string());
            }
        } else {
            let status = Command::new("docker")
                .args([
                    "run",
                    "-d",
                    "--rm",
                    "--name",
                    "ollama",
                    "--gpus",
                    "all",
                    "--cpuset-cpus=0-7",
                    "-p",
                    "11434:11434",
                    "-e",
                    "OLLAMA_NUM_THREADS=8",
                    "-e",
                    "OLLAMA_NUM_PARALLEL=1",
                    "-e",
                    "OLLAMA_FLASH_ATTENTION=1",
                    "-v",
                    "/save_data/ollama:/root/.ollama",
                    "ollama/ollama:latest",
                ])
                .status()
                .map_err(|e| e.to_string())?;

            if !status.success() {
                return Err("Failed to run ollama container".to_string());
            }
        }

        Ok("🦙 Ollama active on http://127.0.0.1:11434 (Full 4GB GPU VRAM available)".to_string())
    }

    /// Launch split hybrid mode (Spark 2GB + Ollama 2GB)
    pub fn start_hybrid(model_path_opt: Option<&str>) -> Result<String, String> {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        let default_model = format!("{}/Desktop/Spark-X2.5-4B-Q4_K_M.gguf", home);
        let model_path_str = model_path_opt.unwrap_or(&default_model);
        let model_path = Path::new(model_path_str);

        if !model_path.is_file() {
            return Err(format!("Model file not found at: {}", model_path.display()));
        }

        let fallback_dir = PathBuf::from(&home).join("Desktop");
        let model_dir = model_path.parent().unwrap_or(&fallback_dir);
        let model_file = model_path.file_name().unwrap().to_string_lossy();

        let _ = Command::new("docker").args(["rm", "-f", "spark-cuda-server"]).output();

        let status = Command::new("docker")
            .args([
                "run",
                "-d",
                "--rm",
                "--name",
                "spark-cuda-server",
                "--gpus",
                "all",
                "--cpuset-cpus=0-7",
                "--memory=1g",
                "-p",
                "8085:8080",
                "-v",
                &format!("{}:/models:ro", model_dir.display()),
                "ghcr.io/ggml-org/llama.cpp:server-cuda",
                "-m",
                &format!("/models/{}", model_file),
                "--host",
                "0.0.0.0",
                "--port",
                "8080",
                "-ngl",
                "20",
                "-fa",
                "1",
                "-ctk",
                "q4_0",
                "-ctv",
                "q4_0",
                "-c",
                "32768",
                "-t",
                "8",
            ])
            .status()
            .map_err(|e| e.to_string())?;

        if !status.success() {
            return Err("Failed to launch hybrid spark container".to_string());
        }

        Ok("⚖️  Hybrid split mode active (Spark @ ~2GB VRAM + Ollama available)".to_string())
    }

    /// Interactive terminal menu to switch modes
    pub fn switch_menu() -> Result<(), String> {
        println!("================================================================");
        println!("       🚀 op: GPU VRAM Orchestrator (4GB VRAM)                  ");
        println!("================================================================");
        println!("1) ⚡ Dedicated Spark-X2.5 GPU Mode   (100% VRAM to Spark @ 8085)");
        println!("2) 🦙 Dedicated Ollama Fleet Mode     (100% VRAM to Ollama @ 11434)");
        println!("3) ⚖️  Split VRAM Hybrid Mode          (Spark @ 2GB + Ollama @ 2GB)");
        println!("4) 📊 Show Live Engine Telemetry");
        println!("5) 🛑 Stop All Inference Engines");
        println!("----------------------------------------------------------------");
        print!("Select mode [1-5]: ");
        let _ = io::stdout().flush();

        let mut input = String::new();
        io::stdin().read_line(&mut input).map_err(|e| e.to_string())?;

        match input.trim() {
            "1" => {
                println!("🔄 Activating Dedicated Spark-X2.5 GPU Mode...");
                let msg = Self::start_spark(None)?;
                println!("{}", msg);
            }
            "2" => {
                println!("🔄 Activating Dedicated Ollama Fleet Mode...");
                let msg = Self::start_ollama()?;
                println!("{}", msg);
            }
            "3" => {
                println!("🔄 Activating Split VRAM Hybrid Mode...");
                let msg = Self::start_hybrid(None)?;
                println!("{}", msg);
            }
            "4" => {
                let st = Self::get_status();
                println!("Active Containers: {:?}", st.active_containers);
            }
            "5" => {
                let stopped = Self::stop_all()?;
                println!("Stopped: {:?}", stopped);
            }
            other => {
                println!("Invalid selection: '{}'", other);
            }
        }
        Ok(())
    }
}

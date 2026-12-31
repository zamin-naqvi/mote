use serde::Deserialize;
use serde_json::{Value, json};
use crate::sys;
use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

fn yes() -> bool {
    true
}
fn f16() -> String {
    "f16".into()
}
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Config {
    pub model: PathBuf,
    pub context: u32,
    pub threads: usize,
    /// KV cache type: f16, q8_0 or q4_0. Quantized caches fit 2-4x longer contexts.
    #[serde(default = "f16")]
    pub kv: String,
    /// Offload to the GPU through Vulkan. llama.cpp fits layers to free VRAM
    /// and keeps the rest (or MoE experts) in system RAM.
    #[serde(default = "yes")]
    pub gpu: bool,
    /// N-gram speculative decoding. Drafts repeated spans (code, quotes) without a draft model.
    #[serde(default = "yes")]
    pub spec: bool,
    /// Let reasoning models think before answering.
    #[serde(default)]
    pub think: bool,
    /// GPUs to use, e.g. ["Vulkan0","Vulkan1"]. Empty picks automatically; several split the model.
    #[serde(default)]
    pub devices: Vec<String>,
    /// Fixed port and key for the local API (127.0.0.1 only). 0 / empty picks a private random one.
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub key: String,
    /// Use the optional NVIDIA CUDA build of llama.cpp when it is installed.
    #[serde(default)]
    pub cuda: bool,
}
/// An OpenAI-compatible engine the user runs themselves (Ollama, vLLM, LM Studio, a router...).
/// Mote only talks to engines on this PC or the local network.
#[derive(Clone, Debug, Deserialize)]
pub struct External {
    pub url: String,
    #[serde(default)]
    pub key: String,
    pub model: String,
}
/// OpenAI chat messages, passed through as JSON: content can be text or an array
/// with images, and assistant/tool turns carry tool calls.
pub type Message = Value;
#[derive(Default, Deserialize)]
pub struct Request {
    pub config: Config,
    pub messages: Vec<Message>,
    pub temperature: f32,
    pub limit: u32,
    pub top_p: f32,
    #[serde(default = "min_p")]
    pub min_p: f32,
    #[serde(default = "repeat")]
    pub repeat_penalty: f32,
    /// Send the chat to one of the user's own engines instead of the bundled llama.cpp.
    #[serde(default)]
    pub engine: Option<External>,
    /// Tool definitions for Agent mode.
    #[serde(default)]
    pub tools: Option<Value>,
    /// Summarize older turns instead of dropping them when the context fills up.
    #[serde(default)]
    pub compact: bool,
}
fn min_p() -> f32 {
    0.05
}
fn repeat() -> f32 {
    1.05
}
#[derive(Clone)]
struct Endpoint {
    url: String,
    key: String,
}
struct Server {
    child: Child,
    config: Config,
    endpoint: Endpoint,
    /// How this process was started after automatic fallbacks.
    plan: Plan,
    /// Last lines llama.cpp wrote to stderr, used to explain load failures.
    log: Arc<Mutex<std::collections::VecDeque<String>>>,
    _job: sys::Job,
}
#[derive(Clone, Copy)]
struct Plan {
    cpu: bool,
    context: u32,
    plain: bool,
    /// Use the bundled Vulkan build even when the CUDA build is installed.
    vulkan: bool,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn(dir: &Path, config: Config) -> Result<Server, String> {
    let plan = Plan { cpu: !config.gpu, context: config.context, plain: false, vulkan: !config.cuda };
    spawn_with(dir, config, plan)
}
fn uses_cuda(dir: &Path, plan: &Plan) -> bool {
    !plan.vulkan && !plan.cpu && crate::gpu::ready(dir)
}
fn spawn_with(dir: &Path, config: Config, plan: Plan) -> Result<Server, String> {
    let cuda = uses_cuda(dir, &plan);
    let bin = if cuda { sys::exe(&crate::gpu::dir(dir), "llama-server") } else { sys::exe(&dir.join("runtime"), "llama-server") };
    if !bin.is_file() {
        return Err("Runtime missing. Keep the runtime folder beside the Mote app.".into());
    }
    if !config.model.is_file() {
        return Err("Model file missing. Open the model library and select a GGUF file.".into());
    }
    match crate::gguf::inspect(&config.model) {
        Some(h) if h.adapter => return Err(crate::gguf::ADAPTER_NOTICE.into()),
        Some(h) if h.projector => {
            return Err("This file is a vision projector (mmproj), not a chat model. Pick the matching chat model; Mote attaches the projector automatically.".into())
        }
        _ => {}
    }
    let port = if config.port > 0 {
        config.port
    } else {
        TcpListener::bind("127.0.0.1:0").and_then(|s| s.local_addr()).map_err(|e| e.to_string())?.port()
    };
    let key = if config.key.len() >= 16 {
        config.key.clone()
    } else {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    let job = sys::Job::new().map_err(|e| e.to_string())?;
    let mut command = Command::new(&bin);
    sys::background(&mut command, &bin);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("LLAMA_")
        {
            command.env_remove(k);
        }
    }
    // Auto KV cache: full precision reads prompts ~25% faster on this kind of hardware;
    // 8-bit halves the memory, which matters for long contexts.
    let kv = if config.kv == "auto" { if plan.context <= 32768 { "f16" } else { "q8_0" } } else { config.kv.as_str() };
    if !plan.plain {
        command.args(["-fa", "on"]);
        if kv != "f16" {
            command.args(["-ctk", kv, "-ctv", kv]);
        }
    }
    // Prompt cache: keep recent conversations in RAM so going back to a chat, retrying
    // or editing a message does not re-read the whole history. Sized to free memory.
    let cache_mib = (crate::sys::memory().1 / (8 << 20)).clamp(256, 4096);
    if plan.cpu {
        command.args(["-dev", "none"]);
    } else if config.devices.iter().any(|d| d.starts_with("CUDA") == cuda) {
        // Use the chosen GPUs; with several, llama.cpp splits the layers between them.
        let chosen: Vec<&str> = config.devices.iter().filter(|d| d.starts_with("CUDA") == cuda).map(String::as_str).collect();
        command.arg("-dev").arg(chosen.join(","));
        if chosen.len() > 1 {
            command.args(["--split-mode", "layer"]);
        }
    }
    if let Some(name) = config.model.file_stem() {
        command.arg("--alias").arg(name);
    }
    if let Some(projector) = crate::gguf::projector_for(&config.model) {
        command.arg("--mmproj").arg(projector);
    } else if config.spec && !plan.plain {
        // Speculative decoding is not supported together with a vision projector.
        command.args(["--spec-type", "ngram-mod"]);
    }
    let batch_threads = std::thread::available_parallelism()
        .map_or(config.threads, usize::from)
        .max(config.threads);
    let mut child = command
        .current_dir(bin.parent().unwrap())
        .arg("-m")
        .arg(&config.model)
        .args([
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--api-key",
            &key,
            "--offline",
            "--no-webui",
            "--no-slots",
            "--no-agent",
            "--no-context-shift",
            "-np",
            "1",
            "-cram",
            &if plan.plain { "0".to_string() } else { cache_mib.to_string() },
            "-b",
            if plan.plain { "512" } else { "2048" },
            "-ub",
            if plan.plain { "256" } else { "1024" },
            "--reasoning",
            if config.think { "auto" } else { "off" },
            "--reasoning-format",
            "deepseek",
            "-c",
            &plan.context.to_string(),
            "-t",
            &config.threads.to_string(),
            "-tb",
            &batch_threads.to_string(),
        ])
        .args(if plan.plain { vec!["-fa", "off"] } else { vec!["--cache-reuse", "256"] })
        // Some templates always think; a zero budget makes "Thinking off" really skip it.
        .args(if config.think { vec![] } else { vec!["--reasoning-budget", "0"] })
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not launch llama.cpp. {e}"))?;
    if let Err(error) = job.assign(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("Could not supervise llama.cpp. {error}"));
    }
    let log = Arc::new(Mutex::new(std::collections::VecDeque::new()));
    if let Some(err) = child.stderr.take() {
        let log = log.clone();
        thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                let mut l = log.lock().unwrap();
                if l.len() >= 80 {
                    l.pop_front();
                }
                l.push_back(line);
            }
        });
    }
    Ok(Server {
        child,
        config,
        endpoint: Endpoint {
            url: format!("http://127.0.0.1:{port}"),
            key,
        },
        plan,
        log,
        _job: job,
    })
}

/// GPUs llama.cpp can offload to, e.g. `Vulkan0: Intel(R) Iris(R) Xe Graphics (16237 MiB, 15469 MiB free)`.
pub fn devices(dir: &Path) -> Vec<Value> {
    let bin = sys::exe(&dir.join("runtime"), "llama-server");
    let mut cmd = Command::new(&bin);
    sys::background(&mut cmd, &bin);
    let Ok(out) = cmd.arg("--list-devices").current_dir(dir.join("runtime")).stdin(Stdio::null()).output() else {
        return vec![];
    };
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    text.lines().filter_map(parse_device).collect()
}
fn parse_device(line: &str) -> Option<Value> {
    let (id, rest) = line.trim().split_once(": ")?;
    if !id.chars().last()?.is_ascii_digit() || id.contains(' ') {
        return None;
    }
    let (name, mem) = rest.rsplit_once(" (")?;
    let mut nums = mem
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok());
    Some(json!({"id":id,"name":name,"total":nums.next()? << 20,"free":nums.next()? << 20}))
}

#[derive(Default, Clone)]
pub struct Engine(Arc<Mutex<Option<Server>>>);
impl Engine {
    pub fn unload(&self) {
        self.0.lock().unwrap().take();
    }
    fn alive(&self, endpoint: &Endpoint) -> bool {
        self.0.lock().unwrap().as_mut().is_some_and(|s| {
            s.endpoint.key == endpoint.key && matches!(s.child.try_wait(), Ok(None))
        })
    }
    /// Start (or reuse) the server for `config` and report when it can answer,
    /// so the first message does not wait for the model to load.
    pub fn preload(
        &self,
        dir: &Path,
        config: Config,
        emit: impl Fn(Value) + Send + 'static,
    ) -> Result<(), String> {
        if !valid_config(&config) {
            return Err("Invalid inference settings.".into());
        }
        let mut slot = self.0.lock().unwrap();
        if !slot
            .as_mut()
            .is_some_and(|s| s.config == config && matches!(s.child.try_wait(), Ok(None)))
        {
            slot.take();
            *slot = Some(spawn(dir, config)?);
        }
        let endpoint = slot.as_ref().unwrap().endpoint.clone();
        drop(slot);
        let engine = self.clone();
        let dir = dir.to_owned();
        thread::spawn(move || match engine.wait_ready(&dir, &local_agent(), endpoint, &emit) {
            Ok((_, context)) => emit(json!({"type":"preloaded","context":context})),
            Err(error) => emit(json!({"type":"preloadError","error":error})),
        });
        Ok(())
    }
    /// Wait until the server answers. If it dies while loading, retry on the CPU
    /// (GPU out of memory) or with a smaller context (RAM), else explain the failure.
    /// Returns the live endpoint and the context size actually in use.
    fn wait_ready(
        &self,
        dir: &Path,
        agent: &ureq::Agent,
        mut endpoint: Endpoint,
        emit: &impl Fn(Value),
    ) -> Result<(Endpoint, u32), String> {
        let mut start = Instant::now();
        loop {
            let auth = format!("Bearer {}", endpoint.key);
            if !self.alive(&endpoint) {
                let mut slot = self.0.lock().unwrap();
                // Preload and a chat can wait on the same server. If the other one already
                // restarted it with a fallback plan, follow the new server instead of failing.
                if let Some(s) = slot.as_mut() {
                    if s.endpoint.key != endpoint.key && matches!(s.child.try_wait(), Ok(None)) {
                        endpoint = s.endpoint.clone();
                        start = Instant::now();
                        continue;
                    }
                }
                let Some(server) = slot.as_ref().filter(|s| s.endpoint.key == endpoint.key) else {
                    return Err("The model was unloaded. Send your message again.".into());
                };
                // Give the log reader a moment to collect the last lines.
                thread::sleep(Duration::from_millis(150));
                let log: Vec<String> = server.log.lock().unwrap().iter().cloned().collect();
                let (config, mut plan) = (server.config.clone(), server.plan);
                let failure = diagnose(&log);
                match failure {
                    // The CUDA build failed for a reason other than memory: use the Vulkan build.
                    Failure::Other(_) if uses_cuda(dir, &plan) => {
                        plan.vulkan = true;
                        emit(json!({"type":"fallback","text":"The CUDA engine could not load this model, so Mote uses Vulkan."}));
                    }
                    Failure::GpuMemory if !plan.cpu => {
                        plan.cpu = true;
                        emit(json!({"type":"fallback","cpu":true,"model":config.model,"text":"Not enough GPU memory for this model, so it runs on the CPU."}));
                    }
                    Failure::GpuMemory | Failure::Memory if plan.context > 4096 => {
                        let smaller = (plan.context / 4).max(4096);
                        emit(json!({"type":"fallback","text":format!("Not enough memory for a {}K context, so Mote uses {}K.", plan.context / 1024, smaller / 1024)}));
                        plan.context = smaller;
                    }
                    // Last resort: plain settings that every model supports (no KV compression,
                    // no speculative decoding, no flash attention, small batches, CPU).
                    Failure::GpuMemory | Failure::Memory | Failure::Other(_) if !plan.plain => {
                        plan.plain = true;
                        plan.cpu = true;
                        plan.context = plan.context.min(8192);
                        emit(json!({"type":"fallback","text":"Retrying with the safest settings. It may be slower."}));
                    }
                    other => {
                        slot.take();
                        return Err(other.message());
                    }
                }
                *slot = Some(spawn_with(dir, config, plan)?);
                endpoint = slot.as_ref().unwrap().endpoint.clone();
                start = Instant::now();
                continue;
            }
            // Large models streamed from disk can take a while on the first load.
            if start.elapsed() > Duration::from_secs(600) {
                return Err("The model took too long to load. Try a smaller model.".into());
            }
            if agent
                .get(format!("{}/health", endpoint.url))
                .header("Authorization", &auth)
                .call()
                .is_ok_and(|r| r.status() == 200)
            {
                let context = self
                    .0
                    .lock()
                    .unwrap()
                    .as_ref()
                    .filter(|s| s.endpoint.key == endpoint.key)
                    .map_or(u32::MAX, |s| s.plan.context);
                return Ok((endpoint, context));
            }
            thread::sleep(Duration::from_millis(60));
        }
    }
    // Acquire the process before dispatch, so an immediate Stop cannot race with spawn.
    pub fn start(
        &self,
        dir: &Path,
        request: Request,
        emit: impl Fn(Value) + Send + 'static,
    ) -> Result<(), String> {
        if let Some(ext) = request.engine.clone() {
            let base = local_host(&ext.url)?;
            if ext.model.is_empty() || ext.model.len() > 256 || request.messages.is_empty() {
                return Err("Pick a model from your engine.".into());
            }
            thread::spawn(move || {
                emit(json!({"type":"ready"}));
                let auth = if ext.key.is_empty() { String::new() } else { format!("Bearer {}", ext.key) };
                match converse(&external_agent(), &base, &auth, Some(&ext.model), request, &emit) {
                    Ok(()) => emit(json!({"type":"done"})),
                    Err(error) => emit(json!({"type":"error","error":error})),
                }
            });
            return Ok(());
        }
        let config = &request.config;
        if !valid_config(config)
            || !(1..=32768).contains(&request.limit)
            || !(0.01..=1.0).contains(&request.top_p)
            || !(0.0..=1.0).contains(&request.min_p)
            || !(1.0..=2.0).contains(&request.repeat_penalty)
            || !(0.0..=2.0).contains(&request.temperature)
            || request.messages.is_empty()
        {
            return Err("Invalid inference settings.".into());
        }
        let mut slot = self.0.lock().unwrap();
        if !slot
            .as_mut()
            .is_some_and(|s| s.config == *config && matches!(s.child.try_wait(), Ok(None)))
        {
            slot.take();
            *slot = Some(spawn(dir, config.clone())?);
        }
        let endpoint = slot.as_ref().unwrap().endpoint.clone();
        let engine = self.clone();
        let dir = dir.to_owned();
        thread::spawn(move || match engine.generate(&dir, endpoint, request, &emit) {
            Ok(()) => emit(json!({"type":"done"})),
            Err(error) => emit(json!({"type":"error","error":error})),
        });
        Ok(())
    }

    fn generate(
        &self,
        dir: &Path,
        endpoint: Endpoint,
        mut request: Request,
        emit: &impl Fn(Value),
    ) -> Result<(), String> {
        let agent = local_agent();
        let (endpoint, context) = self.wait_ready(dir, &agent, endpoint, emit)?;
        request.config.context = request.config.context.min(context);
        let auth = format!("Bearer {}", endpoint.key);
        emit(json!({"type":"ready","context":request.config.context}));
        converse(&agent, &format!("{}/v1", endpoint.url), &auth, None, request, emit)
    }
}
/// Send a chat to an OpenAI-compatible server (the bundled llama.cpp or the user's engine)
/// and stream the reply. When the context is full, older turns are summarized or dropped.
fn converse(agent: &ureq::Agent, base: &str, auth: &str, model: Option<&str>, mut request: Request, emit: &impl Fn(Value)) -> Result<(), String> {
    let bundled = model.is_none();
    let root = base.trim_end_matches("/v1").to_owned();
    let mut compacted = false;
    loop {
        let template = json!({"messages":request.messages,"add_generation_prompt":true});
        let query = |route: &str, body: Value| -> Option<Value> {
            let mut res = agent.post(format!("{root}/{route}")).header("Authorization", auth).header("Content-Type", "application/json").send(body.to_string()).ok()?;
            if res.status() != 200 {
                return None;
            }
            serde_json::from_reader(res.body_mut().as_reader()).ok()
        };
        // Images and tools change the prompt size, so only pre-count plain text chats on llama.cpp.
        let plain = bundled && request.tools.is_none() && request.messages.iter().all(|m| m["content"].is_string());
        let count = if !plain { None } else { query("apply-template", template) }
            .and_then(|v| query("tokenize", json!({"content":v["prompt"].as_str()?,"add_special":true,"parse_special":true})))
            .and_then(|v| Some(v["tokens"].as_array()?.len() as u32));
        let mut limit = request.limit;
        if let Some(used) = count {
            let left = request.config.context.saturating_sub(used + 8);
            if left < request.limit.min(request.config.context / 3) {
                if request.compact && !compacted && compact(agent, base, auth, model, &mut request.messages, emit) {
                    compacted = true;
                    continue;
                }
                if trim_turn(&mut request.messages) {
                    emit(json!({"type":"trimmed"}));
                    continue;
                }
            }
            if left == 0 {
                return Err("Message exceeds context. Shorten it or increase context in Settings.".into());
            }
            limit = limit.min(left);
            emit(json!({"type":"usage","used":used}));
        }
        let mut payload = json!({"messages":request.messages,"temperature":request.temperature,"top_p":request.top_p,
            "stream":true,"stream_options":{"include_usage":true},"max_tokens":limit});
        if bundled {
            payload["min_p"] = json!(request.min_p);
            payload["repeat_penalty"] = json!(request.repeat_penalty);
            payload["cache_prompt"] = json!(true);
            payload["timings_per_token"] = json!(true);
        }
        if let Some(m) = model {
            payload["model"] = json!(m);
        }
        if let Some(tools) = &request.tools {
            payload["tools"] = tools.clone();
            payload["tool_choice"] = json!("auto");
        }
        let mut req = agent.post(format!("{base}/chat/completions")).header("Content-Type", "application/json");
        if !auth.is_empty() {
            req = req.header("Authorization", auth);
        }
        let mut response = req.send(payload.to_string()).map_err(|e| if bundled { format!("Local inference stopped. {e}") } else { format!("Your engine did not answer. {e}") })?;
        if response.status() == 200 {
            return read_stream(BufReader::new(response.body_mut().as_reader()), emit);
        }
        let body = response.body_mut().read_to_string().unwrap_or_default();
        let error = serde_json::from_str::<Value>(&body).unwrap_or_default();
        let msg = error["error"]["message"].as_str().or(error["error"].as_str()).or(error["detail"].as_str()).unwrap_or(if bundled { "Local model rejected this request." } else { "Your engine rejected this request." });
        if msg.to_lowercase().contains("context") || error["error"]["type"] == "exceed_context_size_error" {
            if request.compact && !compacted && compact(agent, base, auth, model, &mut request.messages, emit) {
                compacted = true;
                continue;
            }
            if trim_turn(&mut request.messages) {
                emit(json!({"type":"trimmed"}));
                continue;
            }
            return Err("This message exceeds the context window. Shorten it or increase context in Settings.".into());
        }
        return Err(msg.chars().take(400).collect());
    }
}
/// Auto-compaction: replace everything before the latest user turns with a short summary
/// written by the model itself, so long chats keep their facts instead of losing them.
fn compact(agent: &ureq::Agent, base: &str, auth: &str, model: Option<&str>, messages: &mut Vec<Message>, emit: &impl Fn(Value)) -> bool {
    let first = usize::from(messages.first().is_some_and(|m| m["role"] == "system"));
    // Keep the last two user turns (and everything after them) word for word.
    let users: Vec<usize> = messages.iter().enumerate().skip(first).filter(|(_, m)| m["role"] == "user").map(|(i, _)| i).collect();
    let Some(&keep_from) = users.iter().rev().nth(1).or(users.last()) else { return false };
    if keep_from <= first + 1 {
        return false;
    }
    let text = |m: &Message| match &m["content"] {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().map(|p| p["text"].as_str().unwrap_or("[image]")).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    };
    let transcript: String = messages[first..keep_from].iter().filter(|m| m["role"] == "user" || m["role"] == "assistant").map(|m| format!("{}: {}\n\n", m["role"].as_str().unwrap_or(""), text(m))).collect();
    let transcript: String = transcript.chars().rev().take(24000).collect::<Vec<_>>().into_iter().rev().collect();
    emit(json!({"type":"compacting"}));
    let mut body = json!({"messages":[
        {"role":"system","content":"You compress conversations. Write a concise summary of the conversation below so it can replace it: keep every fact, name, number, decision, code detail, open question and user preference. Use short bullet points. Do not add anything new."},
        {"role":"user","content":transcript}],"temperature":0.2,"max_tokens":700,"stream":false});
    if let Some(m) = model {
        body["model"] = json!(m);
    }
    let mut req = agent.post(format!("{base}/chat/completions")).header("Content-Type", "application/json");
    if !auth.is_empty() {
        req = req.header("Authorization", auth);
    }
    let Ok(mut res) = req.send(body.to_string()) else { return false };
    if res.status() != 200 {
        return false;
    }
    let Ok(v) = serde_json::from_reader::<_, Value>(res.body_mut().as_reader()) else { return false };
    let Some(summary) = v["choices"][0]["message"]["content"].as_str().map(str::trim).filter(|s| s.len() > 20) else { return false };
    let dropped = keep_from - first;
    messages.splice(first..keep_from, [json!({"role":"system","content":format!("Summary of the earlier part of this conversation:\n{summary}")})]);
    emit(json!({"type":"compacted","summary":summary,"dropped":dropped}));
    true
}
enum Failure {
    GpuMemory,
    Memory,
    Other(String),
}
impl Failure {
    fn message(self) -> String {
        match self {
            Failure::GpuMemory | Failure::Memory => {
                "Not enough memory to load this model, even with a 4K context. Close other apps or pick a smaller quantization (for example Q4_K_M or IQ3).".into()
            }
            Failure::Other(m) => m,
        }
    }
}
/// Turn llama.cpp's load log into a cause the user can act on.
fn diagnose(log: &[String]) -> Failure {
    let all = log.join("\n");
    let low = all.to_lowercase();
    if low.contains("outofdevicememory") || low.contains("out of device memory") || low.contains("failed to allocate vulkan") || low.contains("cudamalloc") {
        return Failure::GpuMemory;
    }
    if low.contains("failed to allocate") || low.contains("unable to allocate") || low.contains("bad_alloc") || low.contains("not enough memory") || low.contains("failed to create context") && low.contains("alloc") {
        return Failure::Memory;
    }
    if let Some(line) = log.iter().find(|l| l.contains("unknown model architecture")) {
        let arch = line.rsplit('\'').nth(1).unwrap_or("this one");
        return Failure::Other(format!("This model's architecture ({arch}) isn't supported by the llama.cpp version bundled with Mote yet."));
    }
    if low.contains("invalid magic") || low.contains("tensor data is not within") || low.contains("failed to read") || low.contains("corrupted") {
        return Failure::Other("The GGUF file looks damaged or incomplete. Download it again.".into());
    }
    if low.contains("mismatch between text model") {
        return Failure::Other("The vision projector (mmproj) belongs to a different model. Use the mmproj file published with this model.".into());
    }
    // The first error is the cause; later lines only repeat that loading failed.
    let generic = ["exiting due to", "failed to create context", "failed to create_context", "load_model: failed", "common_init"];
    let first = log.iter().find(|l| (l.contains(" E ") || l.to_lowercase().contains("error")) && !generic.iter().any(|g| l.contains(g)));
    match first.or_else(|| log.iter().rev().find(|l| l.contains(" E "))) {
        Some(line) => {
            let clean: String = line.split('\u{1b}').enumerate().map(|(i, part)| if i == 0 { part } else { part.split_once('m').map_or("", |(_, r)| r) }).collect();
            let msg = clean.rsplit_once(": ").map_or(clean.as_str(), |(_, m)| m).trim().trim_start_matches("error").trim_start_matches(':').trim().to_owned();
            Failure::Other(format!("llama.cpp could not load the model: {msg}"))
        }
        None => Failure::Other("Model stopped while loading. Check that the GGUF is a complete chat model.".into()),
    }
}
fn valid_config(config: &Config) -> bool {
    (512..=262144).contains(&config.context)
        && (1..=128).contains(&config.threads)
        && ["auto", "f16", "q8_0", "q4_0"].contains(&config.kv.as_str())
        && config.devices.len() <= 16
        && config.devices.iter().all(|d| !d.is_empty() && d.len() < 32 && d.bytes().all(|c| c.is_ascii_alphanumeric()))
        && (config.port == 0 || config.port >= 1024)
        && config.key.len() <= 128
        && config.key.bytes().all(|c| c.is_ascii_graphic())
}
/// Hosts Mote will talk to: this PC and private networks only, so chats never go online.
pub fn local_host(url: &str) -> Result<String, String> {
    let parsed = url::Url::parse(url.trim()).map_err(|_| "Enter a full address such as http://127.0.0.1:11434/v1".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("The address must start with http:// or https://".into());
    }
    let ok = match parsed.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80,
        Some(url::Host::Domain(d)) => {
            let d = d.to_ascii_lowercase();
            d == "localhost" || !d.contains('.') || [".local", ".lan", ".home", ".internal", ".home.arpa"].iter().any(|s| d.ends_with(s))
        }
        None => false,
    };
    if !ok {
        return Err("Mote only connects to engines on this PC or your local network, so your chats stay offline.".into());
    }
    let mut base = parsed.as_str().trim_end_matches('/').to_owned();
    if !base.ends_with("/v1") {
        base.push_str("/v1");
    }
    Ok(base)
}
fn external_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_per_read(Some(Duration::from_secs(600)))
        .build()
        .into()
}
/// List the models an OpenAI-compatible engine serves.
pub fn engine_models(url: &str, key: &str) -> Result<Vec<String>, String> {
    let base = local_host(url)?;
    let mut req = external_agent().get(format!("{base}/models"));
    if !key.is_empty() {
        req = req.header("Authorization", &format!("Bearer {key}"));
    }
    let mut res = req.call().map_err(|e| format!("Could not reach the engine. {e}"))?;
    if res.status() != 200 {
        return Err(format!("The engine answered with HTTP {}. Check the address and key.", res.status()));
    }
    let v: Value = serde_json::from_reader(res.body_mut().as_reader()).map_err(|_| "The engine did not return an OpenAI model list.".to_string())?;
    let mut ids: Vec<String> = v["data"].as_array().or(v["models"].as_array()).into_iter().flatten()
        .filter_map(|m| m["id"].as_str().or(m["name"].as_str()).or(m["model"].as_str()).map(str::to_owned))
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}
/// Loopback-only HTTP client for the private llama.cpp server.
fn local_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(1)))
        .timeout_per_read(Some(Duration::from_secs(180)))
        .build()
        .into()
}
fn trim_turn(messages: &mut Vec<Message>) -> bool {
    let first = usize::from(messages.first().is_some_and(|m| m["role"] == "system"));
    if let Some(next) = messages
        .iter()
        .enumerate()
        .skip(first + 1)
        .find(|(_, m)| m["role"] == "user")
        .map(|(i, _)| i)
    {
        messages.drain(first..next);
        true
    } else {
        false
    }
}
fn read_stream(reader: impl BufRead, emit: &impl Fn(Value)) -> Result<(), String> {
    let mut has_text = false;
    // Tool calls stream as fragments: (id, name, arguments) per index.
    let mut calls: Vec<(String, String, String)> = vec![];
    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        if data.trim() == "[DONE]" {
            let list: Vec<Value> = calls.iter().enumerate().filter(|(_, c)| !c.1.is_empty()).map(|(i, (id, name, args))| {
                let id = if id.is_empty() { format!("call_{i}") } else { id.clone() };
                json!({"id":id,"type":"function","function":{"name":name,"arguments":if args.trim().is_empty() {"{}"} else {args}}})
            }).collect();
            if !list.is_empty() {
                emit(json!({"type":"toolCalls","calls":list}));
                return Ok(());
            }
            return if has_text {
                Ok(())
            } else {
                Err("Empty response. Try another prompt or model.".into())
            };
        }
        let event: Value = serde_json::from_str(data).map_err(|e| e.to_string())?;
        if let Some(error) = event["error"]["message"].as_str() {
            return Err(error.to_owned());
        }
        let choice = &event["choices"][0];
        if let Some(used) = event["usage"]["total_tokens"].as_u64() {
            emit(json!({"type":"usage","used":used}));
        }
        if let Some(thought) = choice["delta"]["reasoning_content"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            has_text = true;
            emit(json!({"type":"thought","text":thought}));
        }
        if let Some(content) = choice["delta"]["content"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            has_text = true;
            emit(json!({"type":"token","text":content}));
        }
        for call in choice["delta"]["tool_calls"].as_array().into_iter().flatten() {
            let i = call["index"].as_u64().unwrap_or(calls.len().saturating_sub(1) as u64) as usize;
            if i >= calls.len() {
                calls.resize(i + 1, Default::default());
            }
            let slot = &mut calls[i];
            if let Some(id) = call["id"].as_str() {
                slot.0 = id.into();
            }
            if let Some(name) = call["function"]["name"].as_str().filter(|n| !n.is_empty()) {
                slot.1.push_str(name);
                emit(json!({"type":"toolDraft","name":slot.1}));
            }
            if let Some(args) = call["function"]["arguments"].as_str() {
                slot.2.push_str(args);
            }
        }
        if choice["finish_reason"] == "length" {
            emit(json!({"type":"limit"}))
        }
        if let Some(speed) = event["timings"]["predicted_per_second"].as_f64() {
            emit(json!({"type":"speed","speed":speed}));
        }
    }
    Err("Local model disconnected during its response.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "set MOTE_TEST_ADAPTER to an existing LoRA GGUF"]
    fn rejects_adapter_before_launch() {
        let model = PathBuf::from(std::env::var_os("MOTE_TEST_ADAPTER").unwrap());
        let result = spawn(
            Path::new("Mote"),
            Config {
                model,
                context: 131072,
                threads: 4,
                kv: f16(),
                gpu: false,
                spec: false,
                think: false,
                ..Default::default()
            },
        );
        assert_eq!(result.err().as_deref(), Some(crate::gguf::ADAPTER_NOTICE));
    }
    #[test]
    fn explains_failures() {
        let log = |s: &str| s.lines().map(str::to_owned).collect::<Vec<_>>();
        assert!(matches!(diagnose(&log("ggml_vulkan: vk::Device::allocateMemory: ErrorOutOfDeviceMemory")), Failure::GpuMemory));
        assert!(matches!(diagnose(&log("llama_model_load: error loading model: unknown model architecture: 'foo'")), Failure::Other(m) if m.contains("foo")));
        let m = diagnose(&log("0.1 E srv load_model: bad tensor shape\n0.2 E srv  server_run_i: exiting due to model loading error\u{1b}[0m"));
        assert!(matches!(m, Failure::Other(m) if m.ends_with("bad tensor shape")));
    }
    #[test]
    #[ignore = "set MOTE_TEST_BIG to a GGUF that does not fit on the GPU"]
    fn big_model_falls_back() {
        let dir = std::env::current_dir().unwrap().join("Mote");
        let engine = Engine::default();
        let request = Request {
            config: Config { model: PathBuf::from(std::env::var_os("MOTE_TEST_BIG").unwrap()), context: 131072, threads: 4, kv: "q8_0".into(), gpu: true, spec: true, think: false, ..Default::default() },
            messages: vec![json!({"role":"user","content":"What is the capital of France? One word."})],
            temperature: 0., top_p: 0.95, min_p: 0.05, repeat_penalty: 1.0, limit: 400, ..Default::default()
        };
        let (tx, rx) = std::sync::mpsc::channel();
        engine.start(&dir, request, move |v| tx.send(v).unwrap()).unwrap();
        let mut text = String::new();
        loop {
            let v = rx.recv_timeout(Duration::from_secs(900)).unwrap();
            if v["type"] != "token" && v["type"] != "thought" && v["type"] != "speed" && v["type"] != "usage" { println!("{v}") }
            match v["type"].as_str().unwrap() {
                "error" => panic!("{v}"),
                "done" => break,
                "token" => text.push_str(v["text"].as_str().unwrap()),
                _ => (),
            }
        }
        println!("reply: {text}");
        assert!(text.contains("Paris"));
    }
    #[test]
    #[ignore = "set MOTE_TEST_VISION to a vision GGUF with its mmproj beside it"]
    fn vision_sees_image() {
        use base64::Engine as _;
        // A 256x256 image: left half red, right half blue.
        let mut px = vec![0u8; 256 * 256 * 3];
        for (i, p) in px.chunks_mut(3).enumerate() {
            p.copy_from_slice(if i % 256 < 128 { &[220, 30, 30] } else { &[30, 60, 220] });
        }
        let mut jpg = vec![];
        jpeg_encoder::Encoder::new(&mut jpg, 90).encode(&px, 256, 256, jpeg_encoder::ColorType::Rgb).unwrap();
        let url = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpg));
        let dir = std::env::current_dir().unwrap().join("Mote");
        let engine = Engine::default();
        let request = Request {
            config: Config { model: PathBuf::from(std::env::var_os("MOTE_TEST_VISION").unwrap()), context: 8192, threads: 4, kv: "q8_0".into(), gpu: true, spec: true, think: false, ..Default::default() },
            messages: vec![json!({"role":"user","content":[{"type":"text","text":"Which two colors does this image show? Answer with just the two color names."},{"type":"image_url","image_url":{"url":url}}]})],
            temperature: 0., top_p: 0.95, min_p: 0.05, repeat_penalty: 1.0, limit: 40, ..Default::default()
        };
        let (tx, rx) = std::sync::mpsc::channel();
        engine.start(&dir, request, move |v| tx.send(v).unwrap()).unwrap();
        let mut text = String::new();
        loop {
            let v = rx.recv_timeout(Duration::from_secs(600)).unwrap();
            match v["type"].as_str().unwrap() {
                "error" => panic!("{v}"),
                "done" => break,
                "token" => text.push_str(v["text"].as_str().unwrap()),
                "fallback" | "ready" => println!("{v}"),
                _ => (),
            }
        }
        println!("reply: {text}");
        let low = text.to_lowercase();
        assert!(low.contains("red") && low.contains("blue"));
    }
    #[test]
    fn parses_devices() {
        let d = parse_device("  Vulkan0: Intel(R) Iris(R) Xe Graphics (16237 MiB, 15469 MiB free)").unwrap();
        assert_eq!(d["name"], "Intel(R) Iris(R) Xe Graphics");
        assert_eq!(d["total"], 16237u64 << 20);
        assert!(parse_device("Available devices:").is_none());
    }
    #[test]
    fn stream_reads_thoughts() {
        let s = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hmm\"}}]}\n\ndata: [DONE]\n";
        read_stream(s.as_bytes(), &|e| assert_eq!(e["type"], "thought")).unwrap();
    }
    #[test]
    fn stream_handles_unicode() {
        let s = ": comment\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"朝☀\"}}]}\r\n\ndata: [DONE]\n";
        read_stream(s.as_bytes(), &|e| assert_eq!(e["text"], "朝☀")).unwrap();
        assert!(read_stream(&b"data: [DONE]\n"[..], &|_| {}).is_err());
    }
    #[test]
    fn keeps_system_and_last_turn() {
        let mut msgs: Vec<_> = ["system", "user", "assistant", "user"]
            .iter()
            .map(|r| json!({"role":r,"content":""}))
            .collect();
        assert!(trim_turn(&mut msgs));
        assert!(!trim_turn(&mut msgs));
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0]["role"], "system");
    }
    #[test]
    #[ignore = "requires the offline bundle"]
    fn offline_chat() {
        let dir = std::env::current_dir().unwrap().join("Mote");
        let engine = Engine::default();
        for _ in 0..2 {
            let request = Request {
                config: Config {
                    model: dir.join("models/qwen2.5-0.5b-instruct-q4_k_m.gguf"),
                    context: 32768,
                    threads: 4,
                    kv: "q8_0".into(),
                    gpu: std::env::var_os("MOTE_TEST_CPU").is_none(),
                    spec: true,
                    think: false,
                    ..Default::default()
                },
                messages: vec![
                    json!({"role":"system","content":"You are a helpful assistant. Give clear, concise answers."}),
                    json!({"role":"user","content":"What is 2 + 2?"}),
                ],
                temperature: 0.,
                top_p: 0.95,
                min_p: 0.05,
                repeat_penalty: 1.0,
                limit: 32,
                ..Default::default()
            };
            let (tx, rx) = std::sync::mpsc::channel();
            engine
                .start(&dir, request, move |v| tx.send(v).unwrap())
                .unwrap();
            let mut text = String::new();
            loop {
                let v = rx.recv_timeout(Duration::from_secs(90)).unwrap();
                println!("{v}");
                match v["type"].as_str().unwrap() {
                    "error" => panic!("{v}"),
                    "done" => break,
                    "token" => text.push_str(v["text"].as_str().unwrap()),
                    _ => (),
                }
            }
            assert!(text.contains('4'));
        }
        engine.unload();
        assert!(engine.0.lock().unwrap().is_none());
    }
}

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::JobObjects::*;

fn yes() -> bool {
    true
}
fn f16() -> String {
    "f16".into()
}
#[derive(Clone, Debug, Deserialize, PartialEq)]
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
}
#[derive(Deserialize, Serialize)]
pub struct Message {
    pub role: String,
    pub content: String,
}
#[derive(Deserialize)]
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
    _job: OwnedHandle,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// A private job also reclaims the server after an unexpected desktop app exit.
fn create_job() -> std::io::Result<OwnedHandle> {
    unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let handle = OwnedHandle::from_raw_handle(raw);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&info) as u32,
        ) == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(handle)
    }
}
fn spawn(dir: &Path, config: Config) -> Result<Server, String> {
    let bin = dir.join("runtime/llama-server.exe");
    if !bin.is_file() {
        return Err("Runtime missing. Keep the runtime folder beside Mote.exe.".into());
    }
    if !config.model.is_file() {
        return Err("Model file missing. Open the model library and select a GGUF file.".into());
    }
    if crate::gguf::inspect(&config.model).is_some_and(|header| header.adapter) {
        return Err(crate::gguf::ADAPTER_NOTICE.into());
    }
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|s| s.local_addr())
        .map_err(|e| e.to_string())?
        .port();
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    let key = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let job = create_job().map_err(|e| e.to_string())?;
    let mut command = Command::new(&bin);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("LLAMA_")
        {
            command.env_remove(k);
        }
    }
    if config.kv != "f16" {
        command.args(["-ctk", &config.kv, "-ctv", &config.kv, "-fa", "on"]);
    }
    if !config.gpu {
        command.args(["-dev", "none"]);
    }
    if config.spec {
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
            "--log-disable",
            "-np",
            "1",
            "-cram",
            "0",
            "-b",
            "2048",
            "-ub",
            "512",
            "--cache-reuse",
            "256",
            "--reasoning",
            if config.think { "auto" } else { "off" },
            "--reasoning-format",
            "deepseek",
            "-c",
            &config.context.to_string(),
            "-t",
            &config.threads.to_string(),
            "-tb",
            &batch_threads.to_string(),
        ])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not launch llama.cpp. {e}"))?;
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
        let error = std::io::Error::last_os_error();
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("Could not supervise llama.cpp. {error}"));
    }
    Ok(Server {
        child,
        config,
        endpoint: Endpoint {
            url: format!("http://127.0.0.1:{port}"),
            key,
        },
        _job: job,
    })
}

/// GPUs llama.cpp can offload to, e.g. `Vulkan0: Intel(R) Iris(R) Xe Graphics (16237 MiB, 15469 MiB free)`.
pub fn devices(dir: &Path) -> Vec<Value> {
    let Ok(out) = Command::new(dir.join("runtime/llama-server.exe"))
        .arg("--list-devices")
        .current_dir(dir.join("runtime"))
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .output()
    else {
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
        thread::spawn(move || match engine.wait_ready(&local_agent(), &endpoint) {
            Ok(()) => emit(json!({"type":"preloaded"})),
            Err(error) => emit(json!({"type":"preloadError","error":error})),
        });
        Ok(())
    }
    fn wait_ready(&self, agent: &ureq::Agent, endpoint: &Endpoint) -> Result<(), String> {
        let auth = format!("Bearer {}", endpoint.key);
        let start = Instant::now();
        loop {
            if !self.alive(endpoint) {
                return Err(
                    "Model stopped. Check that the GGUF is compatible and fits in available RAM."
                        .into(),
                );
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
                return Ok(());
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
        thread::spawn(move || match engine.generate(endpoint, request, &emit) {
            Ok(()) => emit(json!({"type":"done"})),
            Err(error) => emit(json!({"type":"error","error":error})),
        });
        Ok(())
    }

    fn generate(
        &self,
        endpoint: Endpoint,
        mut request: Request,
        emit: &impl Fn(Value),
    ) -> Result<(), String> {
        let agent = local_agent();
        let auth = format!("Bearer {}", endpoint.key);
        self.wait_ready(&agent, &endpoint)?;
        emit(json!({"type":"ready"}));
        loop {
            let template = json!({"messages":request.messages,"add_generation_prompt":true});
            let query = |route: &str, body: Value| -> Option<Value> {
                let mut res = agent
                    .post(format!("{}/{route}", endpoint.url))
                    .header("Authorization", &auth)
                    .header("Content-Type", "application/json")
                    .send(body.to_string())
                    .ok()?;
                if res.status() != 200 {
                    return None;
                }
                serde_json::from_reader(res.body_mut().as_reader()).ok()
            };
            let count=query("apply-template",template)
                .and_then(|v|query("tokenize",json!({"content":v["prompt"].as_str()?,"add_special":true,"parse_special":true})))
                .and_then(|v|Some(v["tokens"].as_array()?.len() as u32));
            let mut limit = request.limit;
            if let Some(used) = count {
                let left = request.config.context.saturating_sub(used + 8);
                if left < request.limit.min(request.config.context / 3)
                    && trim_turn(&mut request.messages)
                {
                    emit(json!({"type":"trimmed"}));
                    continue;
                }
                if left == 0 {
                    return Err(
                        "Message exceeds context. Shorten it or increase context in Settings."
                            .into(),
                    );
                }
                limit = limit.min(left);
                emit(json!({"type":"usage","used":used}));
            }
            let payload = json!({"messages":request.messages,"temperature":request.temperature,
                "top_p":request.top_p,"min_p":request.min_p,"repeat_penalty":request.repeat_penalty,
                "stream":true,"stream_options":{"include_usage":true},"max_tokens":limit,"cache_prompt":true,
                "timings_per_token":true});
            let mut response = agent
                .post(format!("{}/v1/chat/completions", endpoint.url))
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .send(payload.to_string())
                .map_err(|e| format!("Local inference stopped. {e}"))?;
            if response.status() == 200 {
                return read_stream(BufReader::new(response.body_mut().as_reader()), emit);
            }
            let body = response.body_mut().read_to_string().unwrap_or_default();
            let error = serde_json::from_str::<Value>(&body).unwrap_or_default();
            let msg = error["error"]["message"]
                .as_str()
                .unwrap_or("Local model rejected this request.");
            if msg.to_lowercase().contains("context")
                || error["error"]["type"] == "exceed_context_size_error"
            {
                if trim_turn(&mut request.messages) {
                    emit(json!({"type":"trimmed"}));
                    continue;
                }
                return Err("This message exceeds the context window. Shorten it or increase context in Settings.".into());
            }
            return Err(msg.chars().take(400).collect());
        }
    }
}
fn valid_config(config: &Config) -> bool {
    (512..=262144).contains(&config.context)
        && (1..=128).contains(&config.threads)
        && ["f16", "q8_0", "q4_0"].contains(&config.kv.as_str())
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
    let first = usize::from(messages.first().is_some_and(|m| m.role == "system"));
    if let Some(next) = messages
        .iter()
        .enumerate()
        .skip(first + 1)
        .find(|(_, m)| m.role == "user")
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
    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        if data.trim() == "[DONE]" {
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
            },
        );
        assert_eq!(result.err().as_deref(), Some(crate::gguf::ADAPTER_NOTICE));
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
            .map(|r| Message {
                role: r.to_string(),
                content: String::new(),
            })
            .collect();
        assert!(trim_turn(&mut msgs));
        assert!(!trim_turn(&mut msgs));
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].role, "system");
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
                },
                messages: vec![
                    Message {
                        role: "system".into(),
                        content: "You are a helpful assistant. Give clear, concise answers.".into(),
                    },
                    Message {
                        role: "user".into(),
                        content: "What is 2 + 2?".into(),
                    },
                ],
                temperature: 0.,
                top_p: 0.95,
                min_p: 0.05,
                repeat_penalty: 1.0,
                limit: 32,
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

//! Datasets and fine-tuning on this PC. A model is expanded to full precision,
//! trained with llama.cpp's finetune tool, then saved back as an 8-bit GGUF in the models folder.
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}
pub fn list(dir: &Path) -> Value {
    let mut out: Vec<Value> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let p = e.path();
        if p.extension()? != "json" {
            return None;
        }
        let v: Value = serde_json::from_slice(&fs::read(&p).ok()?).ok()?;
        let rows = v["rows"].as_array().map_or(0, |r| r.len());
        let labelled = v["rows"].as_array().map_or(0, |r| r.iter().filter(|x| x["label"].as_str().is_some_and(|l| !l.is_empty())).count());
        // Characters that would be trained on, for the time estimate.
        let chars: usize = v["rows"].as_array().map_or(0, |r| r.iter().filter(|x| x["response"].as_str().is_some_and(|s| !s.trim().is_empty()))
            .map(|x| x["prompt"].as_str().map_or(0, str::len) + x["response"].as_str().map_or(0, str::len)).sum());
        Some(json!({"id":p.file_stem()?.to_string_lossy(),"name":v["name"],"rows":rows,"labelled":labelled,"labels":v["labels"],"updated":v["updated"],"chars":chars}))
    }).collect();
    out.sort_by(|a, b| b["updated"].as_u64().cmp(&a["updated"].as_u64()));
    json!(out)
}
pub fn load(dir: &Path, id: &str) -> Option<Value> {
    valid_id(id).then(|| fs::read(dir.join(format!("{id}.json"))).ok()).flatten().and_then(|b| serde_json::from_slice(&b).ok())
}
pub fn save(dir: &Path, id: &str, data: &Value) -> Result<(), String> {
    if !valid_id(id) {
        return Err("Bad dataset id".into());
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{id}.json"));
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(data).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(tmp, path).map_err(|e| e.to_string())
}
pub fn remove(dir: &Path, id: &str) {
    if valid_id(id) {
        let _ = fs::remove_file(dir.join(format!("{id}.json")));
    }
}
/// Read a file the user picked for import (CSV, JSONL, JSON or text). The UI parses it.
pub fn read_import(path: &Path) -> Result<String, String> {
    let mut bytes = vec![];
    fs::File::open(path).and_then(|f| f.take(64 << 20).read_to_end(&mut bytes)).map_err(|e| e.to_string())?;
    if bytes.len() >= 64 << 20 {
        return Err("Choose a file smaller than 64 MB.".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Write one example in the chat format the model was trained with.
pub fn format(arch: &str, model_name: &str, system: &str, prompt: &str, response: &str) -> String {
    let arch = arch.to_ascii_lowercase();
    let name = model_name.to_ascii_lowercase();
    let chatml = ["dolphin", "hermes", "chatml"].iter().any(|n| name.contains(n));
    if arch.starts_with("gemma") && !chatml {
        let user = if system.is_empty() { prompt.to_owned() } else { format!("{system}\n\n{prompt}") };
        return format!("<start_of_turn>user\n{user}<end_of_turn>\n<start_of_turn>model\n{response}<end_of_turn>\n");
    }
    if arch == "llama" && !chatml && !name.contains("qwen") {
        let sys = if system.is_empty() { String::new() } else { format!("<|start_header_id|>system<|end_header_id|>\n\n{system}<|eot_id|>") };
        return format!("{sys}<|start_header_id|>user<|end_header_id|>\n\n{prompt}<|eot_id|><|start_header_id|>assistant<|end_header_id|>\n\n{response}<|eot_id|>");
    }
    if arch.starts_with("phi3") {
        let sys = if system.is_empty() { String::new() } else { format!("<|system|>\n{system}<|end|>\n") };
        return format!("{sys}<|user|>\n{prompt}<|end|>\n<|assistant|>\n{response}<|end|>\n");
    }
    let sys = if system.is_empty() { String::new() } else { format!("<|im_start|>system\n{system}<|im_end|>\n") };
    format!("{sys}<|im_start|>user\n{prompt}<|im_end|>\n<|im_start|>assistant\n{response}<|im_end|>\n")
}

/// Parse a llama.cpp progress line such as
/// `train: [███   ] data=0000011/0000015 loss=1.02473±0.18667 acc=78.80±0.77% t=00:18:23 ETA=00:06:41`.
fn parse_progress(line: &str) -> Option<Value> {
    let kind = if line.trim_start().starts_with("train:") { "train" } else if line.trim_start().starts_with("val:") { "val" } else { return None };
    let field = |k: &str| line.split_whitespace().find_map(|w| w.strip_prefix(k)).map(str::to_owned);
    let (step, steps) = field("data=")?.split_once('/').map(|(a, b)| (a.parse::<u64>().ok(), b.parse::<u64>().ok()))?;
    let num = |s: Option<String>| s.and_then(|v| v.split(|c: char| !(c.is_ascii_digit() || c == '.')).next().and_then(|n| n.parse::<f64>().ok()));
    Some(json!({"kind":kind,"step":step?,"steps":steps?,"loss":num(field("loss=")),"acc":num(field("acc=")),"eta":field("ETA=")}))
}

#[derive(Default, Clone)]
pub struct Trainer {
    child: Arc<Mutex<Option<Child>>>,
    cancel: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
}
pub struct Job {
    pub model: PathBuf,
    pub rows: Vec<(String, String, String)>,
    pub epochs: u32,
    pub lr: f32,
    pub context: u32,
    pub name: String,
}
impl Trainer {
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(c) = self.child.lock().unwrap().as_mut() {
            let _ = c.kill();
        }
    }
    pub fn start(&self, runtime: PathBuf, models: PathBuf, work: PathBuf, job: Job, emit: impl Fn(Value) + Send + 'static) -> Result<(), String> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err("A training run is already going.".into());
        }
        self.cancel.store(false, Ordering::SeqCst);
        let me = self.clone();
        thread::spawn(move || {
            let result = me.run(&runtime, &models, &work, job, &emit);
            let _ = fs::remove_dir_all(&work);
            me.busy.store(false, Ordering::SeqCst);
            match result {
                Ok(path) => emit(json!({"type":"trainDone","path":path})),
                Err(e) if me.cancel.load(Ordering::SeqCst) => emit(json!({"type":"trainDone","error":"Training stopped.","cancelled":true,"detail":e})),
                Err(e) => emit(json!({"type":"trainDone","error":e})),
            }
        });
        Ok(())
    }
    /// Run a tool, forwarding progress lines; returns the last lines on failure.
    fn tool(&self, mut cmd: Command, emit: &impl Fn(Value), phase: &str) -> Result<(), String> {
        let bin = PathBuf::from(cmd.get_program());
        crate::sys::background(&mut cmd, &bin);
        let job = crate::sys::Job::new().map_err(|e| e.to_string())?;
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Could not start {}. {e}", bin.display()))?;
        let _ = job.assign(&child);
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        *self.child.lock().unwrap() = Some(child);
        let tail = Arc::new(Mutex::new(std::collections::VecDeque::<String>::new()));
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let readers: Vec<_> = [Box::new(out) as Box<dyn Read + Send>, Box::new(err)].into_iter().map(|mut r| {
            let tx = tx.clone();
            thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let mut line = Vec::new();
                while let Ok(n) = r.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    for &b in &buf[..n] {
                        if b == b'\n' || b == b'\r' {
                            if !line.is_empty() {
                                let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
                                line.clear();
                            }
                        } else {
                            line.push(b);
                        }
                    }
                }
                if !line.is_empty() {
                    let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
                }
            })
        }).collect();
        drop(tx);
        let mut epoch = 0u64;
        for line in rx {
            if let Some(rest) = line.split(" epoch ").nth(1) {
                epoch = rest.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(epoch);
            }
            if let Some(mut p) = parse_progress(&line) {
                p["type"] = json!("trainProgress");
                p["phase"] = json!(phase);
                p["epoch"] = json!(epoch);
                emit(p);
            }
            let mut t = tail.lock().unwrap();
            if t.len() > 30 {
                t.pop_front();
            }
            t.push_back(line);
        }
        for r in readers {
            let _ = r.join();
        }
        let status = self.child.lock().unwrap().take().map(|mut c| c.wait());
        if self.cancel.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        match status {
            Some(Ok(s)) if s.success() => Ok(()),
            Some(Ok(s)) if tail.lock().unwrap().is_empty() => {
                Err(format!("The {phase} tool could not start (exit code {:#x}). A runtime file may be missing; reinstall Mote.", s.code().unwrap_or(-1) as u32))
            }
            _ => {
                let t = tail.lock().unwrap();
                let low: String = t.iter().cloned().collect::<Vec<_>>().join("\n");
                if low.contains("failed to allocate") || low.contains("bad_alloc") || low.contains("out of memory") {
                    return Err("Not enough memory to train this model. Pick a smaller model (0.5B to 1.5B) or a shorter context.".into());
                }
                if low.to_lowercase().contains("no space") {
                    return Err("Not enough free disk space for the full-precision copy.".into());
                }
                let last = t.iter().rev().find(|l| l.contains("error") || l.contains(" E ")).or(t.back()).cloned().unwrap_or_default();
                Err(format!("The {phase} step failed. {}", last.trim()))
            }
        }
    }
    fn run(&self, runtime: &Path, models: &Path, work: &Path, job: Job, emit: &impl Fn(Value)) -> Result<PathBuf, String> {
        let quantize = crate::sys::exe(runtime, "llama-quantize");
        let finetune = crate::sys::exe(runtime, "llama-finetune");
        if !quantize.is_file() || !finetune.is_file() {
            return Err("The training tools are missing from the runtime folder. Reinstall Mote.".into());
        }
        let header = crate::gguf::inspect(&job.model).ok_or("This is not a readable GGUF model.")?;
        if header.adapter || header.projector {
            return Err("Pick a complete chat model to train.".into());
        }
        if job.rows.is_empty() {
            return Err("The dataset has no examples with an answer.".into());
        }
        fs::create_dir_all(work).map_err(|e| e.to_string())?;
        let model_name = job.model.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        emit(json!({"type":"trainProgress","phase":"prepare","text":"Writing the training text"}));
        let mut text = String::new();
        for (system, prompt, response) in &job.rows {
            text += &format(&header.arch, &model_name, system, prompt, response);
        }
        // Small datasets are repeated so each epoch has enough training windows.
        let base = text.clone();
        while text.len() / 3 < (job.context as usize) * 8 && text.len() < 4 << 20 {
            text += &base;
        }
        fs::write(work.join("data.txt"), &text).map_err(|e| e.to_string())?;
        let threads = thread::available_parallelism().map_or(4, usize::from).to_string();

        emit(json!({"type":"trainProgress","phase":"convert","text":"Expanding the model to full precision"}));
        let f32 = work.join("base-f32.gguf");
        let mut cmd = Command::new(&quantize);
        cmd.current_dir(runtime).arg("--allow-requantize").arg(&job.model).arg(&f32).arg("F32").arg(&threads);
        self.tool(cmd, emit, "convert")?;

        emit(json!({"type":"trainProgress","phase":"train","text":"Training","epochs":job.epochs}));
        let tuned = work.join("tuned-f32.gguf");
        let ctx = job.context.to_string();
        let mut cmd = Command::new(&finetune);
        cmd.current_dir(runtime).arg("-m").arg(&f32).arg("-f").arg(work.join("data.txt"))
            .args(["-c", &ctx, "-b", &ctx, "-ub", &ctx, "-epochs", &job.epochs.to_string(), "-lr", &format!("{:e}", job.lr), "-val-split", "0.1", "-t", &threads])
            .arg("-o").arg(&tuned);
        self.tool(cmd, emit, "train")?;
        let _ = fs::remove_file(&f32);

        emit(json!({"type":"trainProgress","phase":"save","text":"Saving the trained model"}));
        let clean: String = job.name.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '-' }).take(80).collect();
        let mut out = models.join(format!("{}-q8_0.gguf", clean.trim_matches('-')));
        let mut n = 2;
        while out.exists() {
            out = models.join(format!("{}-{n}-q8_0.gguf", clean.trim_matches('-')));
            n += 1;
        }
        let mut cmd = Command::new(&quantize);
        cmd.current_dir(runtime);
        // finetune records its training window as the context length; restore the base model's.
        if let (Some(context), false) = (header.context, header.arch.is_empty()) {
            cmd.arg("--override-kv").arg(format!("{}.context_length=int:{context}", header.arch));
        }
        cmd.arg(&tuned).arg(&out).arg("Q8_0").arg(&threads);
        self.tool(cmd, emit, "save")?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_chat_templates() {
        assert!(format("qwen3", "Qwen3-4B", "", "hi", "hello").starts_with("<|im_start|>user\nhi<|im_end|>"));
        assert!(format("llama", "Llama-3.2-3B", "", "hi", "hello").contains("<|start_header_id|>assistant"));
        assert!(format("llama", "Dolphin3.0-Llama3.1-8B", "", "hi", "hello").contains("<|im_start|>"));
        assert!(format("gemma3", "gemma-3-4b", "be brief", "hi", "hello").starts_with("<start_of_turn>user\nbe brief\n\nhi"));
    }
    #[test]
    fn reads_progress() {
        let p = parse_progress("train: [███   ] data=0000011/0000015 loss=1.02473±0.18667 acc=78.80±0.77% t=00:18:23 ETA=00:06:41 ").unwrap();
        assert_eq!(p["step"], 11);
        assert_eq!(p["steps"], 15);
        assert!((p["loss"].as_f64().unwrap() - 1.02473).abs() < 1e-4);
        assert_eq!(p["eta"], "00:06:41");
        assert!(parse_progress("val:   [██] data=0000002/0000002 loss=1.9±0.05 acc=58.98±2.18% t=00:00:05 ETA=00:00:00").is_some());
    }
}

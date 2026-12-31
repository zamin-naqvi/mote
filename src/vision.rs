//! Image datasets, labelling and YOLO training on this PC.
//! Datasets live in `vision/sets/<id>/` (meta.json, images/, thumbs/). The YOLO tools
//! (uv, a private Python, PyTorch for the CPU and Ultralytics) are installed once into
//! `vision/tools/` when the user asks; after that everything runs offline.
use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

const UV_VERSION: &str = "0.14.0";
#[cfg(windows)]
const UV_ASSET: (&str, &str) = ("uv-x86_64-pc-windows-msvc.zip", "4599e5fcab7f4eb1c1524c2ead0a95f825971b5d32015cdc22477193b4b7e27f");
#[cfg(target_os = "linux")]
const UV_ASSET: (&str, &str) = ("uv-x86_64-unknown-linux-gnu.tar.gz", "5ef099434875a9c9178db4c6d058b829f9b0619aaf9258ee38dec848acc216b9");
#[cfg(target_os = "macos")]
const UV_ASSET: (&str, &str) = ("uv-aarch64-apple-darwin.tar.gz", "9f29a3f22aff771cb5695eb5e3f77e359177e6d09ea0278b0aa3928ec6b63fb1");
/// PyTorch build for this PC: CUDA on NVIDIA GPUs (Metal/MPS is built into the macOS wheels),
/// otherwise the smaller CPU build.
fn torch_index() -> &'static str {
    if cfg!(target_os = "macos") {
        return "https://download.pytorch.org/whl/cpu";
    }
    let mut cmd = Command::new("nvidia-smi");
    crate::sys::background(&mut cmd, Path::new("nvidia-smi"));
    let nvidia = cmd.arg("-L").stdout(Stdio::piped()).stderr(Stdio::null()).output()
        .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("GPU"));
    if nvidia { "https://download.pytorch.org/whl/cu126" } else { "https://download.pytorch.org/whl/cpu" }
}
const WEIGHTS_URL: &str = "https://github.com/ultralytics/assets/releases/download/v8.3.0/yolov8n.pt";
const PACKAGES: &[&str] = &["torch", "torchvision", "ultralytics>=8.3,<9", "onnx", "onnxslim", "onnxruntime"];
const WORKER: &str = include_str!("yolo_worker.py");
const MAX_IMAGE: usize = 25 << 20;

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}
fn valid_file(f: &str) -> bool {
    !f.is_empty() && f.len() <= 80 && !f.starts_with('.') && f.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)) && f.ends_with(".jpg")
}
fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 80 && !n.starts_with('.') && n.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}
pub fn clean_name(n: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_ascii_alphanumeric() || "-_".contains(c) { c } else { '-' }).take(60).collect();
    let s = s.trim_matches('-').to_owned();
    if s.is_empty() { "yolo-model".into() } else { s }
}

pub struct Vision {
    pub root: PathBuf,
}
impl Vision {
    pub fn new(data: &Path) -> Vision {
        Vision { root: data.join("vision") }
    }
    fn sets(&self) -> PathBuf {
        self.root.join("sets")
    }
    fn set(&self, id: &str) -> PathBuf {
        self.sets().join(id)
    }
    pub fn tools(&self) -> PathBuf {
        self.root.join("tools")
    }
    pub fn models(&self) -> PathBuf {
        self.root.join("models")
    }
    /// The venv's own launcher, used only while installing packages.
    pub fn venv_python(&self) -> PathBuf {
        let env = self.tools().join("env");
        if cfg!(windows) { env.join("Scripts").join("python.exe") } else { env.join("bin").join("python") }
    }
    fn site_packages(&self) -> PathBuf {
        let env = self.tools().join("env");
        if cfg!(windows) { env.join("Lib").join("site-packages") } else { env.join("lib").join("python3.12").join("site-packages") }
    }
    /// The private Python itself. Mote runs it with the venv's packages on PYTHONPATH, which
    /// keeps working after the data folder moves (uv's venv launcher stores absolute paths).
    fn python(&self) -> PathBuf {
        let exe = |dir: &Path| if cfg!(windows) { dir.join("python.exe") } else { dir.join("bin").join("python3") };
        fs::read_dir(self.tools().join("python")).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("cpython-3.12")))
            .map(|p| exe(&p)).find(|p| p.is_file())
            .unwrap_or_else(|| self.tools().join("python").join("missing"))
    }
    pub fn base_weights(&self) -> PathBuf {
        self.tools().join("weights").join("yolov8n.pt")
    }
    pub fn ready(&self) -> bool {
        self.tools().join("ready").is_file() && self.python().is_file() && self.site_packages().is_dir() && self.base_weights().is_file()
    }

    // ---------- datasets ----------
    pub fn list(&self) -> Value {
        let mut out: Vec<Value> = fs::read_dir(self.sets()).into_iter().flatten().flatten().filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            if !valid_id(&id) {
                return None;
            }
            let meta: Value = serde_json::from_slice(&fs::read(e.path().join("meta.json")).ok()?).ok()?;
            let images = meta["images"].as_array().map_or(0, |a| a.len());
            let labelled = meta["images"].as_array().map_or(0, |a| a.iter().filter(|i| i["boxes"].as_array().is_some_and(|b| !b.is_empty()) || i["empty"] == true).count());
            let cover = meta["images"].as_array().and_then(|a| a.first()).and_then(|i| i["file"].as_str()).and_then(|f| self.thumb(&id, f));
            Some(json!({"id":id,"name":meta["name"],"classes":meta["classes"],"images":images,"labelled":labelled,"updated":meta["updated"],"cover":cover}))
        }).collect();
        out.sort_by(|a, b| b["updated"].as_u64().cmp(&a["updated"].as_u64()));
        json!(out)
    }
    fn thumb(&self, id: &str, file: &str) -> Option<String> {
        let bytes = fs::read(self.set(id).join("thumbs").join(file)).ok()?;
        Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    }
    /// Dataset with a thumbnail data URL for every image.
    pub fn load(&self, id: &str) -> Option<Value> {
        if !valid_id(id) {
            return None;
        }
        let mut meta: Value = serde_json::from_slice(&fs::read(self.set(id).join("meta.json")).ok()?).ok()?;
        let thumbs: Vec<Value> = meta["images"].as_array().into_iter().flatten().map(|i| json!(i["file"].as_str().and_then(|f| self.thumb(id, f)))).collect();
        meta["thumbs"] = json!(thumbs);
        Some(meta)
    }
    pub fn save(&self, id: &str, meta: &Value) -> Result<(), String> {
        if !valid_id(id) {
            return Err("Bad dataset id".into());
        }
        let dir = self.set(id);
        fs::create_dir_all(dir.join("images")).map_err(|e| e.to_string())?;
        fs::create_dir_all(dir.join("thumbs")).map_err(|e| e.to_string())?;
        let mut meta = meta.clone();
        if let Some(o) = meta.as_object_mut() {
            o.remove("thumbs");
        }
        let tmp = dir.join("meta.tmp");
        fs::write(&tmp, serde_json::to_vec(&meta).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        fs::rename(tmp, dir.join("meta.json")).map_err(|e| e.to_string())
    }
    pub fn remove(&self, id: &str) {
        if valid_id(id) {
            let _ = fs::remove_dir_all(self.set(id));
        }
    }
    fn decode(data: &str) -> Result<Vec<u8>, String> {
        let b64 = data.strip_prefix("data:image/jpeg;base64,").ok_or("Images are stored as JPEG.")?;
        if b64.len() > MAX_IMAGE * 4 / 3 {
            return Err("This image is too large.".into());
        }
        base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())
    }
    /// Store one image (already resized to JPEG by the UI) and its thumbnail.
    pub fn add_image(&self, id: &str, file: &str, data: &str, thumb: &str) -> Result<(), String> {
        if !valid_id(id) || !valid_file(file) {
            return Err("Bad image name".into());
        }
        let dir = self.set(id);
        fs::create_dir_all(dir.join("images")).map_err(|e| e.to_string())?;
        fs::create_dir_all(dir.join("thumbs")).map_err(|e| e.to_string())?;
        fs::write(dir.join("images").join(file), Self::decode(data)?).map_err(|e| e.to_string())?;
        fs::write(dir.join("thumbs").join(file), Self::decode(thumb)?).map_err(|e| e.to_string())
    }
    pub fn remove_image(&self, id: &str, file: &str) {
        if valid_id(id) && valid_file(file) {
            let _ = fs::remove_file(self.set(id).join("images").join(file));
            let _ = fs::remove_file(self.set(id).join("thumbs").join(file));
        }
    }
    pub fn image(&self, id: &str, file: &str) -> Option<String> {
        if !valid_id(id) || !valid_file(file) {
            return None;
        }
        let bytes = fs::read(self.set(id).join("images").join(file)).ok()?;
        Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    }
    pub fn image_path(&self, id: &str, file: &str) -> Option<PathBuf> {
        (valid_id(id) && valid_file(file)).then(|| self.set(id).join("images").join(file)).filter(|p| p.is_file())
    }

    // ---------- trained models ----------
    pub fn trained(&self) -> Value {
        let mut out: Vec<Value> = fs::read_dir(self.models()).into_iter().flatten().flatten().filter_map(|e| {
            let p = e.path();
            if p.extension()? != "pt" {
                return None;
            }
            let name = p.file_stem()?.to_string_lossy().into_owned();
            let info: Value = fs::read(p.with_extension("json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            Some(json!({"name":name,"path":p,"size":p.metadata().ok()?.len(),"classes":info["classes"],"map50":info["map50"],"epochs":info["epochs"],"dataset":info["dataset"],"created":info["created"]}))
        }).collect();
        out.sort_by(|a, b| b["created"].as_u64().cmp(&a["created"].as_u64()));
        json!(out)
    }
    pub fn model_path(&self, name: &str) -> Option<PathBuf> {
        if name == "yolov8n" {
            return Some(self.base_weights()).filter(|p| p.is_file());
        }
        valid_name(name).then(|| self.models().join(format!("{name}.pt"))).filter(|p| p.is_file())
    }
    pub fn remove_model(&self, name: &str) {
        if valid_name(name) {
            for e in fs::read_dir(self.models()).into_iter().flatten().flatten() {
                let f = e.file_name().to_string_lossy().into_owned();
                if f == format!("{name}.pt") || f == format!("{name}.json") || f.starts_with(&format!("{name}.")) || f == format!("{name}_openvino_model") {
                    let p = e.path();
                    let _ = if p.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) };
                }
            }
        }
    }

    /// Write the dataset in YOLO layout (images/{train,val}, labels/{train,val}, data.yaml).
    fn export_yolo(&self, id: &str, work: &Path) -> Result<(PathBuf, Vec<String>, usize), String> {
        let meta: Value = serde_json::from_slice(&fs::read(self.set(id).join("meta.json")).map_err(|_| "Dataset not found.")?).map_err(|e| e.to_string())?;
        let classes: Vec<String> = meta["classes"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_owned)).collect();
        if classes.is_empty() {
            return Err("Add at least one class (for example car or person) and label some images.".into());
        }
        let images: Vec<&Value> = meta["images"].as_array().into_iter().flatten()
            .filter(|i| i["boxes"].as_array().is_some_and(|b| !b.is_empty()) || i["empty"] == true).collect();
        if images.len() < 2 {
            return Err("Label at least 2 images first. 20 or more per class gives useful results.".into());
        }
        let _ = fs::remove_dir_all(work);
        for d in ["images/train", "images/val", "labels/train", "labels/val"] {
            fs::create_dir_all(work.join(d)).map_err(|e| e.to_string())?;
        }
        // Every 7th image goes to validation; tiny sets validate on the training images.
        let val_every = 7;
        let mut val_count = 0;
        for (n, img) in images.iter().enumerate() {
            let file = img["file"].as_str().unwrap_or_default();
            if !valid_file(file) {
                continue;
            }
            let split = if images.len() >= 8 && n % val_every == val_every - 1 { "val" } else { "train" };
            if split == "val" {
                val_count += 1;
            }
            let src = self.set(id).join("images").join(file);
            let mut lines = String::new();
            for b in img["boxes"].as_array().into_iter().flatten() {
                let v: Vec<f64> = b.as_array().into_iter().flatten().filter_map(|x| x.as_f64()).collect();
                if v.len() == 5 && (v[0] as usize) < classes.len() && v[3] > 0.0 && v[4] > 0.0 {
                    lines += &format!("{} {:.6} {:.6} {:.6} {:.6}\n", v[0] as usize, v[1].clamp(0.0, 1.0), v[2].clamp(0.0, 1.0), v[3].min(1.0), v[4].min(1.0));
                }
            }
            let stem = file.trim_end_matches(".jpg");
            for s in if images.len() < 8 { vec!["train", "val"] } else { vec![split] } {
                fs::copy(&src, work.join("images").join(s).join(file)).map_err(|e| format!("Could not copy {file}. {e}"))?;
                fs::write(work.join("labels").join(s).join(format!("{stem}.txt")), &lines).map_err(|e| e.to_string())?;
            }
        }
        let _ = val_count;
        let yaml = format!("path: {}\ntrain: images/train\nval: images/val\nnames: {}\n", json!(work.to_string_lossy()), json!(classes));
        let data = work.join("data.yaml");
        fs::write(&data, yaml).map_err(|e| e.to_string())?;
        Ok((data, classes, images.len()))
    }
}

/// Runs setup and the Python worker one job at a time.
#[derive(Default, Clone)]
pub struct Worker {
    child: Arc<Mutex<Option<Child>>>,
    cancel: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
}
pub fn download(url: &str, to: &Path, sha: Option<&str>, emit: &impl Fn(Value), label: &str) -> Result<(), String> {
    let mut res = crate::hub::client().get(url).call().map_err(|e| format!("Download failed. {e}"))?;
    let total = res.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let mut reader = res.body_mut().as_reader();
    let mut file = fs::File::create(to).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let (mut got, mut last) = (0u64, std::time::Instant::now());
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Download failed. {e}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        if last.elapsed().as_millis() > 300 {
            last = std::time::Instant::now();
            emit(json!({"type":"vSetupProgress","text":format!("{label} · {:.1} of {:.1} MB", got as f64 / 1e6, total as f64 / 1e6)}));
        }
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if let Some(want) = sha {
        if digest != want {
            let _ = fs::remove_file(to);
            return Err("The download did not match its checksum.".into());
        }
    }
    Ok(())
}
impl Worker {
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(c) = self.child.lock().unwrap().as_mut() {
            let _ = c.kill();
        }
    }
    fn begin(&self) -> Result<(), String> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err("Another YOLO task is running. Wait or stop it first.".into());
        }
        self.cancel.store(false, Ordering::SeqCst);
        Ok(())
    }
    /// Run a program, calling `line` for every output line. Returns the last lines on failure.
    fn run(&self, mut cmd: Command, line: &mut dyn FnMut(&str)) -> Result<(), String> {
        let bin = PathBuf::from(cmd.get_program());
        crate::sys::background(&mut cmd, &bin);
        let job = crate::sys::Job::new().map_err(|e| e.to_string())?;
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Could not start {}. {e}", bin.display()))?;
        let _ = job.assign(&child);
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        for r in [Box::new(child.stdout.take().unwrap()) as Box<dyn Read + Send>, Box::new(child.stderr.take().unwrap())] {
            let tx = tx.clone();
            thread::spawn(move || {
                for l in BufReader::new(r).split(b'\n').map_while(Result::ok) {
                    let s = String::from_utf8_lossy(&l).trim_end_matches('\r').to_owned();
                    for part in s.split('\r') {
                        let _ = tx.send(part.to_owned());
                    }
                }
            });
        }
        drop(tx);
        *self.child.lock().unwrap() = Some(child);
        let mut tail = std::collections::VecDeque::new();
        for l in rx {
            line(&l);
            if tail.len() > 25 {
                tail.pop_front();
            }
            tail.push_back(l);
        }
        let status = self.child.lock().unwrap().take().map(|mut c| c.wait());
        if self.cancel.load(Ordering::SeqCst) {
            return Err("Stopped.".into());
        }
        match status {
            Some(Ok(s)) if s.success() => Ok(()),
            _ => {
                let last = tail.iter().rev().find(|l| l.starts_with("MOTE ") && l.contains("\"error\"")).and_then(|l| serde_json::from_str::<Value>(&l[5..]).ok()).and_then(|v| v["text"].as_str().map(str::to_owned))
                    .or_else(|| tail.iter().rev().find(|l| l.to_lowercase().contains("error")).cloned())
                    .or_else(|| tail.back().cloned()).unwrap_or_default();
                let low = last.to_lowercase();
                if low.contains("out of memory") || low.contains("not enough memory") || low.contains("defaultcpuallocator") {
                    return Err("Not enough memory. Use a smaller image size or batch.".into());
                }
                Err(last.chars().take(500).collect())
            }
        }
    }
    fn python(&self, v: &Vision, args: &Value) -> Command {
        self.python_net(v, args, false)
    }
    /// `online` is only used to download base models during setup.
    fn python_net(&self, v: &Vision, args: &Value, online: bool) -> Command {
        let mut cmd = Command::new(v.python());
        cmd.env("PYTHONPATH", v.site_packages()).env("PYTHONNOUSERSITE", "1");
        let work = v.tools().join("work");
        let _ = fs::create_dir_all(&work);
        let _ = fs::write(v.tools().join("worker.py"), WORKER);
        cmd.current_dir(&work).args(["-s", "-u"]).arg(v.tools().join("worker.py")).arg(args.to_string())
            .env("PYTHONIOENCODING", "utf-8").env("PYTHONUNBUFFERED", "1").env("YOLO_OFFLINE", "True")
            .env("YOLO_CONFIG_DIR", v.tools().join("config")).env("YOLO_VERBOSE", "False")
            .env("HF_HUB_DISABLE_TELEMETRY", "1").env("HF_HOME", v.tools().join("hf")).env("TOKENIZERS_PARALLELISM", "false")
            .env_remove("PYTHONHOME").env_remove("VIRTUAL_ENV");
        if online {
            cmd.env_remove("HTTP_PROXY").env_remove("HTTPS_PROXY");
        } else {
            // Nothing in the worker should reach the internet.
            cmd.env("HTTP_PROXY", "http://127.0.0.1:9").env("HTTPS_PROXY", "http://127.0.0.1:9").env("NO_PROXY", "")
                .env("HF_HUB_OFFLINE", "1").env("TRANSFORMERS_OFFLINE", "1");
        }
        cmd
    }
    /// Speech add-on: YOLO's Python plus Transformers, and the chosen Whisper base model.
    pub fn speech_setup(&self, v: Vision, speech: crate::speech::Speech, size: String, emit: impl Fn(Value) + Send + 'static) -> Result<(), String> {
        let repo = crate::speech::BASES.iter().find(|b| b.0 == size).map(|b| b.1).ok_or("Unknown Whisper size")?;
        self.begin()?;
        let me = self.clone();
        thread::spawn(move || {
            let r = (|| -> Result<(), String> {
                if !v.ready() {
                    me.do_setup(&v, &emit)?;
                }
                let marker = v.tools().join("speech-ready");
                if !marker.is_file() {
                    emit(json!({"type":"vSetupProgress","text":"Installing Transformers for speech training"}));
                    let mut cmd = Command::new(crate::sys::exe(&v.tools().join("uv"), "uv"));
                    cmd.env("UV_CACHE_DIR", v.tools().join("cache")).env("UV_NO_PROGRESS", "1").env_remove("VIRTUAL_ENV")
                        .args(["pip", "install", "--python"]).arg(v.python()).arg("--target").arg(v.site_packages()).args(["transformers>=4.44,<5", "huggingface_hub", "safetensors"]);
                    me.run(cmd, &mut |l| if !l.trim().is_empty() { emit(json!({"type":"vSetupProgress","text":format!("Installing · {}", l.trim().chars().take(120).collect::<String>())})) })?;
                    let _ = fs::remove_dir_all(v.tools().join("cache"));
                    fs::write(&marker, "1").map_err(|e| e.to_string())?;
                }
                if !speech.base_ready(&size) {
                    emit(json!({"type":"vSetupProgress","text":format!("Downloading {repo} from Hugging Face")}));
                    let dir = speech.base_dir(&size);
                    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    let cmd = me.python_net(&v, &json!({"task":"asr_fetch","repo":repo,"dir":dir}), true);
                    me.run(cmd, &mut |_| {})?;
                    if !speech.base_ready(&size) {
                        return Err("The Whisper download is incomplete. Try again.".into());
                    }
                }
                Ok(())
            })();
            me.busy.store(false, Ordering::SeqCst);
            emit(json!({"type":"spSetupDone","error":r.err(),"size":size}));
        });
        Ok(())
    }
    pub fn speech_ready(&self, v: &Vision) -> bool {
        v.ready() && v.tools().join("speech-ready").is_file()
    }
    #[allow(clippy::too_many_arguments)]
    pub fn speech_train(&self, v: Vision, base: PathBuf, lang: String, clips: Vec<Value>, epochs: u32, lr: f64, freeze: bool, out: PathBuf, emit: impl Fn(Value) + Send + 'static) -> Result<(), String> {
        if !self.speech_ready(&v) {
            return Err("Set up speech training first.".into());
        }
        let work = v.root.join("runs").join("speech");
        let _ = fs::remove_dir_all(&work);
        let args = json!({"task":"asr_train","base":base,"lang":lang,"clips":clips,"epochs":epochs,"lr":lr,"batch":8,"freeze_encoder":freeze,"out":work});
        self.task(v, args, "spTrain", emit, move |v, events| {
            let model = v.root.join("runs").join("speech").join("model.bin");
            if !model.is_file() {
                return Err("Training finished without a model file.".into());
            }
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::copy(&model, &out).map_err(|e| e.to_string())?;
            let _ = fs::remove_dir_all(v.root.join("runs").join("speech"));
            let result = events.iter().rev().find(|e| e["type"] == "result").cloned().unwrap_or_default();
            Ok(json!({"path":out,"before":result["before"],"after":result["after"],"examples":result["examples"]}))
        })
    }
    /// Install uv, a private Python, PyTorch (CPU) and Ultralytics, then check an offline export.
    pub fn setup(&self, v: Vision, emit: impl Fn(Value) + Send + 'static) -> Result<(), String> {
        self.begin()?;
        let me = self.clone();
        thread::spawn(move || {
            let r = me.do_setup(&v, &emit);
            me.busy.store(false, Ordering::SeqCst);
            emit(json!({"type":"vSetupDone","error":r.err(),"ready":v.ready()}));
        });
        Ok(())
    }
    fn do_setup(&self, v: &Vision, emit: &impl Fn(Value)) -> Result<(), String> {
        let tools = v.tools();
        fs::create_dir_all(tools.join("weights")).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(tools.join("ready"));
        let uv_dir = tools.join("uv");
        let uv = crate::sys::exe(&uv_dir, "uv");
        if !uv.is_file() {
            let archive = tools.join(UV_ASSET.0);
            download(&format!("https://github.com/astral-sh/uv/releases/download/{UV_VERSION}/{}", UV_ASSET.0), &archive, Some(UV_ASSET.1), emit, "Downloading the installer (uv)")?;
            fs::create_dir_all(&uv_dir).map_err(|e| e.to_string())?;
            let mut tar = Command::new("tar");
            crate::sys::background(&mut tar, Path::new("tar"));
            let ok = tar.arg("-xf").arg(&archive).arg("-C").arg(&uv_dir).args(if cfg!(windows) { vec![] } else { vec!["--strip-components=1"] }).status().map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&archive);
            if !ok.success() || !uv.is_file() {
                return Err("Could not unpack the installer.".into());
            }
        }
        let uv_env = |cmd: &mut Command| {
            cmd.env("UV_PYTHON_INSTALL_DIR", tools.join("python")).env("UV_PYTHON_PREFERENCE", "only-managed")
                .env("UV_CACHE_DIR", tools.join("cache")).env("UV_NO_PROGRESS", "1").env_remove("VIRTUAL_ENV").env_remove("PYTHONPATH");
        };
        if !v.venv_python().is_file() || !v.python().is_file() {
            emit(json!({"type":"vSetupProgress","text":"Installing a private Python 3.12"}));
            let mut cmd = Command::new(&uv);
            uv_env(&mut cmd);
            cmd.arg("venv").arg(tools.join("env")).args(["--python", "3.12", "--relocatable", "--seed"]);
            self.run(cmd, &mut |l| emit(json!({"type":"vSetupProgress","text":format!("Python · {}", l.trim())})))?;
        }
        let index = torch_index();
        emit(json!({"type":"vSetupProgress","text":if index.ends_with("cpu") { "Installing PyTorch and YOLO (about 1 GB, this takes a few minutes)" } else { "Installing PyTorch with NVIDIA CUDA and YOLO (about 3 GB, this takes a while)" }}));
        let mut cmd = Command::new(&uv);
        uv_env(&mut cmd);
        cmd.args(["pip", "install", "--python"]).arg(v.python()).arg("--target").arg(v.site_packages()).args(PACKAGES).args(["--extra-index-url", index]);
        self.run(cmd, &mut |l| {
            let l = l.trim();
            if !l.is_empty() {
                emit(json!({"type":"vSetupProgress","text":format!("Installing · {}", l.chars().take(120).collect::<String>())}));
            }
        })?;
        let _ = fs::remove_dir_all(tools.join("cache"));
        if !v.base_weights().is_file() {
            download(WEIGHTS_URL, &v.base_weights(), None, emit, "Downloading YOLOv8n")?;
        }
        // Prove that export works offline, so later exports never try to install anything.
        emit(json!({"type":"vSetupProgress","text":"Checking that YOLO works offline"}));
        let probe = tools.join("work").join("probe.pt");
        let _ = fs::create_dir_all(tools.join("work"));
        fs::copy(v.base_weights(), &probe).map_err(|e| e.to_string())?;
        let mut found = false;
        let cmd = self.python(v, &json!({"task":"export","model":probe,"format":"onnx","imgsz":320}));
        self.run(cmd, &mut |l| if l.starts_with("MOTE ") && l.contains("exported") { found = true })?;
        for ext in ["pt", "onnx"] {
            let _ = fs::remove_file(probe.with_extension(ext));
        }
        if !found {
            return Err("YOLO was installed but could not export a model.".into());
        }
        fs::write(tools.join("ready"), UV_VERSION).map_err(|e| e.to_string())?;
        Ok(())
    }
    /// Run a worker task, forwarding its MOTE lines as events of `kind`.
    fn task(&self, v: Vision, args: Value, kind: &'static str, emit: impl Fn(Value) + Send + 'static, after: impl FnOnce(&Vision, &[Value]) -> Result<Value, String> + Send + 'static) -> Result<(), String> {
        if !v.ready() {
            return Err("Set up YOLO first (Training > Vision).".into());
        }
        self.begin()?;
        let me = self.clone();
        thread::spawn(move || {
            let mut events = vec![];
            let cmd = me.python(&v, &args);
            let r = me.run(cmd, &mut |l| {
                if let Some(ev) = l.strip_prefix("MOTE ").and_then(|s| serde_json::from_str::<Value>(s).ok()) {
                    if ev["type"] != "error" {
                        let mut e = ev.clone();
                        e["kind"] = json!(e["type"]);
                        e["type"] = json!(format!("{kind}Progress"));
                        emit(e);
                    }
                    events.push(ev);
                }
            });
            let result = r.and_then(|_| after(&v, &events));
            me.busy.store(false, Ordering::SeqCst);
            match result {
                Ok(mut done) => {
                    done["type"] = json!(format!("{kind}Done"));
                    emit(done)
                }
                Err(e) => emit(json!({"type":format!("{kind}Done"),"error":e,"cancelled":me.cancel.load(Ordering::SeqCst)})),
            }
        });
        Ok(())
    }
    pub fn predict(&self, v: Vision, model: PathBuf, images: Vec<PathBuf>, conf: f64, emit: impl Fn(Value) + Send + 'static) -> Result<(), String> {
        let args = json!({"task":"predict","model":model,"images":images,"conf":conf});
        self.task(v, args, "vPredict", emit, |_, _| Ok(json!({})))
    }
    pub fn train(&self, v: Vision, id: String, base: PathBuf, epochs: u32, imgsz: u32, name: String, emit: impl Fn(Value) + Send + 'static) -> Result<(), String> {
        let work = v.root.join("runs").join(&id);
        let (data, classes, count) = v.export_yolo(&id, &work.join("data"))?;
        let batch = if imgsz > 480 { 8 } else { 16 };
        let args = json!({"task":"train","model":base,"data":data,"epochs":epochs,"imgsz":imgsz,"batch":batch,"project":work.join("out")});
        let dataset = id.clone();
        self.task(v, args, "vTrain", emit, move |v, events| {
            let best = events.iter().rev().find(|e| e["type"] == "trained").and_then(|e| e["best"].as_str().map(PathBuf::from)).filter(|p| p.is_file())
                .or_else(|| events.iter().rev().find(|e| e["type"] == "trained").and_then(|e| e["last"].as_str().map(PathBuf::from)).filter(|p| p.is_file()))
                .ok_or("Training finished without a model file.")?;
            let map50 = events.iter().rev().find(|e| e["type"] == "epoch").map(|e| e["map50"].clone()).unwrap_or_default();
            fs::create_dir_all(v.models()).map_err(|e| e.to_string())?;
            let mut stem = clean_name(&name);
            let mut n = 2;
            while v.models().join(format!("{stem}.pt")).exists() {
                stem = format!("{}-{n}", clean_name(&name));
                n += 1;
            }
            let out = v.models().join(format!("{stem}.pt"));
            fs::copy(&best, &out).map_err(|e| e.to_string())?;
            let created = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            let info = json!({"classes":classes,"map50":map50,"epochs":epochs,"imgsz":imgsz,"images":count,"dataset":dataset,"created":created});
            let _ = fs::write(out.with_extension("json"), info.to_string());
            let _ = fs::remove_dir_all(v.root.join("runs").join(&dataset));
            Ok(json!({"name":stem,"path":out,"map50":map50}))
        })
    }
    pub fn export(&self, v: Vision, model: PathBuf, format: String, emit: impl Fn(Value) + Send + 'static) -> Result<(), String> {
        if !["onnx", "torchscript", "pt"].contains(&format.as_str()) {
            return Err("Unknown export format.".into());
        }
        if format == "pt" {
            emit(json!({"type":"vExportDone","path":model}));
            return Ok(());
        }
        let info: Value = fs::read(model.with_extension("json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let imgsz = info["imgsz"].as_u64().unwrap_or(640);
        let args = json!({"task":"export","model":model,"format":format,"imgsz":imgsz});
        self.task(v, args, "vExport", emit, |_, events| {
            let path = events.iter().rev().find(|e| e["type"] == "exported").and_then(|e| e["path"].as_str()).ok_or("Export did not produce a file.")?;
            Ok(json!({"path":path}))
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writes_yolo_layout() {
        let dir = std::env::temp_dir().join(format!("mote-vision-{}", std::process::id()));
        let v = Vision { root: dir.clone() };
        let jpg = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode([0xFFu8, 0xD8, 0xFF, 0xD9]));
        let mut images = vec![];
        for n in 0..10 {
            let f = format!("img{n}.jpg");
            v.add_image("set1", &f, &jpg, &jpg).unwrap();
            images.push(json!({"file":f,"w":100,"h":100,"boxes":if n == 9 { json!([]) } else { json!([[0, 0.5, 0.5, 0.2, 0.3]]) }}));
        }
        v.save("set1", &json!({"name":"cars","classes":["car"],"images":images})).unwrap();
        let (yaml, classes, count) = v.export_yolo("set1", &dir.join("work")).unwrap();
        assert_eq!((classes, count), (vec!["car".to_string()], 9));
        let y = fs::read_to_string(yaml).unwrap();
        assert!(y.contains("names: [\"car\"]"));
        assert_eq!(fs::read_dir(dir.join("work/images/val")).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(dir.join("work/labels/train/img0.txt")).unwrap(), "0 0.500000 0.500000 0.200000 0.300000\n");
        assert!(v.add_image("set1", "../x.jpg", &jpg, &jpg).is_err());
        assert_eq!(v.list().as_array().unwrap()[0]["labelled"], 9);
        fs::remove_dir_all(dir).unwrap();
    }
}

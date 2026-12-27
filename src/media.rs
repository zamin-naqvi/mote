//! Image generation (stable-diffusion.cpp) and voice generation (sherpa-onnx),
//! both offline. Model packs live in models\image\<pack> and models\voice\<pack>
//! with a pack.json written by the downloader.
use base64::Engine as _;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

const IMAGE_ARGS: [&str; 6] = ["-m", "--diffusion-model", "--vae", "--llm", "--clip_l", "--t5xxl"];
const IMAGE_FLAGS: [&str; 5] = ["--offload-to-cpu", "--clip-on-cpu", "--vae-on-cpu", "--diffusion-fa", "--vae-tiling"];
const SAMPLERS: [&str; 6] = ["euler", "euler_a", "dpm++2m", "dpm++2mv2", "lcm", "heun"];
const VOICE_ARGS: [&str; 12] = [
    "--kokoro-model", "--kokoro-voices", "--kokoro-tokens", "--kokoro-data-dir", "--kokoro-lexicon", "--kokoro-dict-dir",
    "--kitten-model", "--kitten-voices", "--kitten-tokens", "--kitten-data-dir", "--vits-model", "--vits-tokens",
];

fn safe_rel(p: &str) -> bool {
    !p.is_empty() && !p.contains("..") && !p.contains(':') && !p.starts_with(['/', '\\'])
}

/// Installed packs: {"image":[...],"voice":[...]}, each with its folder and manifest.
pub fn packs(dir: &Path) -> Value {
    let list = |kind: &str| -> Vec<Value> {
        let mut out: Vec<Value> = fs::read_dir(dir.join("models").join(kind))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let folder = e.path();
                let manifest: Value = serde_json::from_slice(&fs::read(folder.join("pack.json")).ok()?).ok()?;
                let files = manifest["args"].as_object()?;
                let ready = files.values().all(|f| f.as_str().is_some_and(|f| safe_rel(f) && folder.join(f).exists()));
                Some(json!({"id":e.file_name().to_string_lossy(),"path":folder,"ready":ready,"manifest":manifest}))
            })
            .collect();
        out.sort_by_key(|v| v["manifest"]["name"].as_str().unwrap_or_default().to_owned());
        out
    };
    json!({"image":list("image"),"voice":list("voice")})
}

fn pack_dir(dir: &Path, kind: &str, id: &str) -> Result<(PathBuf, Value), String> {
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)) || id.starts_with('.') {
        return Err("Unknown model pack.".into());
    }
    let folder = dir.join("models").join(kind).join(id);
    let manifest: Value = serde_json::from_slice(&fs::read(folder.join("pack.json")).map_err(|_| "This pack is not installed yet.")?)
        .map_err(|e| e.to_string())?;
    Ok((folder, manifest))
}

fn stamp() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{}-{:03}", t.as_secs(), t.subsec_millis())
}

#[derive(Default, Clone)]
pub struct Job(Arc<Mutex<Option<Child>>>);
impl Job {
    pub fn cancel(&self) {
        if let Some(mut c) = self.0.lock().unwrap().take() {
            let _ = c.kill();
        }
    }
    pub fn busy(&self) -> bool {
        self.0.lock().unwrap().is_some()
    }
}

/// Generate one image. Emits imageProgress and finally imageDone or imageError.
pub fn generate_image(dir: PathBuf, out_dir: PathBuf, req: Value, job: Job, gpu: bool, emit: impl Fn(Value) + Send + 'static) {
    thread::spawn(move || {
        let result = (|| -> Result<Value, String> {
            let (folder, manifest) = pack_dir(&dir, "image", req["pack"].as_str().unwrap_or_default())?;
            let bin = crate::sys::exe(&dir.join(if gpu { "runtime/sd" } else { "runtime/sd-cpu" }), "sd-cli");
            let bin = if bin.is_file() { bin } else { crate::sys::exe(&dir.join("runtime/sd"), "sd-cli") };
            if !bin.is_file() {
                return Err("Image runtime missing. Reinstall Mote to restore runtime\\sd.".into());
            }
            let prompt = req["prompt"].as_str().unwrap_or_default().trim().to_owned();
            if prompt.is_empty() || prompt.len() > 4000 {
                return Err("Describe the image you want.".into());
            }
            let num = |k: &str, lo: f64, hi: f64, d: f64| req[k].as_f64().unwrap_or(d).clamp(lo, hi);
            let w = (num("width", 256.0, 1536.0, 512.0) as u32 / 64) * 64;
            let h = (num("height", 256.0, 1536.0, 512.0) as u32 / 64) * 64;
            let steps = num("steps", 1.0, 80.0, 20.0) as u32;
            let cfg = num("cfg", 0.0, 20.0, 7.0);
            let seed = req["seed"].as_i64().unwrap_or(-1);
            let sampler = req["sampler"].as_str().filter(|s| SAMPLERS.contains(s)).unwrap_or("euler");
            fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
            let out = out_dir.join(format!("mote-{}.png", stamp()));
            let mut cmd = Command::new(&bin);
            crate::sys::background(&mut cmd, &bin);
            cmd.current_dir(bin.parent().unwrap());
            for (k, v) in manifest["args"].as_object().ok_or("Broken pack.json")? {
                let v = v.as_str().filter(|v| safe_rel(v)).ok_or("Broken pack.json")?;
                if !IMAGE_ARGS.contains(&k.as_str()) {
                    return Err(format!("Unsupported option {k} in pack.json"));
                }
                cmd.arg(k).arg(folder.join(v));
            }
            for f in manifest["flags"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                if IMAGE_FLAGS.contains(&f) {
                    cmd.arg(f);
                }
            }
            cmd.arg("-p").arg(&prompt);
            // Start from a reference image (image-to-image): the strength decides how much changes.
            let init = req["init"].as_str().and_then(|d| d.split_once(";base64,")).map(|(head, b64)| (head.contains("png"), b64));
            let mut init_file = None;
            if let Some((png, b64)) = init {
                let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|_| "The reference image is damaged.")?;
                let path = out_dir.join(format!("ref-{}.{}", stamp(), if png { "png" } else { "jpg" }));
                fs::write(&path, bytes).map_err(|e| e.to_string())?;
                let strength = req["strength"].as_f64().unwrap_or(0.6).clamp(0.05, 1.0);
                cmd.arg("-i").arg(&path).arg("--strength").arg(format!("{strength:.2}"));
                init_file = Some(path);
            }
            if let Some(neg) = req["negative"].as_str().filter(|n| !n.trim().is_empty() && manifest["negative"] == true) {
                cmd.arg("-n").arg(neg);
            }
            cmd.args(["-W", &w.to_string(), "-H", &h.to_string(), "--steps", &steps.to_string(), "--cfg-scale", &format!("{cfg:.2}"),
                "-s", &seed.to_string(), "--sampling-method", sampler, "-t", &num_threads().to_string()])
                .arg("-o")
                .arg(&out)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let mut child = cmd.spawn().map_err(|e| format!("Could not start the image runtime. {e}"))?;
            let stdout = child.stdout.take().unwrap();
            let stderr = child.stderr.take().unwrap();
            *job.0.lock().unwrap() = Some(child);
            let (tx, rx) = std::sync::mpsc::channel::<String>();
            // sd-cli redraws its progress bar with \r, so split lines on both \r and \n.
            let reader = |stream: Box<dyn Read + Send>, tx: std::sync::mpsc::Sender<String>| {
                thread::spawn(move || {
                    let mut reader = BufReader::new(stream);
                    let (mut buf, mut byte) = (Vec::new(), [0u8; 1]);
                    while reader.read(&mut byte).unwrap_or(0) == 1 {
                        if byte[0] == b'\n' || byte[0] == b'\r' {
                            if !buf.is_empty() {
                                let _ = tx.send(String::from_utf8_lossy(&buf).into_owned());
                            }
                            buf.clear();
                        } else {
                            buf.push(byte[0]);
                        }
                    }
                })
            };
            let a = reader(Box::new(stdout), tx.clone());
            let b = reader(Box::new(stderr), tx);
            let mut log: Vec<String> = Vec::new();
            for line in rx {
                // Tensor loading also draws a bar, but reports MB/s instead of s/it.
                if line.contains("MB/s") {
                    emit(json!({"type":"imageProgress","phase":"Loading model"}));
                } else if let Some(p) = progress(&line) {
                    emit(json!({"type":"imageProgress","step":p.0,"steps":p.1,"phase":if line.to_lowercase().contains("decod") {"Decoding"} else {"Drawing"}}));
                } else if line.to_lowercase().contains("loading") {
                    emit(json!({"type":"imageProgress","phase":"Loading model"}));
                }
                if log.len() > 200 {
                    log.remove(0);
                }
                log.push(line);
            }
            let _ = (a.join(), b.join());
            if let Some(f) = init_file {
                let _ = fs::remove_file(f);
            }
            let status = job.0.lock().unwrap().take().map(|mut c| c.wait());
            let Some(Ok(status)) = status else {
                return Err("Stopped".into());
            };
            if !status.success() || !out.is_file() {
                let low = log.join("\n").to_lowercase();
                if low.contains("out of memory") || low.contains("outofdevicememory") || low.contains("failed to allocate") {
                    return Err("Not enough memory for this image. Try a smaller size or turn off GPU for images.".into());
                }
                let last = log.iter().rev().find(|l| l.to_lowercase().contains("error") || l.contains("[ERROR]")).cloned().unwrap_or_else(|| "The image runtime stopped.".into());
                return Err(last.trim().chars().take(300).collect());
            }
            let png = fs::read(&out).map_err(|e| e.to_string())?;
            Ok(json!({"type":"imageDone","path":out,"data":format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)),
                "prompt":prompt,"seed":seed,"width":w,"height":h}))
        })();
        emit(result.unwrap_or_else(|e| json!({"type":"imageError","error":e})));
    });
}

fn progress(line: &str) -> Option<(u32, u32)> {
    // e.g. "  |=====>      | 3/8 - 2.31s/it"
    let bar = line.rfind('|')?;
    let rest = line[bar + 1..].trim_start();
    let (a, b) = rest.split_once('/')?;
    let step = a.trim().parse().ok()?;
    let total = b.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    (total > 0).then_some((step, total))
}

fn num_threads() -> usize {
    thread::available_parallelism().map_or(4, usize::from).min(8)
}

/// Gallery of generated images, newest first.
pub fn gallery(out_dir: &Path) -> Value {
    let mut items: Vec<(SystemTime, PathBuf)> = fs::read_dir(out_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "png") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("mote-")))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .collect();
    items.sort_by(|a, b| b.0.cmp(&a.0));
    json!(items.into_iter().take(24).filter_map(|(_, p)| {
        let data = fs::read(&p).ok()?;
        Some(json!({"path":p,"data":format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(data))}))
    }).collect::<Vec<_>>())
}

/// Speak text with a voice pack. Emits voiceGenDone (WAV data URL) or voiceGenError.
pub fn speak(dir: PathBuf, out_dir: PathBuf, req: Value, job: Job, emit: impl Fn(Value) + Send + 'static) {
    thread::spawn(move || {
        let result = (|| -> Result<Value, String> {
            let (folder, manifest) = pack_dir(&dir, "voice", req["pack"].as_str().unwrap_or_default())?;
            let bin = crate::sys::exe(&dir.join("runtime/tts"), "sherpa-onnx-offline-tts");
            if !bin.is_file() {
                return Err("Voice runtime missing. Reinstall Mote to restore runtime\\tts.".into());
            }
            let text = req["text"].as_str().unwrap_or_default().trim().to_owned();
            if text.is_empty() || text.chars().count() > 5000 {
                return Err("Type up to 5,000 characters to speak.".into());
            }
            fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
            let out = out_dir.join(format!("mote-{}.wav", stamp()));
            let mut cmd = Command::new(&bin);
            crate::sys::background(&mut cmd, &bin);
            cmd.current_dir(bin.parent().unwrap());
            for (k, v) in manifest["args"].as_object().ok_or("Broken pack.json")? {
                let v = v.as_str().filter(|v| safe_rel(v)).ok_or("Broken pack.json")?;
                if !VOICE_ARGS.contains(&k.as_str()) && k != "--vits-data-dir" && k != "--kokoro-lang" {
                    return Err(format!("Unsupported option {k} in pack.json"));
                }
                if k == "--kokoro-lang" {
                    cmd.arg(format!("{k}={v}"));
                } else if k == "--kokoro-lexicon" {
                    // A voice can ask for another accent's lexicon (en-GB, zh); several join with commas.
                    let v = req["lexicon"]
                        .as_str()
                        .and_then(|l| manifest["lexicons"][l].as_str())
                        .filter(|l| l.split(',').all(safe_rel))
                        .unwrap_or(v);
                    let joined: Vec<String> = v.split(',').map(|f| folder.join(f).display().to_string()).collect();
                    cmd.arg(format!("{k}={}", joined.join(",")));
                } else {
                    cmd.arg(format!("{k}={}", folder.join(v).display()));
                }
            }
            let sid = req["speaker"].as_u64().unwrap_or(0).min(1000);
            let speed = req["speed"].as_f64().unwrap_or(1.0).clamp(0.5, 2.0);
            cmd.arg(format!("--sid={sid}"))
                .arg(format!("--num-threads={}", num_threads()))
                .arg(format!("--output-filename={}", out.display()))
                .arg(format!("--speed={speed:.2}"))
                .arg(&text)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            let child = cmd.spawn().map_err(|e| format!("Could not start the voice runtime. {e}"))?;
            *job.0.lock().unwrap() = Some(child);
            let output = {
                let mut guard = job.0.lock().unwrap();
                let Some(mut c) = guard.take() else { return Err("Stopped".into()) };
                drop(guard);
                let mut err = String::new();
                if let Some(mut e) = c.stderr.take() {
                    let _ = e.read_to_string(&mut err);
                }
                (c.wait().map_err(|e| e.to_string())?, err)
            };
            if !output.0.success() || !out.is_file() {
                let line = output.1.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("The voice runtime stopped.");
                return Err(line.chars().take(300).collect());
            }
            let wav = fs::read(&out).map_err(|e| e.to_string())?;
            Ok(json!({"type":"voiceGenDone","path":out,"data":format!("data:audio/wav;base64,{}", base64::engine::general_purpose::STANDARD.encode(wav)),"text":text}))
        })();
        emit(result.unwrap_or_else(|e| json!({"type":"voiceGenError","error":e})));
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_progress() {
        assert_eq!(super::progress("  |=====>            | 3/8 - 2.31s/it"), Some((3, 8)));
        assert_eq!(super::progress("[INFO ] loading model"), None);
    }
}

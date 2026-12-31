//! Speech datasets and Whisper fine-tuning. Clips are 16 kHz mono WAV files with a transcript;
//! a trained model is converted to whisper.cpp's format and saved in models/whisper, where
//! voice input can use it.
use base64::Engine as _;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

pub const BASES: &[(&str, &str, &str)] = &[
    ("tiny", "openai/whisper-tiny", "Whisper Tiny · 39M parameters, 75 MB model"),
    ("base", "openai/whisper-base", "Whisper Base · 74M parameters, 148 MB model"),
];
const MAX_CLIP: usize = 8 << 20;

fn valid_file(f: &str) -> bool {
    !f.is_empty() && f.len() <= 80 && !f.starts_with('.') && f.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)) && f.ends_with(".wav")
}
pub struct Speech {
    pub root: PathBuf,
}
impl Speech {
    pub fn new(data: &Path) -> Speech {
        Speech { root: data.join("speech") }
    }
    fn set(&self, id: &str) -> PathBuf {
        self.root.join("sets").join(id)
    }
    pub fn base_dir(&self, size: &str) -> PathBuf {
        self.root.join("bases").join(size)
    }
    pub fn base_ready(&self, size: &str) -> bool {
        let d = self.base_dir(size);
        d.join("model.safetensors").is_file() && d.join("vocab.json").is_file() && d.join("preprocessor_config.json").is_file()
    }
    pub fn list(&self) -> Value {
        let mut out: Vec<Value> = fs::read_dir(self.root.join("sets")).into_iter().flatten().flatten().filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            if !crate::vision::valid_id(&id) {
                return None;
            }
            let m: Value = serde_json::from_slice(&fs::read(e.path().join("meta.json")).ok()?).ok()?;
            let clips = m["clips"].as_array().map_or(0, |a| a.len());
            let done = m["clips"].as_array().map_or(0, |a| a.iter().filter(|c| c["text"].as_str().is_some_and(|t| !t.trim().is_empty())).count());
            let secs: f64 = m["clips"].as_array().map_or(0.0, |a| a.iter().filter_map(|c| c["secs"].as_f64()).sum());
            Some(json!({"id":id,"name":m["name"],"lang":m["lang"],"clips":clips,"transcribed":done,"secs":secs,"updated":m["updated"]}))
        }).collect();
        out.sort_by(|a, b| b["updated"].as_u64().cmp(&a["updated"].as_u64()));
        json!(out)
    }
    pub fn load(&self, id: &str) -> Option<Value> {
        crate::vision::valid_id(id).then(|| fs::read(self.set(id).join("meta.json")).ok()).flatten().and_then(|b| serde_json::from_slice(&b).ok())
    }
    pub fn save(&self, id: &str, meta: &Value) -> Result<(), String> {
        if !crate::vision::valid_id(id) {
            return Err("Bad dataset id".into());
        }
        let dir = self.set(id);
        fs::create_dir_all(dir.join("clips")).map_err(|e| e.to_string())?;
        let tmp = dir.join("meta.tmp");
        fs::write(&tmp, serde_json::to_vec(meta).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        fs::rename(tmp, dir.join("meta.json")).map_err(|e| e.to_string())
    }
    pub fn remove(&self, id: &str) {
        if crate::vision::valid_id(id) {
            let _ = fs::remove_dir_all(self.set(id));
        }
    }
    pub fn clip_path(&self, id: &str, file: &str) -> Option<PathBuf> {
        (crate::vision::valid_id(id) && valid_file(file)).then(|| self.set(id).join("clips").join(file))
    }
    /// Store a WAV clip the UI encoded (16 kHz mono 16-bit).
    pub fn add_clip(&self, id: &str, file: &str, data: &str) -> Result<(), String> {
        let path = self.clip_path(id, file).ok_or("Bad clip name")?;
        let b64 = data.strip_prefix("data:audio/wav;base64,").ok_or("Clips are stored as WAV.")?;
        if b64.len() > MAX_CLIP * 4 / 3 {
            return Err("This clip is too long. Clips are split at 30 seconds.".into());
        }
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
        if bytes.len() < 44 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err("Not a WAV file.".into());
        }
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(path, bytes).map_err(|e| e.to_string())
    }
    pub fn remove_clip(&self, id: &str, file: &str) {
        if let Some(p) = self.clip_path(id, file) {
            let _ = fs::remove_file(p);
        }
    }
    pub fn clip_url(&self, id: &str, file: &str) -> Option<String> {
        let bytes = fs::read(self.clip_path(id, file)?).ok()?;
        Some(format!("data:audio/wav;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    }
}

/// Draft transcripts with the bundled whisper.cpp, one clip at a time.
#[derive(Default, Clone)]
pub struct Drafts(Arc<AtomicBool>, Arc<AtomicBool>);
impl Drafts {
    pub fn cancel(&self) {
        self.1.store(true, Ordering::SeqCst);
    }
    pub fn start(&self, dir: PathBuf, clips: Vec<(String, PathBuf)>, options: crate::voice::Options, emit: impl Fn(Value) + Send + 'static) -> Result<(), String> {
        if self.0.swap(true, Ordering::SeqCst) {
            return Err("Transcription is already running.".into());
        }
        self.1.store(false, Ordering::SeqCst);
        let me = self.clone();
        thread::spawn(move || {
            let total = clips.len();
            let mut error = None;
            for (n, (file, path)) in clips.into_iter().enumerate() {
                if me.1.load(Ordering::SeqCst) {
                    break;
                }
                match crate::voice::transcribe(&dir, &path, &options) {
                    Ok(text) => emit(json!({"type":"spDraft","file":file,"text":text,"done":n + 1,"total":total})),
                    Err(e) => {
                        error = Some(e);
                        break;
                    }
                }
            }
            me.0.store(false, Ordering::SeqCst);
            emit(json!({"type":"spDraftDone","error":error}));
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stores_clips_safely() {
        let dir = std::env::temp_dir().join(format!("mote-speech-{}", std::process::id()));
        let s = Speech { root: dir.clone() };
        let mut wav = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        wav.resize(64, 0);
        let url = format!("data:audio/wav;base64,{}", base64::engine::general_purpose::STANDARD.encode(&wav));
        s.add_clip("set1", "a.wav", &url).unwrap();
        assert!(s.add_clip("set1", "../a.wav", &url).is_err());
        assert!(s.add_clip("set1", "b.wav", "data:audio/wav;base64,AAAA").is_err());
        s.save("set1", &json!({"name":"me","lang":"en","clips":[{"file":"a.wav","text":"hello","secs":2.0}]})).unwrap();
        let l = s.list();
        assert_eq!((l[0]["clips"].as_u64(), l[0]["transcribed"].as_u64()), (Some(1), Some(1)));
        assert!(s.clip_url("set1", "a.wav").unwrap().starts_with("data:audio/wav;base64,"));
        fs::remove_dir_all(dir).unwrap();
    }
}

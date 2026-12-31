//! Push-to-talk voice input. Records the default microphone, stops on silence,
//! and transcribes offline with the bundled whisper.cpp runtime.
use cpal::{
    FromSample, Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};

const RATE: u32 = 16_000;
const MAX_SECONDS: u64 = 90;

#[derive(Default)]
pub struct Options {
    pub model: PathBuf,
    pub language: String,
    pub threads: usize,
    /// Stop automatically after this much silence following speech.
    pub silence_ms: u64,
    /// Keep the recording at this path (speech datasets) instead of deleting it.
    pub keep: Option<PathBuf>,
    /// Longest recording in seconds; 0 uses the default.
    pub max_seconds: u64,
}

struct Capture {
    samples: Arc<Mutex<Vec<f32>>>,
    level: Arc<AtomicU32>,
}

fn push<T>(data: &[T], channels: usize, capture: &Capture)
where
    T: Sample,
    f32: FromSample<T>,
{
    let mut mono = Vec::with_capacity(data.len() / channels.max(1));
    let mut energy = 0f32;
    for frame in data.chunks(channels.max(1)) {
        let v = frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / frame.len() as f32;
        energy += v * v;
        mono.push(v);
    }
    if !mono.is_empty() {
        let rms = (energy / mono.len() as f32).sqrt();
        capture.level.store(rms.to_bits(), Relaxed);
    }
    capture.samples.lock().unwrap().extend(mono);
}

fn build<T>(device: &cpal::Device, config: cpal::StreamConfig, capture: Capture) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    device
        .build_input_stream(
            config,
            move |data: &[T], _: &_| push(data, channels, &capture),
            |_| {},
            None,
        )
        .map_err(|e| e.to_string())
}

/// Box-filter then linearly resample to 16 kHz mono.
fn resample(input: &[f32], from: u32) -> Vec<f32> {
    if from == RATE {
        return input.to_vec();
    }
    let ratio = from as f64 / RATE as f64;
    let width = ratio.ceil().max(1.0) as usize;
    let len = (input.len() as f64 / ratio) as usize;
    (0..len)
        .map(|i| {
            let start = (i as f64 * ratio) as usize;
            let end = (start + width).min(input.len());
            let slice = &input[start..end];
            slice.iter().sum::<f32>() / slice.len().max(1) as f32
        })
        .collect()
}

fn write_wav(path: &Path, samples: &[f32]) -> std::io::Result<()> {
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend(b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    // Normalise quiet microphones so whisper hears them clearly.
    let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs())).max(1e-4);
    let gain = (0.9 / peak).min(8.0);
    for s in samples {
        out.extend((((s * gain).clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16).to_le_bytes());
    }
    std::fs::write(path, out)
}

/// Remove whisper's non-speech markers such as `[BLANK_AUDIO]` or `(music)`.
pub fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => (),
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    // Whisper tends to hear these in background noise.
    let bare = out.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let filler = ["mm", "mmm", "hmm", "uh", "um", "ah", "you", "thank you", "thanks for watching", "bye"];
    if filler.contains(&bare.as_str()) { String::new() } else { out }
}

pub fn transcribe(dir: &Path, wav: &Path, options: &Options) -> Result<String, String> {
    let bin = crate::sys::exe(&dir.join("runtime/whisper"), "whisper-cli");
    if !bin.is_file() {
        return Err("Voice runtime missing. Reinstall Mote to restore runtime\\whisper.".into());
    }
    if !options.model.is_file() {
        return Err("Whisper model missing. Add a ggml .bin model to models\\whisper.".into());
    }
    let mut cmd = Command::new(&bin);
    crate::sys::background(&mut cmd, &bin);
    let output = cmd
        .current_dir(bin.parent().unwrap())
        .arg("-m")
        .arg(&options.model)
        .arg("-f")
        .arg(wav)
        .args(["-l", &options.language, "-t", &options.threads.to_string(), "-nt", "-np", "-sns"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not start whisper. {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Whisper failed. {}", err.lines().last().unwrap_or("")));
    }
    Ok(clean(&String::from_utf8_lossy(&output.stdout)))
}

#[derive(Default)]
pub struct Voice {
    stop: Option<Arc<AtomicBool>>,
    cancel: Option<Arc<AtomicBool>>,
}
impl Voice {
    /// Finish recording and transcribe what was heard.
    pub fn stop(&self) {
        if let Some(s) = &self.stop {
            s.store(true, Relaxed)
        }
    }
    /// Discard the recording.
    pub fn cancel(&self) {
        if let Some(c) = &self.cancel {
            c.store(true, Relaxed)
        }
        self.stop();
    }
    pub fn finish(&mut self) {
        self.stop = None;
        self.cancel = None;
    }
    pub fn start(
        &mut self,
        dir: PathBuf,
        scratch: PathBuf,
        options: Options,
        emit: impl Fn(Value) + Send + 'static,
    ) -> Result<(), String> {
        if self.stop.is_some() {
            return Err("Voice input is already running.".into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        self.cancel = Some(cancel.clone());
        thread::spawn(move || {
            let result = record(&dir, &scratch, &options, &stop, &cancel, &emit);
            match result {
                Ok(Some(text)) => emit(json!({"type":"voiceEnd","text":text})),
                Ok(None) => emit(json!({"type":"voiceEnd"})),
                Err(e) => emit(json!({"type":"voiceEnd","error":e})),
            }
        });
        Ok(())
    }
}

fn record(
    dir: &Path,
    scratch: &Path,
    options: &Options,
    stop: &AtomicBool,
    cancel: &AtomicBool,
    emit: &impl Fn(Value),
) -> Result<Option<String>, String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or("No microphone found. Connect one and check that apps may use it in your system's privacy settings.")?;
    let supported = device
        .default_input_config()
        .map_err(|e| format!("Microphone unavailable. {e}"))?;
    let samples = Arc::new(Mutex::new(Vec::<f32>::new()));
    let level = Arc::new(AtomicU32::new(0));
    let rate = supported.sample_rate();
    let capture = || Capture {
        samples: samples.clone(),
        level: level.clone(),
    };
    let config: cpal::StreamConfig = supported.config();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config, capture()),
        SampleFormat::I16 => build::<i16>(&device, config, capture()),
        SampleFormat::I32 => build::<i32>(&device, config, capture()),
        SampleFormat::U16 => build::<u16>(&device, config, capture()),
        SampleFormat::U8 => build::<u8>(&device, config, capture()),
        f => Err(format!("Unsupported microphone format {f}")),
    }?;
    stream.play().map_err(|e| format!("Microphone unavailable. {e}"))?;
    emit(json!({"type":"voiceState","state":"listening"}));

    let start = Instant::now();
    let mut noise = 0.004f32;
    let mut heard: Option<Instant> = None;
    let mut voiced = 0u32;
    let mut last_voice = Instant::now();
    while !stop.load(Relaxed) {
        thread::sleep(Duration::from_millis(50));
        let rms = f32::from_bits(level.load(Relaxed));
        // Track the noise floor during the first half second.
        if start.elapsed() < Duration::from_millis(500) {
            noise = noise.max(rms * 1.2).min(0.03);
        }
        let speaking = rms > (noise * 2.5).max(0.012);
        if speaking {
            voiced += 1;
            last_voice = Instant::now();
            // A click or bump is not speech: wait for about 250 ms of voice.
            if voiced >= 5 {
                heard.get_or_insert_with(Instant::now);
            }
        }
        emit(json!({"type":"voiceLevel","level":(rms * 9.0).min(1.0),"speaking":speaking}));
        if heard.is_some() && last_voice.elapsed() > Duration::from_millis(options.silence_ms) {
            break;
        }
        if heard.is_none() && start.elapsed() > Duration::from_secs(10) {
            drop(stream);
            return Err("Didn't hear anything. Check your microphone.".into());
        }
        if start.elapsed() > Duration::from_secs(if options.max_seconds > 0 { options.max_seconds } else { MAX_SECONDS }) {
            break;
        }
    }
    drop(stream);
    if cancel.load(Relaxed) {
        return Ok(None);
    }
    let audio = std::mem::take(&mut *samples.lock().unwrap());
    if audio.len() < rate as usize / 3 {
        return Ok(None);
    }
    emit(json!({"type":"voiceState","state":"transcribing"}));
    let mut pcm = resample(&audio, rate);
    // Whisper needs at least one second of audio.
    pcm.resize(pcm.len().max(RATE as usize + RATE as usize / 4), 0.0);
    let wav = options.keep.clone().unwrap_or_else(|| scratch.join(format!("voice-{}.wav", std::process::id())));
    write_wav(&wav, &pcm).map_err(|e| e.to_string())?;
    let text = transcribe(dir, &wav, options);
    if options.keep.is_none() {
        let _ = std::fs::remove_file(&wav);
    } else if cancel.load(Relaxed) {
        let _ = std::fs::remove_file(&wav);
    }
    if cancel.load(Relaxed) {
        return Ok(None);
    }
    text.map(Some)
}

/// Whisper models in models\whisper, smallest first.
pub fn models(dir: &Path) -> Vec<Value> {
    let mut list: Vec<_> = std::fs::read_dir(dir.join("models/whisper"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bin"))
                && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("ggml-"))
        })
        .filter_map(|p| Some((p.metadata().ok()?.len(), p)))
        .collect();
    list.sort();
    list.into_iter()
        .map(|(size, p)| {
            let name = p.file_stem().unwrap().to_string_lossy().trim_start_matches("ggml-").to_owned();
            json!({"path":p,"name":name,"size":size})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleans_markers() {
        assert_eq!(clean(" [BLANK_AUDIO]\n Hello  (music) world.\n"), "Hello world.");
        assert_eq!(clean(" Mm."), "");
        assert_eq!(clean("Thank you."), "");
    }
    #[test]
    fn resamples() {
        let input = vec![0.5f32; 48_000];
        let out = resample(&input, 48_000);
        assert_eq!(out.len(), 16_000);
        assert!((out[100] - 0.5).abs() < 1e-6);
    }
    #[test]
    #[ignore = "requires the bundled whisper runtime"]
    fn transcribes_wav() {
        let dir = std::env::current_dir().unwrap().join("Mote");
        let wav = std::env::current_dir().unwrap().join("downloads/test.wav");
        let text = transcribe(
            &dir,
            &wav,
            &Options {
                model: dir.join("models/whisper/ggml-base-q5_1.bin"),
                language: "en".into(),
                threads: 4,
                silence_ms: 1200,
                ..Default::default()
            },
        )
        .unwrap();
        println!("{text}");
        assert!(text.to_lowercase().contains("python"));
    }
}

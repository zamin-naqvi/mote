use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};
use url::Url;

type Result<T> = std::result::Result<T, String>;
fn err(e: impl ToString) -> String {
    e.to_string()
}
pub(crate) fn client() -> Agent {
    Agent::config_builder()
        .https_only(true)
        .max_redirects(6)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_per_read(Some(Duration::from_secs(25)))
        .user_agent("Mote/0.2")
        .build()
        .into()
}
fn fetch(url: &str) -> Result<Value> {
    let mut res = client().get(url).call().map_err(err)?;
    serde_json::from_reader(res.body_mut().with_config().limit(8 * 1024 * 1024).reader())
        .map_err(err)
}
fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 160
        && !s.starts_with('.')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}
fn valid_repo(s: &str) -> bool {
    s.split('/').count() == 2 && s.split('/').all(safe)
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|c| c.is_ascii_hexdigit())
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModelFile {
    #[serde(default)]
    repo: String,
    #[serde(default)]
    rev: String,
    file: String,
    size: u64,
    hash: String,
    /// Direct download for curated packs (Hugging Face or sherpa-onnx releases).
    #[serde(default)]
    url: Option<String>,
    /// Subfolder under models, such as "image/z-image-turbo" or "voice/kokoro".
    #[serde(default)]
    dest: Option<String>,
    /// Unpack a .tar.bz2 archive after verification (voice packs).
    #[serde(default)]
    extract: bool,
    /// Written to pack.json in the destination once the file is in place.
    #[serde(default)]
    manifest: Option<Value>,
}
const PACK_HOSTS: [&str; 2] = ["https://huggingface.co/", "https://github.com/k2-fsa/sherpa-onnx/releases/download/"];
impl ModelFile {
    fn valid(&self) -> bool {
        let lower = self.file.to_lowercase();
        let source = match &self.url {
            Some(u) => PACK_HOSTS.iter().any(|h| u.starts_with(h)) && !u.contains("..") && u.len() < 400,
            None => valid_repo(&self.repo) && hex(&self.rev, 40),
        };
        let pack = self.dest.is_some();
        let kind = if pack {
            [".gguf", ".safetensors", ".tar.bz2"].iter().any(|e| lower.ends_with(e)) && (self.extract == lower.ends_with(".tar.bz2"))
        } else {
            lower.ends_with(".gguf")
                && !self.file.split(['-', '_', '.', '/']).any(|s| s.eq_ignore_ascii_case("lora") || s.eq_ignore_ascii_case("adapter"))
        };
        source
            && kind
            && hex(&self.hash, 64)
            && self.file.split('/').all(safe)
            && self.dest.as_deref().is_none_or(|d| d.split('/').count() == 2 && d.split('/').all(safe) && ["image", "voice"].contains(&d.split('/').next().unwrap()))
            && !self.file.contains("-of-000")
            && (4..=250_000_000_000).contains(&self.size)
    }
    fn url(&self) -> String {
        self.url.clone().unwrap_or_else(|| {
            format!("https://huggingface.co/{}/resolve/{}/{}?download=true", self.repo, self.rev, self.file)
        })
    }
    fn basename(&self) -> &str {
        self.file.rsplit('/').next().unwrap()
    }
}
pub fn search(q: &str) -> Result<Vec<Value>> {
    let mut url=Url::parse("https://huggingface.co/api/models?filter=gguf&sort=downloads&direction=-1&limit=32&gated=false").unwrap();
    url.query_pairs_mut().append_pair("search", q.trim());
    let rows = fetch(url.as_str())?;
    Ok(rows.as_array().ok_or("Unexpected catalog response")?.iter().filter_map(|v|{
        let id=v["id"].as_str()?;
        if !valid_repo(id)||v["private"]==true{return None}
        Some(json!({"repo":id,"downloads":v["downloads"],"likes":v["likes"],"task":v["pipeline_tag"]}))
    }).collect())
}
pub fn files(repo: &str) -> Result<Vec<ModelFile>> {
    if !valid_repo(repo) {
        return Err("Invalid publisher or model name".into());
    }
    let v = fetch(&format!(
        "https://huggingface.co/api/models/{repo}?blobs=true"
    ))?;
    let rev = v["sha"].as_str().ok_or("Missing model revision")?;
    let mut results: Vec<_> = v["siblings"]
        .as_array()
        .ok_or("No files found")?
        .iter()
        .filter_map(|item| {
            let f = ModelFile {
                repo: repo.into(),
                rev: rev.into(),
                file: item["rfilename"].as_str()?.into(),
                size: item["size"].as_u64()?,
                hash: item["lfs"]["sha256"].as_str()?.into(),
                url: None,
                dest: None,
                extract: false,
                manifest: None,
            };
            f.valid().then_some(f)
        })
        .collect();
    results.sort_by_key(|f| f.size);
    Ok(results)
}

const BLOCK: u64 = 8 * 1024 * 1024;
fn range(
    agent: &Agent,
    url: &str,
    lo: u64,
    hi: u64,
    total: u64,
    out: &mut File,
    stop: &AtomicBool,
) -> Result<()> {
    let mut response = agent
        .get(url)
        .header("Range", format!("bytes={lo}-{}", hi - 1))
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(err)?;
    let expected = format!("bytes {lo}-{}/{total}", hi - 1);
    if response.status() != 206
        || response
            .headers()
            .get("Content-Range")
            .and_then(|v| v.to_str().ok())
            != Some(&expected)
    {
        return Err("Host did not return the requested byte range.".into());
    }
    let mut reader = response.body_mut().as_reader();
    let mut buf = [0u8; 65536];
    out.seek(SeekFrom::Start(lo)).map_err(err)?;
    let mut left = hi - lo;
    while left > 0 {
        if stop.load(Relaxed) {
            return Err("Paused".into());
        }
        let n = reader
            .read(&mut buf[..left.min(65536) as usize])
            .map_err(err)?;
        if n == 0 {
            return Err("Interrupted connection".into());
        }
        out.write_all(&buf[..n]).map_err(err)?;
        left -= n as u64;
    }
    Ok(())
}

// Workers write disjoint ranges. A single byte per block records completed work.
// A crash can lose an in-flight block, but the full digest must match before publish.
fn transfer(
    dir: &Path,
    model: &ModelFile,
    connections: usize,
    stop: &AtomicBool,
    emit: &(impl Fn(Value) + Sync),
    block: u64,
) -> Result<()> {
    if !model.valid() {
        return Err("Invalid model metadata.".into());
    }
    let folder = match &model.dest {
        Some(d) => dir.join(d),
        None => dir.to_owned(),
    };
    let dir = folder.as_path();
    fs::create_dir_all(dir).map_err(err)?;
    let dest = dir.join(model.basename());
    if model.extract && dest.with_extension("done").exists() {
        return finish_pack(dir, model);
    }
    if dest.exists() {
        // Packs share files such as the FLUX VAE; an identical file is already done.
        if model.dest.is_some() && fs::metadata(&dest).is_ok_and(|m| m.len() == model.size) {
            finish_pack(dir, model)?;
            return Ok(());
        }
        return Err("A file with this name already exists in models.".into());
    }
    let part = dir.join(format!("{}.part", model.hash));
    let map = part.with_extension("blocks");
    let total = model.size;
    let count = total.div_ceil(block) as usize;
    let mut bits = fs::read(&map).unwrap_or_default();
    if bits.len() != count || fs::metadata(&part).map(|m| m.len()).ok() != Some(total) {
        bits = vec![0; count];
        fs::write(&map, &bits).map_err(err)?;
        File::create(&part)
            .and_then(|f| f.set_len(total))
            .map_err(err)?;
    }
    let pending: Vec<_> = (0..count).filter(|&i| bits[i] != 1).collect();
    let pending = Mutex::new(pending.into_iter());
    let completed = AtomicU64::new(
        (0..count)
            .filter(|&i| bits[i] == 1)
            .map(|i| block.min(total - i as u64 * block))
            .sum(),
    );
    let baseline = completed.load(Relaxed);
    let start = Instant::now();
    let failed = Mutex::new(None);
    let checkpoints = Mutex::new(OpenOptions::new().write(true).open(&map).map_err(err)?);
    let url = model.url();
    let agent = client();
    emit(json!({"type":"progress","bytes":baseline,"speed":0,"phase":"Downloading"}));
    thread::scope(|scope| {
        for _ in 0..connections.clamp(1, 8).min(count) {
            scope.spawn(||{
                let work=||->Result<()>{
                    let mut output=OpenOptions::new().write(true).open(&part).map_err(err)?;
                    while !stop.load(Relaxed)&&failed.lock().unwrap().is_none(){
                        let Some(i)=pending.lock().unwrap().next() else{break};
                        let lo=i as u64*block;
                        let hi=(lo+block).min(total);
                        for retry in 0..4 {
                            if stop.load(Relaxed){return Ok(())}
                            match range(&agent,&url,lo,hi,total,&mut output,stop){
                                Ok(())=>break,
                                Err(e) if retry==3=>return Err(e),
                                Err(_)=>thread::sleep(Duration::from_millis(300<<retry))
                            }
                        }
                        let mut file=checkpoints.lock().unwrap();
                        file.seek(SeekFrom::Start(i as u64)).map_err(err)?;
                        file.write_all(&[1]).map_err(err)?;
                        let bytes=completed.fetch_add(hi-lo,Relaxed)+hi-lo;
                        let speed=(bytes-baseline) as f64/start.elapsed().as_secs_f64().max(0.01);
                        emit(json!({"type":"progress","bytes":bytes,"speed":speed,"phase":"Downloading"}));
                    }
                    Ok(())
                };
                if let Err(e)=work(){*failed.lock().unwrap()=Some(e)}
            });
        }
    });
    drop(checkpoints);
    if stop.load(Relaxed) {
        return Err("Paused".into());
    }
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    emit(json!({"type":"progress","bytes":total,"speed":0,"phase":"Verifying SHA-256"}));
    let mut file = File::open(&part).map_err(err)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    let mut first = true;
    loop {
        if stop.load(Relaxed) {
            return Err("Paused".into());
        }
        let n = file.read(&mut buffer).map_err(err)?;
        if n == 0 {
            break;
        }
        if first && model.file.to_lowercase().ends_with(".gguf") && buffer.get(..4) != Some(b"GGUF") {
            let _ = fs::remove_file(&map);
            return Err("Not a GGUF model.".into());
        }
        first = false;
        hash.update(&buffer[..n]);
    }
    drop(file);
    if format!("{:x}", hash.finalize()) != model.hash {
        let _ = fs::remove_file(&map);
        return Err("Checksum mismatch. Resume to retry from scratch.".into());
    }
    if dest.exists() {
        return Err("The destination already exists.".into());
    }
    fs::rename(&part, &dest).map_err(err)?;
    let _ = fs::remove_file(map);
    if model.extract {
        emit(json!({"type":"progress","bytes":total,"speed":0,"phase":"Unpacking"}));
        // Windows 10+ ships bsdtar and Linux ships GNU tar; both read .tar.bz2.
        let mut tar = std::process::Command::new("tar");
        crate::sys::background(&mut tar, Path::new("tar"));
        let status = tar
            .arg("-xjf")
            .arg(&dest)
            .arg("-C")
            .arg(dir)
            .status()
            .map_err(|e| format!("Could not unpack. {e}"))?;
        if !status.success() {
            return Err("Could not unpack the voice pack.".into());
        }
        let _ = fs::remove_file(&dest);
        fs::write(&dest.with_extension("done"), b"").map_err(err)?;
    }
    finish_pack(dir, model)
}
fn finish_pack(dir: &Path, model: &ModelFile) -> Result<()> {
    if let Some(manifest) = &model.manifest {
        fs::write(dir.join("pack.json"), serde_json::to_vec_pretty(manifest).map_err(err)?).map_err(err)?;
    }
    Ok(())
}

#[derive(Default)]
pub struct Download {
    active: Option<Arc<AtomicBool>>,
}
impl Download {
    pub fn pause(&self) {
        if let Some(stop) = &self.active {
            stop.store(true, Relaxed)
        }
    }
    pub fn finish(&mut self) {
        self.active = None
    }
    pub fn start(
        &mut self,
        dir: std::path::PathBuf,
        model: ModelFile,
        connections: usize,
        emit: impl Fn(Value) + Send + Sync + 'static,
    ) -> Result<()> {
        if self.active.is_some() {
            return Err("A download is already running.".into());
        }
        let flag = Arc::new(AtomicBool::new(false));
        self.active = Some(flag.clone());
        thread::spawn(move || {
            let result = transfer(&dir, &model, connections, &flag, &emit, BLOCK);
            emit(json!({"type":"downloadEnd","error":result.err()}));
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allowed_names() {
        assert!(!valid_repo("../abc"));
        assert!(!safe("a\\b"));
        assert!(!safe("C:foo"));
        assert!(valid_repo("Qwen/Qwen2.5-GGUF"));
    }
    #[test]
    #[ignore = "live catalog and 1.2 MB GGUF download"]
    fn online() {
        assert!(!search("qwen").unwrap().is_empty());
        let f = files("ggml-org/models")
            .unwrap()
            .into_iter()
            .find(|m| m.file == "tinyllamas/stories260K.gguf")
            .unwrap();
        let dir = std::env::current_dir()
            .unwrap()
            .join("downloads")
            .join(format!("smoke-{}", std::process::id()));
        let stop = AtomicBool::new(false);
        let first = transfer(
            &dir,
            &f,
            1,
            &stop,
            &|e| {
                println!("{e}");
                if e["bytes"].as_u64().unwrap() > 0 {
                    stop.store(true, Relaxed)
                }
            },
            262144,
        );
        assert_eq!(first.unwrap_err(), "Paused");
        stop.store(false, Relaxed);
        transfer(&dir, &f, 4, &stop, &|e| println!("{e}"), 262144).unwrap();
        assert_eq!(dir.join(f.basename()).metadata().unwrap().len(), f.size);
    }
}

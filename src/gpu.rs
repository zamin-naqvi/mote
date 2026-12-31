//! Optional NVIDIA CUDA engine. Mote ships llama.cpp with Vulkan, which runs on every GPU;
//! on NVIDIA cards the CUDA build is usually faster, so Mote offers it as a one-time download
//! into runtime/cuda and falls back to Vulkan if it cannot load a model.
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

const BASE: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b13718/";
#[cfg(windows)]
const FILES: &[(&str, &str, u64)] = &[
    ("llama-b13718-bin-win-cuda-12.4-x64.zip", "bef620e2868ccc8826c800d74545df261291cd049a501afc9ce07708d61ca49e", 392403381),
    ("cudart-llama-bin-win-cuda-12.4-x64.zip", "8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6", 391443627),
];
#[cfg(target_os = "linux")]
const FILES: &[(&str, &str, u64)] = &[
    ("llama-b13718-bin-ubuntu-cuda-12.8-x64.tar.gz", "6b957dfd604038f21d3173ef71cf99f723b7f87168b056dab8a62518e65ee7f7", 244412626),
    ("cudart-llama-b13718-bin-ubuntu-cuda-12.8-x64.tar.gz", "b6ed884abfb3e0633dfce4ee9fe3c7ec37faa0664b7b5277a007f95b971b7c95", 594379728),
];
#[cfg(target_os = "macos")]
const FILES: &[(&str, &str, u64)] = &[];

pub fn dir(install: &Path) -> PathBuf {
    install.join("runtime").join("cuda")
}
pub fn ready(install: &Path) -> bool {
    !FILES.is_empty() && dir(install).join("ready").is_file() && crate::sys::exe(&dir(install), "llama-server").is_file()
}
pub fn download_size() -> u64 {
    FILES.iter().map(|f| f.2).sum()
}
/// The first NVIDIA GPU, from nvidia-smi (installed with the NVIDIA driver).
pub fn nvidia() -> Option<Value> {
    if FILES.is_empty() {
        return None;
    }
    let mut cmd = Command::new("nvidia-smi");
    crate::sys::background(&mut cmd, Path::new("nvidia-smi"));
    let out = cmd.args(["--query-gpu=name,memory.total,driver_version", "--format=csv,noheader,nounits"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.lines().next()?.split(',').map(str::trim);
    let name = parts.next()?.to_owned();
    let mb: u64 = parts.next()?.parse().ok()?;
    let driver = parts.next().unwrap_or("").to_owned();
    // CUDA 12.x needs driver 525 or newer.
    let major: u32 = driver.split('.').next().and_then(|m| m.parse().ok()).unwrap_or(0);
    Some(json!({"name":name,"vram":mb << 20,"driver":driver,"supported":major >= 528 || (cfg!(target_os = "linux") && major >= 525)}))
}
pub fn status(install: &Path) -> Value {
    json!({"type":"gpuInfo","nvidia":nvidia(),"cuda":ready(install),"size":download_size()})
}

#[derive(Default, Clone)]
pub struct Installer(Arc<AtomicBool>);
impl Installer {
    pub fn start(&self, install: PathBuf, emit: impl Fn(Value) + Send + 'static) -> Result<(), String> {
        if FILES.is_empty() {
            return Err("The CUDA engine is for Windows and Linux PCs with an NVIDIA GPU.".into());
        }
        if self.0.swap(true, Ordering::SeqCst) {
            return Err("The CUDA engine is already downloading.".into());
        }
        let me = self.clone();
        thread::spawn(move || {
            let r = me.run(&install, &emit);
            me.0.store(false, Ordering::SeqCst);
            emit(json!({"type":"cudaDone","error":r.err(),"cuda":ready(&install)}));
        });
        Ok(())
    }
    fn run(&self, install: &Path, emit: &impl Fn(Value)) -> Result<(), String> {
        let target = dir(install);
        let tmp = install.join("runtime").join("cuda-download");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let mut files = vec![];
        for (n, (name, sha, _)) in FILES.iter().enumerate() {
            let archive = tmp.join(name);
            let label = format!("Downloading the CUDA engine, part {} of {}", n + 1, FILES.len());
            crate::vision::download(&format!("{BASE}{name}"), &archive, Some(sha), &|v: Value| {
                let mut v = v;
                v["type"] = json!("cudaProgress");
                emit(v)
            }, &label)?;
            let out = tmp.join(format!("x{n}"));
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            emit(json!({"type":"cudaProgress","text":"Unpacking"}));
            let mut tar = Command::new("tar");
            crate::sys::background(&mut tar, Path::new("tar"));
            let ok = tar.arg("-xf").arg(&archive).arg("-C").arg(&out).status().map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&archive);
            if !ok.success() {
                return Err("Could not unpack the CUDA engine.".into());
            }
            files.push(out);
        }
        // Collect every library and the server into one flat folder.
        let _ = fs::remove_dir_all(&target);
        fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        let mut stack = files.clone();
        let mut server = false;
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                let lib = name.ends_with(".dll") || name.contains(".so") || name.starts_with("LICENSE");
                let keep = lib || name == crate::sys::exe(Path::new(""), "llama-server").to_string_lossy();
                if keep {
                    server |= name.starts_with("llama-server");
                    fs::rename(&p, target.join(&name)).or_else(|_| fs::copy(&p, target.join(&name)).map(|_| ())).map_err(|e| e.to_string())?;
                }
            }
        }
        let _ = fs::remove_dir_all(&tmp);
        if !server {
            return Err("The CUDA download did not contain llama-server.".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(target.join("llama-server"), fs::Permissions::from_mode(0o755));
        }
        fs::write(target.join("ready"), "b13718").map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "downloads about 800 MB from GitHub"]
    fn installs_cuda_engine() {
        let install = std::env::temp_dir().join(format!("mote-cuda-{}", std::process::id()));
        fs::create_dir_all(install.join("runtime")).unwrap();
        Installer::default().run(&install, &|v: Value| if v["text"].as_str().is_some_and(|t| t.contains("part") && t.ends_with(" MB") && t.contains(".0 of")) { println!("{v}") }).unwrap();
        assert!(ready(&install));
        let names: Vec<String> = fs::read_dir(dir(&install)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        println!("{} files: {}", names.len(), names.join(" "));
        let mut cmd = Command::new(crate::sys::exe(&dir(&install), "llama-server"));
        let out = cmd.arg("--version").current_dir(dir(&install)).output().unwrap();
        println!("exit {:?}\n{}", out.status.code(), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success());
        fs::remove_dir_all(install).unwrap();
    }
}

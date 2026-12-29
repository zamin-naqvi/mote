//! Inspect just the leading GGUF metadata, without loading any tensors.
use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};
fn number(reader: &mut impl Read, width: usize) -> Option<u64> {
    let mut bytes = [0; 8];
    reader.read_exact(&mut bytes[..width]).ok()?;
    Some(u64::from_le_bytes(bytes))
}
#[derive(Default, Debug)]
pub struct Header {
    pub context: Option<u64>,
    pub adapter: bool,
    pub projector: bool,
    /// general.architecture, e.g. qwen3, llama, gemma3.
    pub arch: String,
}

/// Find the vision projector for a model: an mmproj GGUF in the same folder whose
/// name shares the model's base name, or the only mmproj there.
pub fn projector_for(model: &Path) -> Option<std::path::PathBuf> {
    let dir = model.parent()?;
    let norm = |s: &str| {
        let s = s.to_lowercase().replace(['_', '.', ' '], "-");
        let s = s.trim_start_matches("mmproj-").trim_end_matches("-mmproj").to_owned();
        // Drop the quantization suffix, e.g. -q4-k-m, -f16, -bf16.
        let parts: Vec<&str> = s.split('-').filter(|p| *p != "mmproj").collect();
        let keep = parts.iter().position(|p| {
            p.starts_with('q') && p[1..].chars().next().is_some_and(|c| c.is_ascii_digit())
                || matches!(*p, "f16" | "f32" | "bf16" | "iq1" | "iq2" | "iq3" | "iq4" | "gguf")
        });
        parts[..keep.unwrap_or(parts.len())].join("-")
    };
    let stem = norm(&model.file_stem()?.to_string_lossy());
    let projectors: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
                && p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("mmproj"))
        })
        .collect();
    projectors
        .iter()
        .find(|p| {
            let n = norm(&p.file_stem().unwrap().to_string_lossy());
            !n.is_empty() && (stem.starts_with(&n) || n.starts_with(&stem))
        })
        .cloned()
}

pub const ADAPTER_NOTICE: &str = "This GGUF is a LoRA adapter. It needs a matching base model. Select a complete chat model instead.";

pub fn inspect(path: &Path) -> Option<Header> {
    let mut r = BufReader::new(File::open(path).ok()?);
    let mut header = Header::default();
    if number(&mut r, 4)? != 0x46554747 || !matches!(number(&mut r, 4)?, 2 | 3) {
        return None;
    }
    number(&mut r, 8)?;
    let count = number(&mut r, 8)?;
    for _ in 0..count.min(512) {
        let len = number(&mut r, 8)?;
        if len > 512 {
            return None;
        }
        let mut key = vec![0; len as usize];
        r.read_exact(&mut key).ok()?;
        let ty = number(&mut r, 4)?;
        let size = match ty {
            0 | 1 | 7 => 1,
            2 | 3 => 2,
            4 | 5 | 6 => 4,
            10..=12 => 8,
            8 => number(&mut r, 8)?,
            // Stop at arrays (such as the tokenizer vocabulary). Keep metadata already read.
            _ => break,
        };
        if ty == 8 && (key == b"general.type" || key == b"adapter.type" || key == b"general.architecture") && size <= 64 {
            let mut value = vec![0; size as usize];
            r.read_exact(&mut value).ok()?;
            if value == b"adapter" || value == b"lora" {
                header.adapter = true;
                break;
            }
            // Vision projectors (mmproj) pair with a chat model; they cannot chat alone.
            if key == b"general.architecture" {
                header.arch = String::from_utf8_lossy(&value).into_owned();
            }
            if value == b"clip" || value == b"mmproj" {
                header.projector = true;
            }
            continue;
        }
        if key.ends_with(b".context_length") && matches!(ty, 4 | 10) {
            header.context = number(&mut r, size as usize).filter(|n| *n > 0);
            continue;
        }
        if size > 1_048_576 {
            return None;
        }
        r.seek_relative(size as i64).ok()?;
    }
    Some(header)
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires bundled Qwen"]
    fn bundled_context() {
        let header = super::inspect(std::path::Path::new(
            "Mote/models/qwen2.5-0.5b-instruct-q4_k_m.gguf",
        ))
        .unwrap();
        assert!(!header.adapter);
        let n = header.context.unwrap();
        println!("Model context = {n}");
        assert!(n >= 16384);
    }
    #[test]
    fn pairs_projectors() {
        let dir = std::env::temp_dir().join(format!("mote-mmproj-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["SmolVLM-256M-Instruct-Q8_0.gguf", "mmproj-SmolVLM-256M-Instruct-f16.gguf", "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf", "Qwen2.5-VL-7B-Instruct-mmproj-f16.gguf"] {
            std::fs::write(dir.join(f), b"GGUF").unwrap();
        }
        let p = super::projector_for(&dir.join("SmolVLM-256M-Instruct-Q8_0.gguf")).unwrap();
        assert!(p.ends_with("mmproj-SmolVLM-256M-Instruct-f16.gguf"));
        let p = super::projector_for(&dir.join("Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf")).unwrap();
        assert!(p.ends_with("Qwen2.5-VL-7B-Instruct-mmproj-f16.gguf"));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn identifies_renamed_adapter() {
        let path = std::env::temp_dir().join(format!("mote-header-{}.gguf", std::process::id()));
        let mut bytes = b"GGUF".to_vec();
        bytes.extend(3u32.to_le_bytes());
        bytes.extend(1u64.to_le_bytes());
        bytes.extend(1u64.to_le_bytes());
        bytes.extend(12u64.to_le_bytes());
        bytes.extend(b"general.type");
        bytes.extend(8u32.to_le_bytes());
        bytes.extend(7u64.to_le_bytes());
        bytes.extend(b"adapter");
        std::fs::write(&path, bytes).unwrap();
        let header = super::inspect(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(header.adapter);
        assert!(header.context.is_none());
    }
}

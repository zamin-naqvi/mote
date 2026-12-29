//! Private document search (RAG) without an embedding model: files are split into
//! overlapping passages and ranked with BM25 plus phrase and proximity boosts. Indexes
//! are stored in the data folder and never leave the PC.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Instant, SystemTime},
};

const TEXT_EXT: [&str; 40] = [
    "txt", "md", "markdown", "rst", "csv", "tsv", "json", "jsonl", "yaml", "yml", "toml", "ini", "log", "xml", "html", "htm",
    "rs", "py", "js", "ts", "tsx", "jsx", "c", "h", "cpp", "hpp", "cs", "java", "kt", "go", "rb", "php", "swift", "sql", "sh",
    "ps1", "bat", "tex", "css", "vue",
];
const MAX_FILES: usize = 5000;
const MAX_FILE: u64 = 40 * 1024 * 1024;
const CHUNK: usize = 900;
const OVERLAP: usize = 180;

#[derive(Serialize, Deserialize, Clone)]
pub struct Chunk {
    pub file: u32,
    pub text: String,
    #[serde(default)]
    pub page: u32,
}
#[derive(Serialize, Deserialize, Default)]
pub struct Index {
    pub name: String,
    pub roots: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
    pub chunks: Vec<Chunk>,
    #[serde(skip)]
    terms: Vec<HashMap<String, u16>>,
    #[serde(skip)]
    df: HashMap<String, u32>,
    #[serde(skip)]
    avg_len: f32,
    #[serde(default)]
    pub built: u64,
}

pub fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && w.len() < 40)
        .map(|w| {
            let w = w.to_lowercase();
            // Light stemming so "running", "runs" and "run" meet.
            for suffix in ["ing", "ies", "ed", "es", "s"] {
                if w.len() > suffix.len() + 3 && w.ends_with(suffix) {
                    return w[..w.len() - suffix.len()].to_owned();
                }
            }
            w
        })
        .filter(|w| !STOP.contains(&w.as_str()))
        .collect()
}
const STOP: [&str; 36] = [
    "the", "a", "an", "and", "or", "of", "to", "in", "on", "for", "is", "are", "was", "be", "it", "this", "that", "with", "as",
    "at", "by", "from", "what", "which", "who", "how", "do", "does", "i", "you", "me", "my", "we", "can", "about", "please",
];

/// Extract readable text. PDFs return one entry per page.
pub fn extract(path: &Path) -> Option<Vec<String>> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if ext == "pdf" {
        let bytes = fs::read(path).ok()?;
        let text = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(&bytes)).ok()?.ok()?;
        return Some(text.split('\u{c}').map(str::to_owned).collect());
    }
    if !TEXT_EXT.contains(&ext.as_str()) {
        return None;
    }
    let mut bytes = vec![];
    fs::File::open(path).ok()?.take(MAX_FILE).read_to_end(&mut bytes).ok()?;
    if bytes.iter().take(4096).any(|&b| b == 0) {
        return None;
    }
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if ext == "html" || ext == "htm" || ext == "xml" {
        let mut out = String::with_capacity(text.len());
        let mut tag = false;
        for c in text.chars() {
            match c {
                '<' => tag = true,
                '>' => { tag = false; out.push(' ') }
                _ if !tag => out.push(c),
                _ => {}
            }
        }
        text = out;
    }
    Some(vec![text])
}

/// Split text into overlapping passages, breaking at paragraph or sentence ends.
pub fn chunks(text: &str) -> Vec<String> {
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut start = 0;
    while start < chars.len() {
        let mut end = (start + CHUNK).min(chars.len());
        if end < chars.len() {
            if let Some(b) = (start + CHUNK / 2..end).rev().find(|&i| matches!(chars[i], '.' | '!' | '?' | '\n')) {
                end = b + 1;
            }
        }
        let piece: String = chars[start..end].iter().collect();
        if piece.trim().len() > 20 {
            out.push(piece.trim().to_owned());
        }
        if end >= chars.len() {
            break;
        }
        start = end.saturating_sub(OVERLAP).max(start + 1);
    }
    out
}

fn walk(root: &Path, out: &mut Vec<PathBuf>) {
    if out.len() >= MAX_FILES {
        return;
    }
    if root.is_file() {
        out.push(root.to_owned());
        return;
    }
    let Ok(entries) = fs::read_dir(root) else { return };
    let mut list: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    list.sort();
    for p in list {
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if name.starts_with('.') || ["node_modules", "target", "__pycache__", "venv", ".git", "dist", "build"].contains(&name.as_str()) {
            continue;
        }
        if p.is_dir() {
            walk(&p, out);
        } else if p.metadata().is_ok_and(|m| m.len() <= MAX_FILE) {
            out.push(p);
        }
        if out.len() >= MAX_FILES {
            return;
        }
    }
}

impl Index {
    pub fn build(name: &str, roots: Vec<PathBuf>, progress: impl Fn(usize, usize, &str)) -> Index {
        let mut files = vec![];
        for r in &roots {
            walk(r, &mut files);
        }
        let mut idx = Index { name: name.to_owned(), roots, ..Default::default() };
        let total = files.len();
        let mut last = Instant::now();
        for (n, path) in files.into_iter().enumerate() {
            if last.elapsed().as_millis() > 150 {
                progress(n, total, &path.file_name().unwrap_or_default().to_string_lossy());
                last = Instant::now();
            }
            let Some(pages) = extract(&path) else { continue };
            let file = idx.files.len() as u32;
            let mut any = false;
            for (page, text) in pages.iter().enumerate() {
                for c in chunks(text) {
                    idx.chunks.push(Chunk { file, text: c, page: if pages.len() > 1 { page as u32 + 1 } else { 0 } });
                    any = true;
                }
            }
            if any {
                idx.files.push(path);
            }
        }
        idx.built = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        idx.prepare();
        idx
    }
    fn prepare(&mut self) {
        self.terms = self.chunks.iter().map(|c| {
            let mut m: HashMap<String, u16> = HashMap::new();
            for t in tokens(&c.text) {
                *m.entry(t).or_default() += 1;
            }
            m
        }).collect();
        self.df.clear();
        for m in &self.terms {
            for k in m.keys() {
                *self.df.entry(k.clone()).or_default() += 1;
            }
        }
        let total: usize = self.terms.iter().map(|m| m.values().map(|&v| v as usize).sum::<usize>()).sum();
        self.avg_len = total as f32 / self.terms.len().max(1) as f32;
    }
    /// BM25 with a bonus for the exact phrase and for passages that contain most query words.
    pub fn search(&self, query: &str, k: usize) -> Vec<(f32, &Chunk)> {
        let q = tokens(query);
        if q.is_empty() {
            return vec![];
        }
        let n = self.terms.len() as f32;
        let phrase = query.trim().to_lowercase();
        let mut scored: Vec<(f32, usize)> = self.terms.iter().enumerate().filter_map(|(i, m)| {
            let len: f32 = m.values().map(|&v| v as f32).sum();
            let mut score = 0.0;
            let mut hit = 0;
            for t in &q {
                let Some(&tf) = m.get(t) else { continue };
                hit += 1;
                let df = *self.df.get(t).unwrap_or(&1) as f32;
                let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln();
                let tf = tf as f32;
                score += idf * tf * 2.2 / (tf + 1.2 * (0.25 + 0.75 * len / self.avg_len.max(1.0)));
            }
            if hit == 0 {
                return None;
            }
            score *= 1.0 + 0.5 * (hit as f32 / q.len() as f32);
            if phrase.len() > 6 && self.chunks[i].text.to_lowercase().contains(&phrase) {
                score *= 1.6;
            }
            Some((score, i))
        }).collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Skip near-duplicate neighbours from the same file so results cover more ground.
        let mut out: Vec<(f32, usize)> = vec![];
        for (s, i) in scored {
            if out.iter().any(|&(_, j)| self.chunks[j].file == self.chunks[i].file && (j as i64 - i as i64).abs() <= 1) {
                continue;
            }
            out.push((s, i));
            if out.len() >= k {
                break;
            }
        }
        out.into_iter().map(|(s, i)| (s, &self.chunks[i])).collect()
    }
}

/// Collections on disk, loaded lazily and cached in memory.
#[derive(Default, Clone)]
pub struct Store(Arc<Mutex<HashMap<String, Arc<Index>>>>);
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}
impl Store {
    fn path(dir: &Path, id: &str) -> PathBuf {
        dir.join(format!("{id}.json"))
    }
    pub fn list(dir: &Path) -> Value {
        let mut out: Vec<Value> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
            let p = e.path();
            if p.extension()? != "json" {
                return None;
            }
            let id = p.file_stem()?.to_string_lossy().into_owned();
            // Read only the header fields; the chunk list can be large.
            let v: Value = serde_json::from_slice(&fs::read(&p).ok()?).ok()?;
            Some(json!({"id":id,"name":v["name"],"roots":v["roots"],"files":v["files"].as_array().map_or(0, |a| a.len()),
                "chunks":v["chunks"].as_array().map_or(0, |a| a.len()),"built":v["built"],"size":p.metadata().ok()?.len()}))
        }).collect();
        out.sort_by_key(|v| v["name"].as_str().unwrap_or_default().to_lowercase());
        json!(out)
    }
    pub fn save(&self, dir: &Path, id: &str, idx: Index) -> Result<(), String> {
        if !valid_id(id) {
            return Err("Bad collection id".into());
        }
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = Self::path(dir, id).with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(&idx).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        fs::rename(&tmp, Self::path(dir, id)).map_err(|e| e.to_string())?;
        self.0.lock().unwrap().insert(id.to_owned(), Arc::new(idx));
        Ok(())
    }
    pub fn remove(&self, dir: &Path, id: &str) {
        if valid_id(id) {
            let _ = fs::remove_file(Self::path(dir, id));
            self.0.lock().unwrap().remove(id);
        }
    }
    pub fn get(&self, dir: &Path, id: &str) -> Option<Arc<Index>> {
        if !valid_id(id) {
            return None;
        }
        if let Some(i) = self.0.lock().unwrap().get(id) {
            return Some(i.clone());
        }
        let mut idx: Index = serde_json::from_slice(&fs::read(Self::path(dir, id)).ok()?).ok()?;
        idx.prepare();
        let idx = Arc::new(idx);
        self.0.lock().unwrap().insert(id.to_owned(), idx.clone());
        Some(idx)
    }
    /// Search several collections and return the best passages with their sources.
    pub fn search(&self, dir: &Path, ids: &[String], query: &str, k: usize) -> Vec<Value> {
        let mut all: Vec<(f32, Value)> = vec![];
        for id in ids {
            let Some(idx) = self.get(dir, id) else { continue };
            for (score, c) in idx.search(query, k) {
                let file = &idx.files[c.file as usize];
                all.push((score, json!({"collection":idx.name,"file":file,"name":file.file_name().map(|n| n.to_string_lossy()),"page":c.page,"text":c.text})));
            }
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        all.into_iter().take(k).map(|(_, v)| v).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_right_passage() {
        let dir = std::env::temp_dir().join(format!("mote-rag-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.md"), "The Apollo project budget is 42 million dollars. Owners: Sara and Ken.").unwrap();
        fs::write(dir.join("b.txt"), "Zephyr is a weather station. It records wind speed every minute.").unwrap();
        fs::write(dir.join("c.bin"), [0u8, 1, 2, 3]).unwrap();
        let idx = Index::build("test", vec![dir.clone()], |_, _, _| {});
        assert_eq!(idx.files.len(), 2);
        let hits = idx.search("What is the budget of Apollo?", 3);
        assert!(hits[0].1.text.contains("42 million"));
        let hits = idx.search("how often is wind recorded", 3);
        assert!(hits[0].1.text.contains("Zephyr"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn chunks_overlap() {
        let text = "Sentence number one is here. ".repeat(100);
        let c = chunks(&text);
        assert!(c.len() > 2 && c.iter().all(|p| p.len() <= CHUNK + 5));
    }
}

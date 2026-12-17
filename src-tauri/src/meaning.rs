//! Ask by meaning: sentence vectors for Library passages, made on the Mac by Apple's on-device
//! NaturalLanguage framework (through the `maatalu-apple-ai` helper) and kept in one file so each passage
//! is only turned into a vector once. Nothing leaves the computer. Off a Mac, or for a language Apple has
//! no sentence model for, Ask ranks by keywords alone.

use maatalu_core::ask::text_key;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 6] = b"MTLMV1";

/// Vectors by passage fingerprint, for one language and model revision.
#[derive(Default)]
struct Index {
    language: String,
    revision: i64,
    vectors: HashMap<u64, Vec<f32>>,
}

impl Index {
    fn load(path: &Path) -> Index {
        Self::read(path).unwrap_or_default()
    }

    fn read(path: &Path) -> Option<Index> {
        let mut b = Vec::new();
        std::fs::File::open(path).ok()?.read_to_end(&mut b).ok()?;
        let mut at = 0usize;
        let mut take = |n: usize| -> Option<&[u8]> { let s = b.get(at..at + n)?; at += n; Some(s) };
        if take(6)? != MAGIC { return None; }
        let lang_len = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        let language = String::from_utf8(take(lang_len)?.to_vec()).ok()?;
        let revision = i64::from_le_bytes(take(8)?.try_into().ok()?);
        let dim = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        let count = u64::from_le_bytes(take(8)?.try_into().ok()?) as usize;
        let mut vectors = HashMap::with_capacity(count);
        for _ in 0..count {
            let key = u64::from_le_bytes(take(8)?.try_into().ok()?);
            let raw = take(dim * 4)?;
            vectors.insert(key, raw.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect());
        }
        Some(Index { language, revision, vectors })
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        let dim = self.vectors.values().map(Vec::len).max().unwrap_or(0);
        let mut b = Vec::with_capacity(32 + self.vectors.len() * (8 + dim * 4));
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&(self.language.len() as u32).to_le_bytes());
        b.extend_from_slice(self.language.as_bytes());
        b.extend_from_slice(&self.revision.to_le_bytes());
        b.extend_from_slice(&(dim as u32).to_le_bytes());
        let full: Vec<(&u64, &Vec<f32>)> = self.vectors.iter().filter(|(_, v)| v.len() == dim).collect();
        b.extend_from_slice(&(full.len() as u64).to_le_bytes());
        for (k, v) in full {
            b.extend_from_slice(&k.to_le_bytes());
            for x in v { b.extend_from_slice(&x.to_le_bytes()); }
        }
        if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
        let tmp = path.with_extension("tmp");
        std::fs::File::create(&tmp)?.write_all(&b)?;
        std::fs::rename(tmp, path)
    }
}

/// What the helper returned for one request.
struct Made {
    language: String,
    revision: i64,
    vectors: Vec<Vec<f32>>,
}

/// Asks the helper for vectors. `sample` decides the language. None off a Mac, without the helper, or for
/// a language Apple has no sentence model for.
fn make(helper: &Path, sample: &str, texts: &[String]) -> Option<Made> {
    let mut child = std::process::Command::new(helper).arg("--embed")
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null())
        .spawn().ok()?;
    let req = json!({ "sample": sample, "texts": texts });
    child.stdin.take()?.write_all(&serde_json::to_vec(&req).ok()?).ok()?;
    let out = child.wait_with_output().ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let vectors: Vec<Vec<f32>> = v.get("vectors")?.as_array()?.iter()
        .map(|row| row.as_array().map(|r| r.iter().filter_map(Value::as_f64).map(|x| x as f32).collect()).unwrap_or_default())
        .collect();
    if vectors.len() != texts.len() { return None; }
    Some(Made {
        language: v.get("language").and_then(Value::as_str).unwrap_or_default().to_string(),
        revision: v.get("revision").and_then(Value::as_i64).unwrap_or(0),
        vectors,
    })
}

/// The helper that makes vectors, next to Maatalu's own program inside the app; None off a Mac.
pub fn helper() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") { return None; }
    let p = std::env::current_exe().ok()?.parent()?.join("maatalu-apple-ai");
    p.exists().then_some(p)
}

/// Vectors for `query` and each of `texts`, reusing the index at `path` and adding what's new to it.
/// With `prune` (a question over the whole Library) vectors for passages that no longer exist are dropped.
pub fn vectors(path: &Path, query: &str, texts: &[String], prune: bool) -> Option<(Vec<f32>, Vec<Vec<f32>>)> {
    let helper = helper()?;
    let mut index = Index::load(path);
    let keys: Vec<u64> = texts.iter().map(|t| text_key(t)).collect();
    // The language is judged on a slice of the Library, so a short question can't flip it.
    let sample: String = texts.iter().take(40).map(String::as_str).collect::<Vec<_>>().join("\n");
    let missing: Vec<usize> = (0..texts.len()).filter(|&i| !index.vectors.contains_key(&keys[i])).collect();

    // The question always needs a vector; new passages are made in the same request.
    let mut batch: Vec<String> = vec![query.to_string()];
    batch.extend(missing.iter().map(|&i| texts[i].clone()));
    let mut made = make(&helper, &sample, &batch)?;
    let mut changed = !missing.is_empty();
    if made.language != index.language || made.revision != index.revision {
        // A different language or model revision: vectors from before can't be compared with these.
        let all_new = missing.len() == texts.len();
        index = Index { language: made.language.clone(), revision: made.revision, vectors: HashMap::new() };
        changed = true;
        if !all_new {
            let mut batch = vec![query.to_string()];
            batch.extend(texts.iter().cloned());
            made = make(&helper, &sample, &batch)?;
            for (i, v) in made.vectors.drain(1..).enumerate() { index.vectors.insert(keys[i], v); }
        } else {
            for (j, v) in made.vectors.drain(1..).enumerate() { index.vectors.insert(keys[missing[j]], v); }
        }
    } else {
        for (j, v) in made.vectors.drain(1..).enumerate() { index.vectors.insert(keys[missing[j]], v); }
    }
    let query_vec = made.vectors.into_iter().next().unwrap_or_default();
    if prune {
        let keep: std::collections::HashSet<u64> = keys.iter().copied().collect();
        let before = index.vectors.len();
        index.vectors.retain(|k, _| keep.contains(k));
        changed |= index.vectors.len() != before;
    }
    let out: Vec<Vec<f32>> = keys.iter().map(|k| index.vectors.get(k).cloned().unwrap_or_default()).collect();
    if changed { let _ = index.save(path); }
    Some((query_vec, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_round_trips() {
        let dir = std::env::temp_dir().join(format!("maatalu-meaning-{}", std::process::id()));
        let path = dir.join("meaning.bin");
        let mut i = Index { language: "en".into(), revision: 3, vectors: HashMap::new() };
        i.vectors.insert(7, vec![0.5, -1.0, 2.0]);
        i.vectors.insert(9, vec![1.0, 0.0, 0.25]);
        i.save(&path).unwrap();
        let back = Index::load(&path);
        assert_eq!((back.language.as_str(), back.revision), ("en", 3));
        assert_eq!(back.vectors.get(&7), Some(&vec![0.5, -1.0, 2.0]));
        assert_eq!(back.vectors.len(), 2);
        std::fs::write(&path, b"junk").unwrap();
        assert!(Index::load(&path).vectors.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}

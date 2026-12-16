//! The model catalogue: every model Handy and Meetily offer, plus cloud providers
//! (data/models.json, built by tools/build_catalog.py).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Speech to text.
    Speech,
    /// Telling speakers apart.
    Speakers,
    /// Silence detection, turn-taking and language identification.
    Helper,
    /// Summaries and Ask, on this computer.
    Summary,
    /// A hosted service used with the person's own key.
    Cloud,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Download {
    pub url: String,
    pub filename: String,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub family: String,
    pub parameters: String,
    pub languages: Vec<String>,
    pub size_bytes: u64,
    pub live: bool,
    pub speakers: bool,
    pub translate: bool,
    pub detects_language: bool,
    pub license: String,
    pub description: String,
    /// Which runtime runs it: "transcribe-cpp", "whisper-cpp", "onnx", "llama-cpp", "apple", "ollama" or "cloud".
    pub engine: String,
    /// Where it comes from: "handy", "meetily" or "maatalu".
    pub sources: Vec<String>,
    pub curated: bool,
    pub recommended: bool,
    pub download: Option<Download>,
}

impl Model {
    /// True when Maatalu 0.1 can run this model itself.
    pub fn runs_in_this_version(&self) -> bool {
        matches!(self.engine.as_str(), "transcribe-cpp" | "whisper-cpp")
    }
    pub fn english_only(&self) -> bool {
        self.languages == ["en"]
    }
}

#[derive(Debug, Clone, Deserialize)]
struct CatalogFile {
    models: Vec<Model>,
}

/// The computer Maatalu runs on, for recommendations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hardware {
    pub memory_gb: f64,
    pub apple_silicon: bool,
    pub has_gpu: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommendation {
    pub dictation: String,
    pub meetings: String,
    pub summaries: String,
}

#[derive(Debug, Clone)]
pub struct Catalog {
    pub models: Vec<Model>,
}

impl Catalog {
    pub fn bundled() -> Catalog {
        let file: CatalogFile = serde_json::from_str(include_str!("../data/models.json")).expect("bundled models.json is valid");
        Catalog { models: file.models }
    }

    pub fn get(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }

    pub fn of_kind(&self, kind: Kind) -> impl Iterator<Item = &Model> {
        self.models.iter().filter(move |m| m.kind == kind)
    }

    /// The models to suggest for a computer. Parakeet V3 is fast on any recent CPU, so it is the
    /// dictation default everywhere; meetings get Whisper Large v3 Turbo when there's a GPU or
    /// Apple silicon and enough memory, otherwise Parakeet too.
    pub fn recommend(&self, hw: Hardware) -> Recommendation {
        let fast = "parakeet-tdt-0.6b-v3";
        let accurate = "whisper-large-v3-turbo";
        let meetings = if (hw.apple_silicon || hw.has_gpu) && hw.memory_gb >= 8.0 { accurate } else { fast };
        let summaries = if hw.apple_silicon { "apple-intelligence" } else if hw.memory_gb >= 16.0 { "qwen3.5-4b" } else { "qwen3.5-2b" };
        Recommendation { dictation: fast.into(), meetings: meetings.into(), summaries: summaries.into() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_catalogue_is_complete() {
        let c = Catalog::bundled();
        assert_eq!(c.models.len(), 109);
        assert_eq!(c.of_kind(Kind::Cloud).count(), 10);
        let mut ids: Vec<_> = c.models.iter().map(|m| m.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), c.models.len(), "ids are unique");
        for m in &c.models {
            if m.kind != Kind::Cloud && m.engine != "apple" && m.engine != "ollama" && m.engine != "onnx" {
                let d = m.download.as_ref().unwrap_or_else(|| panic!("{} has no download", m.id));
                assert!(d.url.starts_with("https://huggingface.co/"), "{}", m.id);
            }
        }
    }

    #[test]
    fn recommendations_exist_and_fit_the_machine() {
        let c = Catalog::bundled();
        for hw in [
            Hardware { memory_gb: 16.0, apple_silicon: true, has_gpu: false },
            Hardware { memory_gb: 8.0, apple_silicon: false, has_gpu: false },
            Hardware { memory_gb: 32.0, apple_silicon: false, has_gpu: true },
        ] {
            let r = c.recommend(hw);
            for id in [&r.dictation, &r.meetings, &r.summaries] {
                assert!(c.get(id).is_some(), "{id} is in the catalogue");
            }
        }
        let low = c.recommend(Hardware { memory_gb: 8.0, apple_silicon: false, has_gpu: false });
        assert_eq!(low.meetings, "parakeet-tdt-0.6b-v3");
        let mac = c.recommend(Hardware { memory_gb: 16.0, apple_silicon: true, has_gpu: false });
        assert_eq!(mac.summaries, "apple-intelligence");
        assert!(c.get(&mac.dictation).unwrap().runs_in_this_version());
    }
}

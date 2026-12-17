//! The model catalogue: speech, speaker and summary models that run on this computer, plus cloud providers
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

/// How accurate a speech model is, as word error rates in percent (lower is better), from the
/// Open ASR Leaderboard (data/accuracy.json, built by tools/accuracy.py). A missing figure means
/// the leaderboard didn't measure the model on that test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accuracy {
    pub leaderboard_name: String,
    /// The figures are for the full-size original of this compressed copy.
    pub measured_on_full_size: bool,
    /// Meeting recordings (AMI).
    pub meetings: Option<f32>,
    /// The average across the English test sets.
    pub english: Option<f32>,
    /// The average across the other languages tested.
    pub other_languages: Option<f32>,
}

/// Where the accuracy figures come from, for the note under them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccuracySource {
    pub source: String,
    pub url: String,
    /// The date the figures were read, as YYYY-MM-DD.
    pub read: String,
}

#[derive(Debug, Clone, Deserialize)]
struct AccuracyFile {
    #[serde(flatten)]
    source: AccuracySource,
    models: std::collections::BTreeMap<String, Accuracy>,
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
    pub accuracy: std::collections::BTreeMap<String, Accuracy>,
    pub accuracy_source: AccuracySource,
}

impl Catalog {
    pub fn bundled() -> Catalog {
        let file: CatalogFile = serde_json::from_str(include_str!("../data/models.json")).expect("bundled models.json is valid");
        let acc: AccuracyFile = serde_json::from_str(include_str!("../data/accuracy.json")).expect("bundled accuracy.json is valid");
        Catalog { models: file.models, accuracy: acc.models, accuracy_source: acc.source }
    }

    /// The measured accuracy of a model, if the leaderboard has measured it.
    pub fn accuracy(&self, id: &str) -> Option<&Accuracy> {
        self.accuracy.get(id)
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
    fn accuracy_figures_belong_to_speech_models_and_make_sense() {
        let c = Catalog::bundled();
        assert!(c.accuracy.len() >= 20, "only {} models measured", c.accuracy.len());
        assert!(c.accuracy_source.url.starts_with("https://huggingface.co/spaces/hf-audio/open_asr_leaderboard"));
        assert_eq!(c.accuracy_source.read.len(), 10);
        for (id, a) in &c.accuracy {
            let m = c.get(id).unwrap_or_else(|| panic!("{id} isn't in the catalogue"));
            assert_eq!(m.kind, Kind::Speech, "{id}");
            assert!(a.meetings.is_some() || a.english.is_some() || a.other_languages.is_some(), "{id} has no figures");
            for v in [a.meetings, a.english, a.other_languages].into_iter().flatten() {
                assert!((0.5..60.0).contains(&v), "{id}: {v}% isn't a plausible error rate");
            }
            // A compressed copy takes its original's figures, and says so.
            if a.measured_on_full_size { assert!(id.contains("q5") || id.contains("onnx"), "{id}"); }
        }
        let turbo = c.accuracy("whisper-large-v3-turbo").expect("the default meeting model is measured");
        assert!(turbo.meetings.unwrap() > turbo.english.unwrap(), "meetings are harder than read speech");
        assert!(c.accuracy("whisper-small").is_none());
    }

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

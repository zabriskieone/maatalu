//! Tidying a raw transcript before it's pasted: filler words, spacing, capitals, and your own
//! spellings for names and terms.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupOptions {
    pub remove_fillers: bool,
    pub fix_punctuation: bool,
    /// Names and terms spelled your way, e.g. "Maatalu", "RidgeGlow".
    pub custom_words: Vec<String>,
}

impl Default for CleanupOptions {
    fn default() -> Self {
        CleanupOptions { remove_fillers: true, fix_punctuation: true, custom_words: vec![] }
    }
}

const FILLERS: &[&str] = &["um", "umm", "uh", "uhh", "erm", "er", "hmm", "mm"];

fn strip_word_punct(w: &str) -> (&str, &str) {
    let end = w.trim_end_matches(|c: char| ",.!?;:".contains(c));
    (end, &w[end.len()..])
}

/// Cleans a transcript. Fillers like "um" and "uh" go; "you know" stays, since it's sometimes meant.
pub fn clean(text: &str, opt: &CleanupOptions) -> String {
    let mut words: Vec<String> = Vec::new();
    for raw in text.split_whitespace() {
        let (core, punct) = strip_word_punct(raw);
        if opt.remove_fillers && FILLERS.contains(&core.to_lowercase().as_str()) {
            // keep sentence-ending punctuation that followed a filler
            if let Some(last) = words.last_mut() {
                if punct.contains(['.', '?', '!']) && !last.ends_with(['.', '?', '!']) {
                    let trimmed = last.trim_end_matches(',').to_string();
                    *last = trimmed + &punct.chars().filter(|c| ".?!".contains(*c)).collect::<String>();
                }
            }
            continue;
        }
        let mut word = core.to_string();
        if let Some(custom) = opt.custom_words.iter().find(|c| c.eq_ignore_ascii_case(core)) {
            word = custom.clone();
        }
        words.push(word + punct);
    }
    let mut out = words.join(" ");
    if opt.fix_punctuation {
        for (a, b) in [(" ,", ","), (" .", "."), (" ?", "?"), (" !", "!"), (",,", ","), (" ;", ";"), (" :", ":")] {
            while out.contains(a) { out = out.replace(a, b); }
        }
        out = capitalise_sentences(&out);
    }
    out.trim().to_string()
}

fn capitalise_sentences(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cap = true;
    for c in s.chars() {
        if cap && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            cap = false;
        } else {
            out.push(c);
            if ".?!".contains(c) { cap = true; }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_fillers_and_fixes_spacing() {
        let o = CleanupOptions::default();
        assert_eq!(clean("um so we should uh ship on the 14th , right ?", &o), "So we should ship on the 14th, right?");
        assert_eq!(clean("that works. let's tell them um.", &o), "That works. Let's tell them.");
    }

    #[test]
    fn spells_custom_words_your_way() {
        let o = CleanupOptions { custom_words: vec!["Maatalu".into(), "RidgeGlow".into()], ..Default::default() };
        assert_eq!(clean("open maatalu and ridgeglow.", &o), "Open Maatalu and RidgeGlow.");
    }

    #[test]
    fn can_leave_text_alone() {
        let o = CleanupOptions { remove_fillers: false, fix_punctuation: false, custom_words: vec![] };
        assert_eq!(clean("um hello there", &o), "um hello there");
    }
}

//! The AI engines behind summaries and Ask: Apple Intelligence (on the Mac, through a small helper),
//! a local model server (Ollama, LM Studio or anything OpenAI-compatible), or a cloud provider with the
//! person's own key. Keys live in the macOS Keychain or Windows Credential Manager, never in settings.
//!
//! Only the cloud engines send text off the computer, and only the transcript text being summarised or the
//! passages a question is answered from.

use maatalu_core::ask::{self, Passage};
use maatalu_core::assist::{self, Prompt, Summary};
use maatalu_core::library::Note;
use maatalu_core::settings::Settings;
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;

const KEYCHAIN: &str = "com.zabriskielabs.maatalu";
pub const CLOUD: [&str; 3] = ["anthropic", "openai", "gemini"];

/// Claude models offered in Settings (first is the default), with their prices in US dollars per million
/// tokens, input / output (Anthropic's published prices, November 2026).
pub const CLAUDE_MODELS: [(&str, &str); 3] = [
    ("claude-opus-5-5", "Opus 5.5: best ($4 / $20)"),
    ("claude-sonnet-5-5", "Sonnet 5.5: balanced ($2 / $10)"),
    ("claude-haiku-5-5", "Haiku 5.5: cheapest ($0.10 / $0.50)"),
];

/// How much text an engine can take at once, and how long its answers may be.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Transcript characters per summary request; longer notes are summarised in parts, then merged.
    pub chunk_chars: usize,
    /// Passage characters sent with a question.
    pub ask_chars: usize,
    pub max_tokens: u32,
}

#[derive(Debug, Clone)]
pub enum Engine {
    Apple,
    Local { url: String, model: String },
    Anthropic { key: String, model: String },
    OpenAi { key: String, model: String },
    Gemini { key: String, model: String },
}

impl Engine {
    pub fn limits(&self) -> Limits {
        match self {
            // Apple's on-device model has a 4,096-token window shared by instructions, transcript and reply.
            Engine::Apple => Limits { chunk_chars: 6_000, ask_chars: 5_000, max_tokens: 900 },
            // Local servers often run small models with short default windows.
            Engine::Local { .. } => Limits { chunk_chars: 8_000, ask_chars: 8_000, max_tokens: 1_200 },
            Engine::Anthropic { .. } => Limits { chunk_chars: 300_000, ask_chars: 60_000, max_tokens: 16_000 },
            Engine::OpenAi { .. } | Engine::Gemini { .. } => Limits { chunk_chars: 200_000, ask_chars: 60_000, max_tokens: 8_000 },
        }
    }

    /// "Claude (claude-opus-5-5)", for the summary's footnote.
    pub fn label(&self) -> String {
        match self {
            Engine::Apple => "Apple Intelligence".into(),
            Engine::Local { model, .. } => format!("Local model ({model})"),
            Engine::Anthropic { model, .. } => format!("Claude ({model})"),
            Engine::OpenAi { model, .. } => format!("OpenAI ({model})"),
            Engine::Gemini { model, .. } => format!("Gemini ({model})"),
        }
    }
}

pub fn model_for(settings: &Settings, engine: &str) -> String {
    let set = settings.ai_models.get(engine).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    set.unwrap_or_else(|| match engine {
        "anthropic" => CLAUDE_MODELS[0].0.into(),
        _ => String::new(),
    })
}

// ---- Keys ----

fn entry(provider: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYCHAIN, provider).map_err(|e| format!("Couldn't open the keychain: {e}"))
}

pub fn get_key(provider: &str) -> Option<String> {
    entry(provider).ok()?.get_password().ok().filter(|k| !k.trim().is_empty())
}

pub fn set_key(provider: &str, key: &str) -> Result<(), String> {
    if !CLOUD.contains(&provider) { return Err("Unknown provider.".into()); }
    let e = entry(provider)?;
    let key = key.trim();
    if key.is_empty() {
        match e.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(format!("Couldn't remove the key: {err}")),
        }
    } else {
        e.set_password(key).map_err(|err| format!("Couldn't save the key: {err}"))
    }
}

// ---- Choosing and describing the engine ----

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub engine: String,
    pub ready: bool,
    /// What to do next, or what the engine is, in a sentence.
    pub detail: String,
    /// True if text leaves the computer with this engine.
    pub cloud: bool,
    pub has_key: std::collections::BTreeMap<String, bool>,
    /// None off a Mac.
    pub apple_available: Option<bool>,
    pub claude_models: Vec<(String, String)>,
}

pub fn status(settings: &Settings) -> Status {
    let engine = settings.summary_engine.clone();
    let has_key = CLOUD.iter().map(|p| (p.to_string(), get_key(p).is_some())).collect();
    let apple = apple_check();
    let (ready, detail) = match engine.as_str() {
        "apple-intelligence" => match &apple {
            Some(Ok(())) => (true, "Apple Intelligence, on this Mac. Nothing leaves your computer.".to_string()),
            Some(Err(why)) => (false, why.clone()),
            None => (false, "Apple Intelligence is only on Macs. Pick another engine.".into()),
        },
        "local" => {
            let m = model_for(settings, "local");
            if m.is_empty() { (false, "Type the name of a model your local server has, for example llama3.2.".into()) }
            else { (true, format!("{m} on {}. Nothing leaves your computer.", settings.local_url)) }
        }
        p @ ("anthropic" | "openai" | "gemini") => {
            if get_key(p).is_none() { (false, "Add your API key to use this engine.".into()) }
            else if model_for(settings, p).is_empty() { (false, "Type the model name to use.".into()) }
            else { (true, format!("{}. The text you summarise or ask about is sent to {}.", model_for(settings, p), provider_name(p))) }
        }
        _ => (false, "Summaries and Ask answers are off. Search still works.".into()),
    };
    Status {
        cloud: CLOUD.contains(&engine.as_str()),
        engine,
        ready,
        detail,
        has_key,
        apple_available: apple.map(|r| r.is_ok()),
        claude_models: CLAUDE_MODELS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
    }
}

pub fn provider_name(p: &str) -> &'static str {
    match p { "anthropic" => "Anthropic", "openai" => "OpenAI", "gemini" => "Google", _ => "the provider" }
}

/// The engine Settings points to, ready to use, or why not.
pub fn current(settings: &Settings) -> Result<Engine, String> {
    let st = status(settings);
    if !st.ready { return Err(st.detail); }
    let model = model_for(settings, &settings.summary_engine);
    let key = || get_key(&settings.summary_engine).unwrap_or_default();
    Ok(match settings.summary_engine.as_str() {
        "apple-intelligence" => Engine::Apple,
        "local" => Engine::Local { url: settings.local_url.trim().trim_end_matches('/').to_string(), model },
        "anthropic" => Engine::Anthropic { key: key(), model },
        "openai" => Engine::OpenAi { key: key(), model },
        "gemini" => Engine::Gemini { key: key(), model },
        _ => return Err(st.detail),
    })
}

// ---- Running a prompt ----

fn client(secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder().timeout(Duration::from_secs(secs)).build().map_err(|e| e.to_string())
}

async fn post(req: reqwest::RequestBuilder, body: &Value, who: &str) -> Result<Value, String> {
    let resp = req.header("content-type", "application/json").body(serde_json::to_vec(body).unwrap()).send().await
        .map_err(|e| if e.is_timeout() { format!("{who} took too long to answer. Try again.") }
                     else if e.is_connect() { format!("Couldn't reach {who}. Check your connection{}.", if who.starts_with("the local") { " and that the server is running" } else { "" }) }
                     else { format!("Couldn't reach {who}: {e}") })?;
    let status = resp.status();
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if !status.is_success() {
        let msg = v.pointer("/error/message").and_then(Value::as_str)
            .or_else(|| v.get("error").and_then(Value::as_str))
            .unwrap_or("no details");
        return Err(match status.as_u16() {
            401 | 403 => format!("{who} didn't accept the API key. Check it in Settings → Models and AI. ({msg})"),
            404 => format!("{who} doesn't know that model. Check its name in Settings. ({msg})"),
            429 => format!("{who} says you've hit a rate or spending limit. Try again later. ({msg})"),
            _ => format!("{who} returned an error ({status}): {msg}"),
        });
    }
    Ok(v)
}

/// Sends a prompt and returns the reply text.
pub async fn complete(engine: &Engine, p: &Prompt) -> Result<String, String> {
    match engine {
        Engine::Apple => apple(p).await,
        Engine::Anthropic { key, model } => {
            // Opus and Sonnet 5.5 can decline a request their safety checks flag; server-side fallbacks re-run it
            // on a model Anthropic picks for that case, within the same call.
            let fallbacks = model.starts_with("claude-opus-5-5") || model.starts_with("claude-sonnet-5-5");
            let mut body = json!({
                "model": model,
                "max_tokens": p.max_tokens,
                "system": p.system,
                "messages": [{"role": "user", "content": p.user}],
            });
            let mut req = client(300)?.post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", key).header("anthropic-version", "2026-10-21");
            if fallbacks {
                body["fallbacks"] = json!("default");
                req = req.header("anthropic-beta", "server-side-fallback-2026-07-01");
            }
            let v = post(req, &body, "Anthropic").await?;
            if v.get("stop_reason").and_then(Value::as_str) == Some("refusal") {
                return Err("Claude declined this request. Try another engine for this note.".into());
            }
            // Only text blocks are the answer; thinking blocks come back empty.
            let text: String = v.get("content").and_then(Value::as_array).into_iter().flatten()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str)).collect();
            if text.trim().is_empty() { return Err("Claude returned an empty answer. Try again.".into()); }
            Ok(text)
        }
        Engine::OpenAi { key, model } => {
            let body = json!({
                "model": model,
                "max_completion_tokens": p.max_tokens,
                "messages": [{"role": "system", "content": p.system}, {"role": "user", "content": p.user}],
            });
            let req = client(300)?.post("https://api.openai.com/v1/chat/completions").bearer_auth(key);
            chat_text(post(req, &body, "OpenAI").await?, "OpenAI")
        }
        Engine::Local { url, model } => {
            let body = json!({
                "model": model,
                "max_tokens": p.max_tokens,
                "messages": [{"role": "system", "content": p.system}, {"role": "user", "content": p.user}],
                "stream": false,
            });
            let req = client(600)?.post(format!("{url}/chat/completions"));
            chat_text(post(req, &body, "the local model server").await?, "The local model")
        }
        Engine::Gemini { key, model } => {
            let body = json!({
                "systemInstruction": {"parts": [{"text": p.system}]},
                "contents": [{"role": "user", "parts": [{"text": p.user}]}],
                "generationConfig": {"maxOutputTokens": p.max_tokens},
            });
            let req = client(300)?
                .post(format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"))
                .header("x-goog-api-key", key);
            let v = post(req, &body, "Google").await?;
            let text: String = v.pointer("/candidates/0/content/parts").and_then(Value::as_array).into_iter().flatten()
                .filter_map(|x| x.get("text").and_then(Value::as_str)).collect();
            if text.trim().is_empty() {
                let why = v.pointer("/candidates/0/finishReason").or_else(|| v.pointer("/promptFeedback/blockReason"))
                    .and_then(Value::as_str).unwrap_or("no reason given");
                return Err(format!("Gemini returned no answer ({why})."));
            }
            Ok(text)
        }
    }
}

fn chat_text(v: Value, who: &str) -> Result<String, String> {
    let text = v.pointer("/choices/0/message/content").and_then(Value::as_str).unwrap_or_default();
    if text.trim().is_empty() {
        let why = v.pointer("/choices/0/finish_reason").and_then(Value::as_str).unwrap_or("no reason given");
        return Err(format!("{who} returned an empty answer ({why})."));
    }
    Ok(text.to_string())
}

// ---- Summaries and answers ----

/// Summarises a note: in one go if it fits the engine, otherwise piece by piece, then merging the pieces
/// (at least two at a time, in batches that fit) until one summary is left. `progress(step, steps)`.
pub async fn summarize(engine: &Engine, note: &Note, progress: impl Fn(usize, usize)) -> Result<Summary, String> {
    let lines = assist::transcript_lines(note);
    if lines.is_empty() { return Err("There's nothing in this note to summarise.".into()); }
    let lim = engine.limits();
    let chunks = assist::chunk_lines(&lines, lim.chunk_chars);
    let n = chunks.len();
    let steps = if n > 1 { n + 1 } else { 1 };
    let mut parts: Vec<Summary> = Vec::new();
    for (i, c) in chunks.iter().enumerate() {
        progress(i, steps);
        let reply = complete(engine, &assist::summary_prompt(&note.title, c, Some((i, n)), lim.max_tokens)).await?;
        parts.push(assist::parse_summary(&reply)?);
    }
    while parts.len() > 1 {
        progress(n, steps);
        let mut next = Vec::new();
        let mut batch: Vec<Summary> = Vec::new();
        let mut size = 0;
        for p in std::mem::take(&mut parts) {
            let sz = serde_json::to_string(&p).map(|s| s.len()).unwrap_or(0);
            if batch.len() >= 2 && size + sz > lim.chunk_chars {
                let reply = complete(engine, &assist::combine_prompt(&note.title, &batch, lim.max_tokens)).await?;
                next.push(assist::parse_summary(&reply)?);
                batch.clear();
                size = 0;
            }
            size += sz;
            batch.push(p);
        }
        if batch.len() == 1 { next.push(batch.remove(0)); }
        else if !batch.is_empty() {
            let reply = complete(engine, &assist::combine_prompt(&note.title, &batch, lim.max_tokens)).await?;
            next.push(assist::parse_summary(&reply)?);
        }
        parts = next;
    }
    let mut summary = parts.remove(0);
    assist::anchor_times(&mut summary, note);
    summary.engine = engine.label();
    Ok(summary)
}

/// Answers a question from the notes' best passages. Returns the answer, the passages it was given
/// (numbered from 1 in the answer) and the numbers it cites. Errors if nothing matches.
pub async fn answer(engine: &Engine, notes: &[Note], question: &str, ranked: Vec<Passage>) -> Result<(String, Vec<Passage>, Vec<usize>), String> {
    let lim = engine.limits();
    let passages = ask::context_from(notes, ranked, lim.ask_chars);
    if passages.is_empty() {
        return Err("Nothing in your Library matches that question. Try other words, or ask about one note.".into());
    }
    let reply = complete(engine, &assist::ask_prompt(question, &passages, lim.max_tokens.min(4_000))).await?;
    let cited = assist::citations(&reply).into_iter().filter(|&c| c <= passages.len()).collect();
    Ok((reply.trim().to_string(), passages, cited))
}

// ---- Apple Intelligence ----

/// The helper sits next to Maatalu's own program inside the app.
fn apple_helper() -> Option<std::path::PathBuf> {
    if !cfg!(target_os = "macos") { return None; }
    let p = std::env::current_exe().ok()?.parent()?.join("maatalu-apple-ai");
    p.exists().then_some(p)
}

/// None off a Mac; otherwise whether Apple Intelligence can run, and why not.
pub fn apple_check() -> Option<Result<(), String>> {
    if !cfg!(target_os = "macos") { return None; }
    let Some(helper) = apple_helper() else { return Some(Err("This build doesn't include Apple Intelligence support.".into())) };
    let out = match std::process::Command::new(helper).arg("--check").output() {
        Ok(o) => o,
        Err(_) => return Some(Err("Apple Intelligence needs macOS 26 or later.".into())),
    };
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    if v.get("available").and_then(Value::as_bool) == Some(true) { return Some(Ok(())); }
    let reason = v.get("reason").and_then(Value::as_str).unwrap_or_default().to_lowercase();
    Some(Err(if out.stdout.is_empty() { "Apple Intelligence needs macOS 26 or later on an Apple silicon Mac.".into() }
        else if reason.contains("notenabled") { "Turn on Apple Intelligence in System Settings → Apple Intelligence & Siri.".into() }
        else if reason.contains("notready") { "Apple Intelligence is still downloading its model. Try again in a little while.".into() }
        else if reason.contains("eligible") { "This Mac can't run Apple Intelligence. Pick another engine.".into() }
        else { format!("Apple Intelligence isn't available ({reason}).") }))
}

async fn apple(p: &Prompt) -> Result<String, String> {
    let helper = apple_helper().ok_or("This build doesn't include Apple Intelligence support.")?;
    let req = json!({"instructions": p.system, "prompt": p.user, "maxTokens": p.max_tokens, "schema": p.schema});
    let out = tauri::async_runtime::spawn_blocking(move || {
        use std::io::Write;
        let mut child = std::process::Command::new(helper)
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null())
            .spawn().map_err(|e| format!("Couldn't start Apple Intelligence: {e}"))?;
        child.stdin.take().unwrap().write_all(&serde_json::to_vec(&req).unwrap()).map_err(|e| e.to_string())?;
        child.wait_with_output().map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())??;
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    if let Some(t) = v.get("text").and_then(Value::as_str) { return Ok(t.to_string()); }
    let err = v.get("error").and_then(Value::as_str).unwrap_or("no answer").to_lowercase();
    Err(if err.contains("context") { "That was too long for Apple Intelligence in one go. Try again; Maatalu will split it smaller.".into() }
        else if err.contains("guardrail") || err.contains("refusal") { "Apple Intelligence declined this text. Try another engine for this note.".into() }
        else if err.contains("unavailable") { "Apple Intelligence isn't available right now. Check System Settings.".into() }
        else { format!("Apple Intelligence couldn't answer ({err}).") })
}

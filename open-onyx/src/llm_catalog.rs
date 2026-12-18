//! Provider presets and model discovery for the LLM setup managers (TUI/PWA).
//!
//! Model listing is a read-only helper over `ureq` (already a workspace
//! dependency): it validates the endpoint with the same anti-exfiltration
//! rules as `validate_api_base`, never logs/returns the API key, caps the
//! response size, and supports OpenRouter/OpenCode (including the Go gateway's
//! `/v1/models` path) plus Gemini and Anthropic native model endpoints.

use std::io::Read;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use crate::anthropic::DEFAULT_ANTHROPIC_MODEL;
use crate::gemini::DEFAULT_GEMINI_MODEL;
use crate::llm_profile::{
    LlmProvider, OPENCODE_CONSOLE_API_BASE, OPENCODE_GO_API_BASE, OPENROUTER_API_BASE,
    api_base_host, env_key_for_base, is_loopback_host, key_env_hint, normalize_api_base,
    validate_api_base,
};
use crate::openai::{DEFAULT_OPENAI_API_BASE, DEFAULT_OPENAI_MODEL};

const MAX_MODEL_LIST_BYTES: u64 = 4 * 1024 * 1024;
const MODEL_LIST_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const MODEL_LIST_READ_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub(crate) struct LlmPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub provider: &'static str,
    pub api_base: Option<&'static str>,
    pub default_model: Option<&'static str>,
    pub env_hint: Option<&'static str>,
    pub requires_key: bool,
    pub list_models: bool,
    pub notes: &'static str,
}

pub(crate) const PRESETS: &[LlmPreset] = &[
    LlmPreset {
        id: "gemini",
        label: "Gemini (Google AI Studio)",
        provider: "gemini",
        api_base: None,
        default_model: Some(DEFAULT_GEMINI_MODEL),
        env_hint: Some("GEMINI_API_KEY"),
        requires_key: true,
        list_models: true,
        notes: "API key from https://aistudio.google.com/apikey (not a Google One subscription).",
    },
    LlmPreset {
        id: "openai",
        label: "OpenAI API",
        provider: "openai",
        api_base: None,
        default_model: Some(DEFAULT_OPENAI_MODEL),
        env_hint: Some("OPENAI_API_KEY"),
        requires_key: true,
        list_models: true,
        notes: "Official OpenAI API endpoint.",
    },
    LlmPreset {
        id: "anthropic",
        label: "Anthropic API",
        provider: "anthropic",
        api_base: None,
        default_model: Some(DEFAULT_ANTHROPIC_MODEL),
        env_hint: Some("ANTHROPIC_API_KEY"),
        requires_key: true,
        list_models: true,
        notes: "Native Anthropic Messages API key.",
    },
    LlmPreset {
        id: "openrouter",
        label: "OpenRouter",
        provider: "openai",
        api_base: Some(OPENROUTER_API_BASE),
        default_model: Some("openai/gpt-4o-mini"),
        env_hint: Some("OPENROUTER_API_KEY"),
        requires_key: true,
        list_models: true,
        notes: "OpenAI-compatible gateway; fetch the catalog after entering your OpenRouter key.",
    },
    LlmPreset {
        id: "opencode-go",
        label: "OpenCode Go (subscription)",
        provider: "openai",
        api_base: Some(OPENCODE_GO_API_BASE),
        default_model: Some("kimi-k3"),
        env_hint: Some("OPENCODE_API_KEY"),
        requires_key: true,
        list_models: true,
        notes: "Console personal key (oc_sk_...) from a workspace with an active Go/Go Plus/Go Teams plan; lists the Go model catalog.",
    },
    LlmPreset {
        id: "opencode-console",
        label: "OpenCode Console (pay-as-you-go)",
        provider: "openai",
        api_base: Some(OPENCODE_CONSOLE_API_BASE),
        default_model: Some("gpt-5.3-codex"),
        env_hint: Some("OPENCODE_API_KEY"),
        requires_key: true,
        list_models: true,
        notes: "OpenCode Console gateway with workspace credits (pay-as-you-go).",
    },
    LlmPreset {
        id: "ollama",
        label: "Ollama (local)",
        provider: "openai",
        api_base: Some("http://127.0.0.1:11434/v1"),
        default_model: Some("qwen2.5-coder:14b"),
        env_hint: None,
        requires_key: false,
        list_models: true,
        notes: "Local Ollama server; no API key required.",
    },
    LlmPreset {
        id: "custom-openai",
        label: "OpenAI-compatible (custom endpoint)",
        provider: "openai",
        api_base: None,
        default_model: Some(DEFAULT_OPENAI_MODEL),
        env_hint: None,
        requires_key: false,
        list_models: true,
        notes: "Any OpenAI-compatible endpoint (vLLM, LM Studio, proxy). Remote non-official hosts require custom-host opt-in.",
    },
];

pub(crate) fn presets() -> &'static [LlmPreset] {
    PRESETS
}

pub(crate) fn preset_by_id(id: &str) -> Option<&'static LlmPreset> {
    let id = id.trim().to_ascii_lowercase();
    PRESETS.iter().find(|p| p.id == id)
}

pub(crate) fn preset_for(
    provider: LlmProvider,
    api_base: Option<&str>,
) -> Option<&'static LlmPreset> {
    let default_base = match provider {
        LlmProvider::Gemini => Some("https://generativelanguage.googleapis.com/v1beta"),
        LlmProvider::OpenAi => Some(DEFAULT_OPENAI_API_BASE),
        LlmProvider::Anthropic => Some("https://api.anthropic.com/v1"),
    };
    let normalized = api_base
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw| normalize_api_base(provider, raw))
        .and_then(|base| {
            let trimmed = base.trim_end_matches('/');
            if default_base.is_some_and(|d| d.eq_ignore_ascii_case(trimmed)) {
                None
            } else {
                Some(trimmed.to_string())
            }
        });
    PRESETS.iter().find(|p| {
        if p.provider != provider.as_str() {
            return false;
        }
        match (p.api_base, normalized.as_deref()) {
            (None, None) => true,
            (Some(base), Some(norm)) => normalize_api_base(provider, base)
                .trim_end_matches('/')
                .eq_ignore_ascii_case(norm),
            _ => false,
        }
    })
}

pub(crate) fn preset_available(preset: &LlmPreset) -> bool {
    if !preset.requires_key {
        return true;
    }
    let Some(hint) = preset.env_hint else {
        return false;
    };
    if std::env::var(hint)
        .ok()
        .is_some_and(|v| !v.trim().is_empty())
    {
        return true;
    }
    let provider = LlmProvider::parse(preset.provider).ok();
    provider
        .map(|prov| env_key_for_base(prov, preset.api_base.or(Some(""))).is_some())
        .unwrap_or(false)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct ModelInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub context_tokens: Option<u64>,
}

fn provider_default_base(provider: LlmProvider) -> &'static str {
    match provider {
        LlmProvider::Gemini => "https://generativelanguage.googleapis.com/v1beta",
        LlmProvider::OpenAi => DEFAULT_OPENAI_API_BASE,
        LlmProvider::Anthropic => "https://api.anthropic.com/v1",
    }
}

pub(crate) fn model_list_url(provider: LlmProvider, api_base: Option<&str>) -> String {
    let raw = api_base
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| provider_default_base(provider));
    let base = normalize_api_base(provider, raw);
    let trimmed = base.trim_end_matches('/');
    match provider {
        LlmProvider::OpenAi => {
            let host = api_base_host(trimmed).to_ascii_lowercase();
            if host == "opencode.ai" {
                // Chat base is `.../openai/v1`; the model catalog is served at
                // `<gateway-root>/v1/models` (Go: /inference/go/v1/models).
                if let Some(prefix) = trimmed.strip_suffix("/openai/v1") {
                    return format!("{prefix}/v1/models");
                }
            }
            format!("{trimmed}/models")
        }
        _ => format!("{trimmed}/models"),
    }
}

/// Fetches available models for a provider/endpoint. `api_key` is a transient
/// session key (or None to use the standard env var); it is never echoed back.
pub(crate) fn list_models(
    provider: LlmProvider,
    api_base: Option<&str>,
    api_key: Option<&str>,
    allow_custom_auth_host: bool,
) -> Result<Vec<ModelInfo>, String> {
    let raw_base = api_base
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| provider_default_base(provider));
    let normalized = normalize_api_base(provider, raw_base);
    let host = api_base_host(&normalized).to_ascii_lowercase();
    let loopback = is_loopback_host(&host);
    let input_key = api_key
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    // Local loopback endpoints are keyless by default: never forward an
    // ambient cloud credential (e.g. OPENAI_API_KEY) to a local server unless
    // the caller explicitly supplied a session key.
    let key = if provider == LlmProvider::OpenAi && loopback {
        input_key.unwrap_or_default()
    } else {
        input_key
            .or_else(|| env_key_for_base(provider, Some(&normalized)))
            .unwrap_or_default()
    };
    let keyless_ok = provider == LlmProvider::OpenAi && (loopback || host == "openrouter.ai");
    if key.trim().is_empty() && !keyless_ok {
        return Err(format!(
            "no API key for provider `{}`: enter a Session API Key or set `{}` / `ONYX_API_KEY`",
            provider.as_str(),
            key_env_hint(provider, Some(&normalized))
        ));
    }
    let base = validate_api_base(
        provider,
        &normalized,
        !key.trim().is_empty(),
        allow_custom_auth_host,
    )?;
    let url = model_list_url(provider, Some(&base));
    let http = ureq::AgentBuilder::new()
        .timeout_connect(MODEL_LIST_CONNECT_TIMEOUT)
        .timeout_read(MODEL_LIST_READ_TIMEOUT)
        .build();
    let mut req = http.get(&url).set(
        "User-Agent",
        &format!("openonyx/{}", env!("CARGO_PKG_VERSION")),
    );
    match provider {
        LlmProvider::Gemini => {
            if !key.trim().is_empty() {
                req = req.set("x-goog-api-key", &key);
            }
        }
        LlmProvider::Anthropic => {
            if !key.trim().is_empty() {
                req = req.set("x-api-key", &key);
            }
            req = req.set("anthropic-version", "2023-06-01");
        }
        LlmProvider::OpenAi => {
            if !key.trim().is_empty() {
                req = req.set("Authorization", &format!("Bearer {key}"));
            }
            if host == "opencode.ai" {
                req = req.set(
                    "x-opencode-session",
                    &format!("ses_onyx_{}", std::process::id()),
                );
            }
        }
    }
    let resp = req.call().map_err(|err| match err {
        ureq::Error::Status(code, r) => {
            let body = r.into_string().unwrap_or_default();
            let raw: String = body.chars().take(300).collect();
            let snippet = if key.trim().is_empty() {
                raw
            } else {
                raw.replace(&key, "[redacted]")
            };
            format!("model list failed: HTTP {code}: {snippet}")
        }
        ureq::Error::Transport(t) => {
            format!("model list failed: {}", crate::openai::transport_detail(&t))
        }
    })?;
    let mut body = String::new();
    resp.into_reader()
        .take(MAX_MODEL_LIST_BYTES)
        .read_to_string(&mut body)
        .map_err(|e| format!("model list read failed: {e}"))?;
    let json: JsonValue =
        serde_json::from_str(&body).map_err(|e| format!("model list invalid JSON: {e}"))?;
    Ok(parse_model_list(provider, &json))
}

fn model_context(item: &JsonValue) -> Option<u64> {
    for key in ["context_length", "context_window", "inputTokenLimit"] {
        if let Some(n) = item.get(key).and_then(|v| v.as_u64()) {
            return Some(n);
        }
        if let Some(n) = item
            .get(key)
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
        {
            return Some(n);
        }
    }
    None
}

fn non_chat_model_type(item: &JsonValue) -> bool {
    let Some(kind) = item.get("type").and_then(|v| v.as_str()) else {
        return false;
    };
    matches!(
        kind.to_ascii_lowercase().as_str(),
        "image"
            | "video"
            | "embedding"
            | "embeddings"
            | "transcription"
            | "speech"
            | "audio"
            | "rerank"
            | "decisions"
    )
}

fn parse_model_list(provider: LlmProvider, json: &JsonValue) -> Vec<ModelInfo> {
    let mut out: Vec<ModelInfo> = Vec::new();
    let items = match provider {
        LlmProvider::Gemini => json.get("models").and_then(|v| v.as_array()),
        _ => json
            .get("data")
            .and_then(|v| v.as_array())
            .or_else(|| json.as_array()),
    };
    if let Some(items) = items {
        for item in items {
            if non_chat_model_type(item) {
                continue;
            }
            if provider == LlmProvider::Gemini {
                if let Some(methods) = item
                    .get("supportedGenerationMethods")
                    .and_then(|v| v.as_array())
                {
                    let supports_chat = methods
                        .iter()
                        .filter_map(|m| m.as_str())
                        .any(|m| m.eq_ignore_ascii_case("generateContent"));
                    if !supports_chat {
                        continue;
                    }
                }
            }
            let raw_id = item
                .get("id")
                .and_then(|v| v.as_str())
                .or_else(|| item.get("name").and_then(|v| v.as_str()));
            let Some(raw_id) = raw_id else { continue };
            let id = if provider == LlmProvider::Gemini {
                raw_id.strip_prefix("models/").unwrap_or(raw_id).to_string()
            } else {
                raw_id.to_string()
            };
            let display_name = item
                .get("displayName")
                .and_then(|v| v.as_str())
                .or_else(|| item.get("display_name").and_then(|v| v.as_str()));
            // Gemini's `name` is the resource path (`models/...`), while its
            // human label is `displayName`; OpenAI-compatible catalogs use
            // `name` as an optional display label.
            let name = if provider == LlmProvider::Gemini {
                display_name.unwrap_or(&id).to_string()
            } else {
                item.get("name")
                    .and_then(|v| v.as_str())
                    .or(display_name)
                    .map(str::to_string)
                    .unwrap_or_else(|| id.clone())
            };
            out.push(ModelInfo {
                id,
                name,
                context_tokens: model_context(item),
            });
        }
    }
    out.sort_by(|a, b| a.id.to_ascii_lowercase().cmp(&b.id.to_ascii_lowercase()));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_cover_known_providers_and_registry_links() {
        let ids: Vec<&str> = presets().iter().map(|p| p.id).collect();
        assert!(ids.contains(&"gemini"));
        assert!(ids.contains(&"openrouter"));
        assert!(ids.contains(&"opencode-go"));
        assert_eq!(
            preset_for(LlmProvider::OpenAi, Some("https://openrouter.ai/api/v1")).map(|p| p.id),
            Some("openrouter")
        );
        assert_eq!(
            preset_for(
                LlmProvider::OpenAi,
                Some("https://opencode.ai/inference/go/openai/v1")
            )
            .map(|p| p.id),
            Some("opencode-go")
        );
    }

    #[test]
    fn model_list_urls_match_openai_openrouter_opencode_and_native_providers() {
        assert_eq!(
            model_list_url(LlmProvider::OpenAi, Some("https://openrouter.ai/api/v1")),
            "https://openrouter.ai/api/v1/models"
        );
        assert_eq!(
            model_list_url(
                LlmProvider::OpenAi,
                Some("https://opencode.ai/inference/go/openai/v1")
            ),
            "https://opencode.ai/inference/go/v1/models"
        );
        assert_eq!(
            model_list_url(
                LlmProvider::OpenAi,
                Some("https://opencode.ai/inference/go")
            ),
            "https://opencode.ai/inference/go/v1/models"
        );
        assert_eq!(
            model_list_url(LlmProvider::OpenAi, None),
            "https://api.openai.com/v1/models"
        );
        assert_eq!(
            model_list_url(LlmProvider::Gemini, None),
            "https://generativelanguage.googleapis.com/v1beta/models"
        );
        assert_eq!(
            model_list_url(LlmProvider::Anthropic, None),
            "https://api.anthropic.com/v1/models"
        );
    }

    #[test]
    fn lists_models_from_a_local_openai_compatible_endpoint() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            assert!(req.starts_with("GET /v1/models "), "{req}");
            assert!(!req.to_ascii_lowercase().contains("authorization"), "{req}");
            let body = r#"{"data":[{"id":"qwen2.5-coder:14b"},{"id":"llama3:8b"}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });
        let models = list_models(
            LlmProvider::OpenAi,
            Some(&format!("http://{addr}/v1")),
            None,
            false,
        )
        .unwrap();
        assert_eq!(
            models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["llama3:8b", "qwen2.5-coder:14b"]
        );
        server.join().unwrap();
    }

    #[test]
    fn parses_openai_openrouter_opencode_and_gemini_model_payloads() {
        let openai = serde_json::json!({
            "data": [
                {"id": "gpt-4o", "name": "GPT-4o", "context_length": 128000},
                {"id": "gpt-4o-mini"}
            ]
        });
        let models = parse_model_list(LlmProvider::OpenAi, &openai);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gpt-4o");
        assert_eq!(models[0].context_tokens, Some(128000));

        // OpenCode gateway lists non-chat assets too; filter them out.
        let opencode = serde_json::json!({
            "data": [
                {"id": "kimi-k3", "name": "Kimi K3"},
                {"id": "gpt-image-2.5", "type": "image"},
                {"id": "text-embedding-3-small", "type": "embedding"}
            ]
        });
        let models = parse_model_list(LlmProvider::OpenAi, &opencode);
        assert_eq!(
            models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["kimi-k3"]
        );

        let gemini = serde_json::json!({
            "models": [
                {
                    "name": "models/gemini-2.5-pro",
                    "displayName": "Gemini 2.5 Pro",
                    "inputTokenLimit": 1048576,
                    "supportedGenerationMethods": ["generateContent", "countTokens"]
                },
                {
                    "name": "models/text-embedding-004",
                    "displayName": "Text Embedding 004",
                    "supportedGenerationMethods": ["embedContent"]
                }
            ]
        });
        let models = parse_model_list(LlmProvider::Gemini, &gemini);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "gemini-2.5-pro");
        assert_eq!(models[0].name, "Gemini 2.5 Pro");
        assert_eq!(models[0].context_tokens, Some(1048576));
    }
}

//! Per-turn meter ingress payload (proposal1 D-4).
//!
//! The adapter measures wall time and receives provider usage; it delivers both
//! as an `IngressEvent::Raw` with source [`METER_SOURCE`]. The payload is a
//! deterministic ASCII `key=value;...` string so it round-trips through the
//! transcript (`ONYXTR2`) and replay applies the same updates to the graph.

use onyx_core::{ConceptId, IngressEvent, OnyxEvent};

/// `IngressEvent::Raw::source` for per-turn meter reports.
pub const METER_SOURCE: &str = "agent.meter";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeterReport {
    pub agent: ConceptId,
    pub request: u64,
    pub elapsed_ms: u64,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub cost_micros: u64,
    pub cost_known: bool,
}

impl MeterReport {
    pub fn encode(&self) -> Vec<u8> {
        format!(
            "agent={};request={};elapsed_ms={};input={};cached={};output={};cost_micros={};cost_known={}",
            self.agent.0,
            self.request,
            self.elapsed_ms,
            self.input_tokens,
            self.cached_input_tokens,
            self.output_tokens,
            self.cost_micros,
            if self.cost_known { 1 } else { 0 }
        )
        .into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(bytes).ok()?;
        let mut agent = None;
        let mut request = None;
        let mut elapsed_ms = 0u64;
        let mut input_tokens = 0u64;
        let mut cached_input_tokens = 0u64;
        let mut output_tokens = 0u64;
        let mut cost_micros = 0u64;
        let mut cost_known = true;
        for part in text.split(';') {
            let (key, value) = part.split_once('=')?;
            match key {
                "agent" => agent = value.parse::<u64>().ok().map(ConceptId),
                "request" => request = value.parse::<u64>().ok(),
                "elapsed_ms" => elapsed_ms = value.parse().ok()?,
                "input" => input_tokens = value.parse().ok()?,
                "cached" => cached_input_tokens = value.parse().ok()?,
                "output" => output_tokens = value.parse().ok()?,
                "cost_micros" => cost_micros = value.parse().ok()?,
                "cost_known" => {
                    cost_known = match value {
                        "1" => true,
                        "0" => false,
                        _ => return None,
                    }
                }
                _ => return None,
            }
        }
        Some(Self {
            agent: agent?,
            request: request?,
            elapsed_ms,
            input_tokens,
            cached_input_tokens,
            output_tokens,
            cost_micros,
            cost_known,
        })
    }

    pub fn to_event(&self) -> OnyxEvent {
        OnyxEvent::Ingress(IngressEvent::Raw {
            source: METER_SOURCE.to_string(),
            bytes: self.encode(),
        })
    }
}

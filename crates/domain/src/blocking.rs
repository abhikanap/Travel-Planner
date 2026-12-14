//! Structured blocking reasons (integrator, after W04a + W04b).
//!
//! `build_schedule` returns `Err(String)`. A failure that has a machine-readable cause is
//! encoded as `"<message> [<reason_code>: <ref_id>, ...]"` so the planner can recover the
//! reason code and the items that cause it (in cause order) and surface them as
//! `PlanOutcome.blocking` and as warnings. Plain failure strings never decode.
//!
//! Used by `transit` (`departure_buffer_missed`) and `access` (`accessible_leg_unavailable`).

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocking {
    pub reason_code: String,
    pub ref_ids: Vec<String>,
    /// Human explanation, including the arithmetic where there is any.
    pub message: String,
}

impl Blocking {
    /// Encode into a schedule failure string: `"<message> [<code>: a, b, c]"`.
    pub fn encode(&self) -> String {
        format!(
            "{} [{}: {}]",
            self.message,
            self.reason_code,
            self.ref_ids.join(", ")
        )
    }

    /// Decode a failure produced by [`Blocking::encode`]; `None` for plain reasons.
    pub fn decode(s: &str) -> Option<Blocking> {
        let s = s.trim_end();
        let body = s.strip_suffix(']')?;
        let open = body.rfind(" [")?;
        let (message, tail) = (&body[..open], &body[open + 2..]);
        let (code, refs) = tail.split_once(": ")?;
        if code.is_empty() || !code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
            return None;
        }
        Some(Blocking {
            reason_code: code.to_string(),
            ref_ids: refs.split(", ").map(str::to_string).collect(),
            message: message.to_string(),
        })
    }
}

impl fmt::Display for Blocking {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.encode())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_plain_reasons() {
        let b = Blocking {
            reason_code: "accessible_leg_unavailable".into(),
            ref_ids: vec!["rt-a".into(), "pl-b".into()],
            message: "x [y]: z".into(),
        };
        assert_eq!(Blocking::decode(&b.to_string()), Some(b));
        assert_eq!(Blocking::decode("No vegetarian lunch can be reached"), None);
        assert_eq!(Blocking::decode("Gallery [closed]"), None);
    }
}

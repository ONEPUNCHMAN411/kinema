//! The story layer: an ordered list of beats, each with one claim and the proof that shows it.
//!
//! A beat is a unit of meaning, not a unit of animation. It says what the viewer should
//! come to believe (`claim`), and names the visible evidence that makes them believe it
//! (`proof`). A beat with no proof is decoration, and the `STORY-PROOF` check says so.
//!
//! The story is optional. A document without one serialises exactly as it did before, so
//! existing documents and their golden hashes do not change.

use serde::{Deserialize, Serialize};

/// Where a beat sits in the arc. Beats must run hook, problem or action, proof, cta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Hook,
    Problem,
    Action,
    Proof,
    Cta,
}

impl Role {
    /// Position in the arc, used to check that roles never run backwards.
    pub fn rank(self) -> u8 {
        match self {
            Role::Hook => 0,
            Role::Problem => 1,
            Role::Action => 2,
            Role::Proof => 3,
            Role::Cta => 4,
        }
    }
}

/// What kind of evidence a beat shows. `None` means the beat proves nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProofKind {
    /// A real product output is on screen: a rendered frame, a file, a real run.
    Artifact,
    /// An input visibly causes an output, for example a line of code that makes an object appear.
    CauseEffect,
    /// A measured figure is shown, and it has a source.
    Number,
    /// Two things are shown side by side so the difference can be seen.
    Comparison,
    /// No evidence. Allowed in the file so a draft can say so, but flagged by `STORY-PROOF`.
    #[default]
    None,
}

impl ProofKind {
    /// True for evidence that is the product itself rather than an abstract shape.
    pub fn is_real(self) -> bool {
        matches!(
            self,
            ProofKind::Artifact | ProofKind::CauseEffect | ProofKind::Number
        )
    }
}

/// The visible evidence for a beat's claim.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Proof {
    pub kind: ProofKind,
    /// What the viewer sees that proves the claim. Empty means no proof is named.
    #[serde(default)]
    pub what: String,
    /// Where the evidence comes from: a file, a run id, or a source for a number.
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// One beat of the story.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Beat {
    pub id: String,
    pub role: Role,
    /// One sentence: what the viewer should come to believe.
    #[serde(default)]
    pub claim: String,
    #[serde(default)]
    pub proof: Proof,
    /// Start time in seconds, on the main comp's timeline.
    pub start: f64,
    /// Length in seconds.
    pub duration: f64,
    /// The comp whose frames prove the beat, when there is one yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comp: Option<String>,
    /// The visual idea standing in for the claim, if any. Repeating one is an anti-pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metaphor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// The whole story: beats in the order they play.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Story {
    #[serde(default)]
    pub beats: Vec<Beat>,
}

impl Story {
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.beats.iter().position(|b| b.id == id)
    }

    /// Total runtime the beats cover: the end of the last beat, or zero when empty.
    pub fn runtime(&self) -> f64 {
        self.beats
            .iter()
            .map(|b| b.start + b.duration)
            .fold(0.0_f64, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_are_ranked_in_arc_order() {
        assert!(Role::Hook.rank() < Role::Problem.rank());
        assert!(Role::Proof.rank() < Role::Cta.rank());
    }

    #[test]
    fn a_missing_proof_parses_as_none() {
        let b: Beat = serde_json::from_value(serde_json::json!({
            "id": "b1", "role": "hook", "claim": "x", "start": 0.0, "duration": 2.0
        }))
        .unwrap();
        assert_eq!(b.proof.kind, ProofKind::None);
        assert!(b.proof.what.is_empty());
    }

    #[test]
    fn an_unknown_role_is_refused() {
        let r: Result<Beat, _> = serde_json::from_value(serde_json::json!({
            "id": "b1", "role": "outro", "start": 0.0, "duration": 2.0
        }));
        assert!(r.is_err());
    }
}

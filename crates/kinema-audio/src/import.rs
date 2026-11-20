//! Audio from real libraries: which licences the engine will take, and how one search result
//! becomes a candidate it is allowed to fetch.
//!
//! Why this module exists: `synth.rs` was the only voice the films had, and calibration round 1
//! rated 23 of 26 of its clips "AI-made" with not one "fine". The cause was the source, not the
//! mix, so the engine has to be able to use recorded sounds. This module is the policy half of
//! that: it maps a provider's licence string to an SPDX id, decides whether the engine may use
//! the item, and orders the results the same way every run.
//!
//! Policy (from the session 5 decision: bring your own key, any licence is fine for the user's
//! own films, but the licence is recorded per item):
//!
//! - [`Use::Accept`]: CC0 and CC BY. No conditions beyond credit.
//! - [`Use::AcceptShareAlike`]: CC BY-SA. Usable, but a film that adapts the audio may have to
//!   carry the same licence, so the record says so and `kin credits` shows it.
//! - [`Use::Refuse`]: everything else. ND is refused because a film trims, stretches and
//!   re-times its cues, which is a derivative; NC is refused because the film may be published.
//!
//! Nothing here makes a request. The caller fetches, decodes and pins; this module says what
//! may be fetched and what the pinned record has to say about it.

use serde_json::{json, Value};

/// Openverse allows this many anonymous requests per minute and per day.
pub const ANON_PER_MINUTE: u32 = 20;
pub const ANON_PER_DAY: u32 = 200;

/// Keys that raise the anonymous limits. Neither is needed: the anonymous path works today.
pub const OPTIONAL_KEYS: [(&str, &str); 2] = [
    (
        "FREESOUND_TOKEN",
        "freesound.org/apiv2: a token raises the search limit to 60/min",
    ),
    (
        "JAMENDO_CLIENT_ID",
        "developer.jamendo.com: a client id raises the track limit",
    ),
];

/// What the engine may do with an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Accept,
    AcceptShareAlike,
    Refuse,
}

impl Use {
    pub fn name(self) -> &'static str {
        match self {
            Use::Accept => "accept",
            Use::AcceptShareAlike => "accept-share-alike",
            Use::Refuse => "refuse",
        }
    }

    pub fn accepted(self) -> bool {
        !matches!(self, Use::Refuse)
    }
}

/// One library item, as a candidate for a cue.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// The provider's own id, not a Kinema asset id.
    pub id: String,
    pub title: String,
    pub creator: String,
    /// The provider behind the item: `jamendo`, `freesound`, `wikimedia_audio`.
    pub source: String,
    /// SPDX id, or `unknown` when the provider's licence string is not one this build maps.
    pub spdx: String,
    /// The provider's own licence string, kept verbatim.
    pub licence: String,
    pub licence_url: String,
    pub landing_url: String,
    /// The audio file itself.
    pub url: String,
    pub duration_ms: Option<f64>,
    pub filesize: Option<u64>,
    /// The credit line the licence requires, as the provider writes it.
    pub attribution: String,
    pub usage: Use,
    /// Why an item was refused, in the words `kin assets doctor` uses.
    pub refused_because: Option<&'static str>,
}

impl Candidate {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "title": self.title,
            "creator": self.creator,
            "source": self.source,
            "spdx": self.spdx,
            "licence": self.licence,
            "licence_url": self.licence_url,
            "landing_url": self.landing_url,
            "url": self.url,
            "duration_s": self.duration_ms.map(|ms| (ms / 1000.0 * 1000.0).round() / 1000.0),
            "filesize": self.filesize,
            "attribution": self.attribution,
            "usage": self.usage.name(),
            "accepted": self.usage.accepted(),
            "refused_because": self.refused_because,
        })
    }

    /// The query a provider needs to hand this item back later.
    pub fn key(&self) -> String {
        format!("{}:{}", self.source, self.id)
    }
}

/// Why an ND or NC item is refused, in one line each.
const WHY_NO_DERIVATIVES: &str =
    "no-derivatives: a film trims, stretches and re-times its cues, which the licence forbids";
const WHY_NON_COMMERCIAL: &str = "non-commercial: a published film is commercial use";
const WHY_UNKNOWN: &str =
    "unknown licence: this build maps only cc0, by and by-sa, and it does not guess";
const WHY_NO_FILE: &str = "the result has no audio file url";

/// The SPDX id for a provider licence slug and version, or `None` when it is not mapped.
///
/// Accepts the Openverse slugs (`cc0`, `by`, `by-sa`, `by-nd`, `by-nc-sa`, ...) with or without a
/// version, and returns the versioned id the asset record uses (`CC-BY-4.0`, `CC0-1.0`, ...).
pub fn spdx_for(slug: &str, version: &str) -> Option<String> {
    let slug = slug.trim().to_ascii_lowercase();
    let version = version.trim();
    if slug.is_empty() {
        return None;
    }
    if slug == "cc0" || slug == "cc-zero" {
        return Some("CC0-1.0".to_string());
    }
    let parts: Vec<&str> = slug.split('-').collect();
    let mut kind = String::from("CC");
    for part in &parts {
        match *part {
            "by" => kind.push_str("-BY"),
            "sa" => kind.push_str("-SA"),
            "nc" => kind.push_str("-NC"),
            "nd" => kind.push_str("-ND"),
            _ => return None,
        }
    }
    if kind == "CC" {
        return None;
    }
    let version = if version.is_empty() { "4.0" } else { version };
    Some(format!("{kind}-{version}"))
}

/// May the engine use a licence with this SPDX id?
///
/// The decision is on the SPDX string, not on the provider's slug, so a hand-added asset goes
/// through the same rule as a fetched one.
pub fn policy(spdx: &str) -> Use {
    let id = spdx.trim().to_ascii_uppercase();
    if id == "CC0-1.0" || id == "CC-ZERO" {
        return Use::Accept;
    }
    if id == "CC-BY-4.0" || id == "CC-BY-3.0" {
        return Use::Accept;
    }
    if id == "CC-BY-SA-4.0" || id == "CC-BY-SA-3.0" {
        return Use::AcceptShareAlike;
    }
    Use::Refuse
}

/// The reason a refused licence is refused, matching [`policy`].
pub fn refusal_reason(spdx: &str) -> &'static str {
    let id = spdx.trim().to_ascii_uppercase();
    if id.contains("-ND") {
        WHY_NO_DERIVATIVES
    } else if id.contains("-NC") {
        WHY_NON_COMMERCIAL
    } else {
        WHY_UNKNOWN
    }
}

/// The Openverse audio search URL for a query. `limit` is clamped to 1..=20, the page size the
/// API accepts.
pub fn search_url(query: &str, limit: u32) -> String {
    let limit = limit.clamp(1, 20);
    format!(
        "https://api.openverse.org/v1/audio/?q={}&license_type=commercial&page_size={limit}",
        percent_encode(query)
    )
}

/// Percent-encode a query, keeping only unreserved characters. Written here rather than pulled
/// in as a dependency: a search query is the only thing this build ever encodes.
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Read one Openverse `/v1/audio/` response into candidates, keeping refused items with their
/// reason so the caller can report them instead of silently dropping them.
///
/// Order is fixed: accepted first, then refused, each group by source and then id. Relevance
/// order is deliberately not kept, because the provider's scoring can change between runs and a
/// film bake has to be able to say why it chose one file.
pub fn candidates(response: &Value) -> Vec<Candidate> {
    let Some(results) = response.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<Candidate> = results
        .iter()
        .map(|item| {
            let url = item.get("url").and_then(Value::as_str).unwrap_or("");
            // Either a provider response (`license`) or a list this module already printed
            // (`licence` and `spdx`): `kin assets audio search` writes the second, and `pull`
            // reads it back, so the mapping has to survive its own round trip.
            let licence = item
                .get("licence")
                .or_else(|| item.get("license"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let version = item
                .get("license_version")
                .and_then(Value::as_str)
                .unwrap_or("");
            let spdx = item
                .get("spdx")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && *s != "unknown")
                .map(str::to_string)
                .or_else(|| spdx_for(&licence, version))
                .unwrap_or_else(|| "unknown".to_string());
            let mut usage = policy(&spdx);
            let mut refused = None;
            if url.trim().is_empty() {
                usage = Use::Refuse;
                refused = Some(WHY_NO_FILE);
            } else if !usage.accepted() {
                refused = Some(refusal_reason(&spdx));
            }
            Candidate {
                id: item
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                title: item
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                creator: item
                    .get("creator")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                source: item
                    .get("source")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                spdx,
                licence,
                // Both spellings: the provider's response and the list this module printed.
                licence_url: item
                    .get("licence_url")
                    .or_else(|| item.get("license_url"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                landing_url: item
                    .get("landing_url")
                    .or_else(|| item.get("foreign_landing_url"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                url: url.to_string(),
                duration_ms: item.get("duration").and_then(Value::as_f64).or_else(|| {
                    item.get("duration_s")
                        .and_then(Value::as_f64)
                        .map(|s| s * 1000.0)
                }),
                filesize: item.get("filesize").and_then(Value::as_u64),
                attribution: item
                    .get("attribution")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                usage,
                refused_because: refused,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.usage
            .accepted()
            .cmp(&a.usage.accepted())
            .then_with(|| a.source.cmp(&b.source))
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// The pinned record of one fetched item: what it is, where it came from, what it measures and
/// the digest of the bytes on disk. The film bake reads this record and the file, never the
/// network.
pub fn pin(seed: &Candidate, wav: &crate::Wav, digest: &str) -> Value {
    json!({
        "id": seed.key(),
        "title": seed.title,
        "creator": seed.creator,
        "source": seed.source,
        "spdx": seed.spdx,
        "licence": seed.licence,
        "licence_url": seed.licence_url,
        "landing_url": seed.landing_url,
        "attribution": seed.attribution,
        "usage": seed.usage.name(),
        "share_alike": seed.usage == Use::AcceptShareAlike,
        "sha256": digest,
        "sample_rate": wav.sample_rate,
        "channels": wav.channels,
        "duration_s": (wav.duration() * 1000.0).round() / 1000.0,
    })
}

// ---------------------------------------------------------------------------------------------
// Making a fetched file usable

/// The extension a provider's url ends with, when it is one this build can decode.
pub fn extension_of(url: &str) -> Option<&'static str> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let ext = path.rsplit('.').next()?.to_ascii_lowercase();
    match ext.as_str() {
        "wav" => Some("wav"),
        "mp3" => Some("mp3"),
        "ogg" | "oga" => Some("ogg"),
        "flac" => Some("flac"),
        "m4a" | "aac" => Some("m4a"),
        _ => None,
    }
}

/// Resample to `to_rate`, keeping the channel count.
///
/// A 48-tap windowed sinc, normalised per output sample, so a pin is the same bytes on every
/// machine and no library resampler has to be trusted. The cutoff is the lower of the two rates
/// times 0.94, which is enough to keep a resampled tick from aliasing without dulling it.
///
/// This is here rather than in `mix.rs` on purpose: the mix refuses to resample silently, and the
/// ingest path is the one place where a rate change is expected and recorded.
pub fn to_rate(wav: &crate::Wav, to_rate: u32) -> crate::Wav {
    let ch = wav.channels.max(1) as usize;
    let frames = wav.frames();
    if wav.sample_rate == 0 || to_rate == 0 || wav.sample_rate == to_rate || frames == 0 {
        return wav.clone();
    }
    const TAPS: i64 = 24;
    let step = wav.sample_rate as f64 / to_rate as f64;
    let out_frames = (frames as f64 / step).floor().max(1.0) as usize;
    let cutoff = (to_rate as f64 / wav.sample_rate as f64).min(1.0) * 0.94;
    let mut samples = Vec::with_capacity(out_frames * ch);
    for i in 0..out_frames {
        let pos = i as f64 * step;
        let centre = pos.floor() as i64;
        let mut acc = vec![0.0f64; ch];
        let mut total_w = 0.0f64;
        for k in -TAPS..=TAPS {
            let idx = centre + k;
            if idx < 0 || idx as usize >= frames {
                continue;
            }
            let x = (pos - idx as f64) * cutoff;
            let sinc = if x.abs() < 1e-9 {
                1.0
            } else {
                (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
            };
            let window = 0.5 + 0.5 * (std::f64::consts::PI * k as f64 / (TAPS as f64 + 1.0)).cos();
            let w = sinc * cutoff * window;
            total_w += w;
            let base = idx as usize * ch;
            for (slot, sample) in acc.iter_mut().zip(&wav.samples[base..base + ch]) {
                *slot += *sample as f64 * w;
            }
        }
        if total_w.abs() > 1e-9 {
            for slot in acc.iter_mut() {
                *slot /= total_w;
            }
        }
        samples.extend(acc.iter().map(|v| v.clamp(-1.0, 1.0) as f32));
    }
    crate::Wav {
        sample_rate: to_rate,
        channels: ch as u16,
        bits: 32,
        format: crate::SampleFormat::Float,
        samples,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, licence: &str, url: &str) -> Value {
        json!({
            "id": id,
            "title": format!("sound {id}"),
            "creator": "someone",
            "source": "freesound",
            "license": licence,
            "license_version": "4.0",
            "license_url": "https://creativecommons.org/licenses/by/4.0/",
            "foreign_landing_url": "https://example.invalid/item",
            "url": url,
            "duration": 1500,
            "filesize": 24000,
            "attribution": format!("\"sound {id}\" by someone"),
        })
    }

    #[test]
    fn cc0_and_by_are_accepted_and_by_sa_is_accepted_with_a_warning() {
        assert_eq!(policy("CC0-1.0"), Use::Accept);
        assert_eq!(policy("CC-BY-4.0"), Use::Accept);
        assert_eq!(policy("CC-BY-SA-4.0"), Use::AcceptShareAlike);
        assert!(Use::AcceptShareAlike.accepted());
    }

    #[test]
    fn nd_and_nc_are_refused_for_stated_reasons() {
        assert_eq!(policy("CC-BY-ND-4.0"), Use::Refuse);
        assert_eq!(policy("CC-BY-NC-4.0"), Use::Refuse);
        assert_eq!(policy("CC-BY-NC-SA-4.0"), Use::Refuse);
        assert!(refusal_reason("CC-BY-ND-4.0").contains("no-derivatives"));
        assert!(refusal_reason("CC-BY-NC-4.0").contains("non-commercial"));
        assert!(refusal_reason("unknown").contains("does not guess"));
    }

    #[test]
    fn provider_slugs_map_to_the_versioned_spdx_ids_the_record_uses() {
        assert_eq!(spdx_for("cc0", "1.0").as_deref(), Some("CC0-1.0"));
        assert_eq!(spdx_for("by", "4.0").as_deref(), Some("CC-BY-4.0"));
        assert_eq!(spdx_for("by-sa", "3.0").as_deref(), Some("CC-BY-SA-3.0"));
        assert_eq!(spdx_for("by-nd", "4.0").as_deref(), Some("CC-BY-ND-4.0"));
        assert_eq!(
            spdx_for("by-nc-sa", "4.0").as_deref(),
            Some("CC-BY-NC-SA-4.0")
        );
        // An unknown slug is not guessed at.
        assert_eq!(spdx_for("sampling+", "1.0"), None);
        assert_eq!(spdx_for("", ""), None);
    }

    #[test]
    fn a_search_asks_only_for_commercially_usable_audio() {
        let url = search_url("glass whoosh", 50);
        assert!(url.contains("q=glass+whoosh"), "{url}");
        assert!(url.contains("license_type=commercial"), "{url}");
        // The page size is clamped to what the API accepts.
        assert!(url.contains("page_size=20"), "{url}");
    }

    #[test]
    fn resampling_keeps_the_duration_and_the_pitch() {
        // A 440 Hz tone at 44.1 kHz, resampled to 48 kHz: still 440 Hz, still one second.
        let n = 44_100;
        let src = crate::Wav {
            sample_rate: 44_100,
            channels: 1,
            bits: 32,
            format: crate::SampleFormat::Float,
            samples: (0..n)
                .map(|i| (2.0 * std::f64::consts::PI * 440.0 * i as f64 / 44_100.0).sin() as f32)
                .collect(),
        };
        let out = to_rate(&src, 48_000);
        assert_eq!(out.sample_rate, 48_000);
        let seconds = out.duration();
        assert!((seconds - 1.0).abs() < 0.001, "{seconds}");
        // Count zero crossings: a resampler that changed the pitch would change this.
        let crossings = out
            .samples
            .windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count();
        assert!((crossings as f64 - 880.0).abs() <= 2.0, "{crossings}");
    }

    #[test]
    fn a_saved_candidate_list_round_trips_through_pull() {
        // What `kin assets audio search` prints, read back by `pull`: the SPDX id has to survive,
        // or every item comes back "unknown" and is refused.
        let response = json!({
            "results": [{
                "id": "530486",
                "title": "Metal Impact",
                "creator": "someone",
                "source": "freesound",
                "spdx": "CC0-1.0",
                "licence": "cc0",
                "licence_url": "https://creativecommons.org/publicdomain/zero/1.0/",
                "landing_url": "https://freesound.org/s/530486/",
                "url": "https://cdn.freesound.org/previews/530/530486_2532248-hq.mp3",
                "duration_s": 1.79,
                "attribution": "someone, CC0",
            }]
        });
        let found = candidates(&response);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].spdx, "CC0-1.0");
        assert_eq!(found[0].usage, Use::Accept);
        assert!(found[0].refused_because.is_none());
        assert_eq!(found[0].duration_ms, Some(1790.0));
        // The links that make a credit checkable survive the round trip too.
        assert_eq!(found[0].landing_url, "https://freesound.org/s/530486/");
        assert_eq!(
            found[0].licence_url,
            "https://creativecommons.org/publicdomain/zero/1.0/"
        );
        assert_eq!(found[0].key(), "freesound:530486");
    }

    #[test]
    fn the_extension_of_a_url_is_read_off_the_path_not_the_query() {
        assert_eq!(extension_of("https://x/a/Thing.mp3?sig=1"), Some("mp3"));
        assert_eq!(extension_of("https://x/a/thing.OGG"), Some("ogg"));
        assert_eq!(extension_of("https://x/a/thing"), None);
    }

    #[test]
    fn results_keep_refused_items_with_a_reason_and_sort_accepted_first() {
        let response = json!({ "results": [
            item("z9", "by-nd", "https://example.invalid/z9.mp3"),
            item("a1", "cc0", "https://example.invalid/a1.mp3"),
            item("m5", "by-sa", "https://example.invalid/m5.mp3"),
            item("n0", "by", ""),
        ]});
        let c = candidates(&response);
        assert_eq!(c.len(), 4);
        assert!(c[0].usage.accepted() && c[1].usage.accepted());
        // An accepted licence with no file url cannot be fetched, so it is refused as well.
        let no_file = c.iter().find(|x| x.id == "n0").unwrap();
        assert!(no_file
            .refused_because
            .unwrap()
            .contains("no audio file url"));
        // An ND item keeps its reason instead of disappearing.
        let nd = c.iter().find(|x| x.id == "z9").unwrap();
        assert_eq!(nd.usage, Use::Refuse);
        assert!(nd.refused_because.unwrap().contains("no-derivatives"));
        // Accepted first, then by source and id: the same response always gives this order.
        let order: Vec<&str> = c.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(order, vec!["a1", "m5", "n0", "z9"]);
    }

    #[test]
    fn an_unmapped_licence_is_kept_and_refused_rather_than_dropped() {
        let response = json!({ "results": [
            item("q1", "sampling+", "https://example.invalid/q1.mp3"),
        ]});
        let c = candidates(&response);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].spdx, "unknown");
        assert_eq!(c[0].usage, Use::Refuse);
        assert!(c[0].refused_because.unwrap().contains("does not guess"));
    }

    #[test]
    fn a_response_without_results_is_empty_not_an_error() {
        assert!(candidates(&json!({})).is_empty());
        assert!(candidates(&json!({ "results": [] })).is_empty());
    }

    #[test]
    fn the_pin_record_carries_the_licence_and_the_digest() {
        let response =
            json!({ "results": [item("a1", "by-sa", "https://example.invalid/a1.mp3")] });
        let c = candidates(&response);
        let wav = crate::Wav {
            sample_rate: 48_000,
            channels: 2,
            bits: 32,
            format: crate::SampleFormat::Float,
            samples: vec![0.0; 48_000 * 2],
        };
        let p = pin(&c[0], &wav, "abc123");
        assert_eq!(p["spdx"], "CC-BY-SA-4.0");
        assert_eq!(p["share_alike"], true);
        assert_eq!(p["sha256"], "abc123");
        assert_eq!(p["duration_s"], 1.0);
        assert_eq!(p["id"], "freesound:a1");
    }
}

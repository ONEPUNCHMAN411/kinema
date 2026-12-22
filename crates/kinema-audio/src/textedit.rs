//! Cutting a recording by its words: take out ums, long pauses or whole sentences, keep the best take,
//! or hand over an edited text and get the cut that says it.

use crate::speech::Word;
use serde_json::{json, Value};

/// A stretch of the recording that stays.
#[derive(Clone, Debug, PartialEq)]
pub struct Keep { pub from: f64, pub to: f64 }

#[derive(Clone, Debug)]
pub struct Rules {
    /// Pauses longer than this are shortened to it, seconds. 0 leaves pauses alone.
    pub pause: f64,
    /// Words that go wherever they stand.
    pub drop: Vec<String>,
    /// Of a sentence begun again, only the last try stays.
    pub retakes: bool,
    /// Air left around a cut, seconds.
    pub air: f64,
}
impl Default for Rules { fn default() -> Self { Rules { pause: 0.0, drop: vec![], retakes: false, air: 0.06 } } }
pub const UMS: [&str; 10] = ["um", "uh", "uhm", "umm", "erm", "er", "hmm", "mm", "mhm", "ah"];

fn plain(s: &str) -> String { s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() }

/// Where a text says the same as the recording. Gives for every word of the text the place in the recording.
/// Sentences may have been moved; words that were never said are listed.
pub fn follow(words: &[Word], text: &str) -> (Vec<usize>, Vec<String>) {
    let said: Vec<String> = words.iter().map(|w| plain(&w.text)).collect();
    let want: Vec<(String, String)> = text.split_whitespace().map(|w| (plain(w), w.to_string())).filter(|w| !w.0.is_empty()).collect();
    let mut used = vec![false; said.len()];
    let mut out = Vec::new();
    let mut missing = Vec::new();
    let mut i = 0;
    let mut last = 0usize;
    while i < want.len() {
        // The longest run that matches from here; of equal ones the next after the last cut.
        let mut best = (0usize, 0usize);
        for s in 0..said.len() { let mut n = 0; while i + n < want.len() && s + n < said.len() && !used[s + n] && said[s + n] == want[i + n].0 { n += 1; } let far = |s: usize| if s >= last { s - last } else { 100_000 + last - s }; if n > best.0 || (n == best.0 && n > 0 && far(s) < far(best.1)) { best = (n, s); } }
        if best.0 == 0 { missing.push(want[i].1.clone()); i += 1; continue; }
        for k in 0..best.0 { used[best.1 + k] = true; out.push(best.1 + k); }
        last = best.1 + best.0;
        i += best.0;
    }
    (out, missing)
}

/// Sentences that start again: if the first words come twice within a few seconds, the earlier try goes.
fn retakes(words: &[Word], order: &[usize]) -> Vec<bool> {
    let p: Vec<String> = order.iter().map(|i| plain(&words[*i].text)).collect();
    let mut gone = vec![false; p.len()];
    for a in 0..p.len() {
        if gone[a] || (a > 0 && !starts(words, order, a)) { continue; }
        for b in (a + 3..p.len().min(a + 60)).rev() {
            let n = (0..p.len() - b).take_while(|k| a + k < b && p[a + k] == p[b + k]).count();
            if n >= 3 && words[order[b]].from - words[order[a]].from < 25.0 { for g in &mut gone[a..b] { *g = true; } break; }
        }
    }
    gone
}
fn starts(words: &[Word], order: &[usize], k: usize) -> bool { let (a, b) = (&words[order[k - 1]], &words[order[k]]); a.text.ends_with(['.', '?', '!', ',', '-']) || b.from - a.to > 0.25 || order[k] != order[k - 1] + 1 }

/// What stays, in order. `order`: which words, as `follow` gives them, or all.
pub fn cut(words: &[Word], order: &[usize], r: &Rules, length: f64) -> (Vec<Keep>, Value) {
    let drop: Vec<String> = r.drop.iter().map(|w| plain(w)).collect();
    let again = if r.retakes { retakes(words, order) } else { vec![false; order.len()] };
    let (mut dropped, mut retaken) = (vec![], 0);
    let keep: Vec<usize> = order.iter().enumerate().filter(|(k, i)| { if again[*k] { retaken += 1; return false; } if drop.contains(&plain(&words[**i].text)) { dropped.push(words[**i].text.clone()); return false; } true }).map(|(_, i)| *i).collect();
    let mut out: Vec<Keep> = Vec::new();
    let mut before: Option<usize> = None;
    let mut shorter = 0.0;
    // How far a cut may reach into the silence next to a word.
    let room = |i: usize, left: bool| -> f64 { if left { let p = if i == 0 { 0.0 } else { words[i - 1].to }; ((words[i].from - p) * 0.5).max(0.0) } else { let n = words.get(i + 1).map_or(length, |w| w.from); ((n - words[i].to) * 0.5).max(0.0) } };
    for i in keep {
        let w = &words[i];
        let joined = before.is_some_and(|b| b + 1 == i);
        let gap = before.map_or(0.0, |b| w.from - words[b].to);
        if joined && (r.pause <= 0.0 || gap <= r.pause) { out.last_mut().expect("begun").to = w.to; } else {
            if joined { shorter += gap - r.pause; let half = r.pause / 2.0; out.last_mut().expect("begun").to += half; out.push(Keep { from: w.from - half, to: w.to }); } else {
                if let (Some(b), Some(o)) = (before, out.last_mut()) { o.to += room(b, false).min(r.air.max(if r.pause > 0.0 { r.pause / 2.0 } else { 0.18 })); }
                out.push(Keep { from: w.from - room(i, true).min(r.air.max(if before.is_none() { 0.15 } else { r.air })), to: w.to });
            }
        }
        before = Some(i);
    }
    if let (Some(b), Some(o)) = (before, out.last_mut()) { o.to += room(b, false).min(0.3); }
    for k in &mut out { k.from = k.from.max(0.0); k.to = k.to.min(length); }
    let left: f64 = out.iter().map(|k| k.to - k.from).sum();
    let r2 = |v: f64| (v * 100.0).round() / 100.0;
    let note = json!({"seconds_before": r2(length), "seconds": r2(left), "pieces": out.len(), "dropped": dropped, "words_of_retakes": retaken, "pauses_shortened_by_s": r2(shorter)});
    (out, note)
}

/// Put the pieces together with short crossfades, so no cut clicks.
pub fn join(x: &[Vec<f64>], keep: &[Keep], rate: f64) -> Vec<Vec<f64>> {
    let f = (0.008 * rate) as usize;
    x.iter().map(|c| {
        let mut out: Vec<f64> = Vec::new();
        for (n, k) in keep.iter().enumerate() {
            let (a, b) = (((k.from * rate).round() as usize).min(c.len()), ((k.to * rate).round() as usize).min(c.len()));
            // Pieces start a little early under the end of the one before, and the length stays as planned.
            let start = if n > 0 { a.saturating_sub(f) } else { a };
            let lap = (a - start).min(out.len());
            let base = out.len() - lap;
            for i in 0..lap { let t = (i as f64 + 0.5) / lap as f64 * std::f64::consts::FRAC_PI_2; out[base + i] = out[base + i] * t.cos() + c[a - lap + i] * t.sin(); }
            out.extend_from_slice(&c[a..b.max(a)]);
        }
        out
    }).collect()
}

/// Times of the words after the cut, for captions.
pub fn moved(words: &[Word], keep: &[Keep]) -> Vec<Word> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for k in keep { for w in words { let mid = (w.from + w.to) / 2.0; if mid >= k.from && mid <= k.to { out.push(Word { text: w.text.clone(), from: at + w.from.max(k.from) - k.from, to: at + w.to.min(k.to) - k.from, sure: w.sure }); } } at += k.to - k.from; }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn say(s: &str) -> Vec<Word> { let mut t = 0.5; s.split(' ').filter_map(|w| { if w == "_" { t += 1.5; return None; } let d = 0.1 + w.len() as f64 * 0.05; let o = Word { text: w.into(), from: t, to: t + d, sure: 1.0 }; t += d + 0.08; Some(o) }).collect() }
    fn text(w: &[Word], k: &[Keep]) -> String { moved(w, k).iter().map(|w| w.text.clone()).collect::<Vec<_>>().join(" ") }
    #[test]
    fn ums_pauses_and_false_starts_go() {
        let w = say("The river, um, the river was _ uh black. We went down. _ We went down to the shore.");
        let end = w.last().unwrap().to + 1.0;
        let all: Vec<usize> = (0..w.len()).collect();
        let (k, n) = cut(&w, &all, &Rules { drop: UMS.iter().map(|s| s.to_string()).collect(), ..Default::default() }, end);
        assert_eq!(text(&w, &k), "The river, the river was black. We went down. We went down to the shore.", "{n}");
        let (k, n) = cut(&w, &all, &Rules { pause: 0.4, retakes: true, drop: vec!["um".into(), "uh".into()], ..Default::default() }, end);
        assert_eq!(text(&w, &k), "The river, the river was black. We went down to the shore.", "{n}");
        // No pause is longer than asked.
        let m = moved(&w, &k);
        assert!(m.windows(2).all(|p| p[1].from - p[0].to < 0.43), "{m:?}");
        assert!(k.windows(2).all(|p| p[1].from >= p[0].to - 1e-9));
    }
    #[test]
    fn an_edited_text_becomes_a_cut() {
        let w = say("First we built the engine. Then we built the ship. Nobody believed it would fly.");
        let (o, miss) = follow(&w, "Nobody believed it would fly. First we built the ship, honestly.");
        assert_eq!(miss, vec!["honestly."]);
        let (k, _) = cut(&w, &o, &Rules::default(), 12.0);
        let t = text(&w, &k);
        assert!(t.starts_with("Nobody believed it would fly. First we built the"), "{t}");
        assert!(t.ends_with("ship."), "{t}");
    }
    #[test]
    fn joins_do_not_click() {
        let r = 48000.0;
        let x: Vec<f64> = (0..96000).map(|i| (i as f64 * 0.05).sin() * 0.5).collect();
        let y = join(&[x], &[Keep { from: 0.1, to: 0.5 }, Keep { from: 1.2, to: 1.7 }], r);
        assert!((y[0].len() as f64 - 0.9 * r).abs() < 2.0, "{}", y[0].len());
        let step = y[0].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
        assert!(step < 0.035, "{step}");
    }
}

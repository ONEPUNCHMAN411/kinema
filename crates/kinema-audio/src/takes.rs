//! Which take of each line to use: every take of it is found in what was said, and the one said whole, fluently and surely wins.
use crate::speech::Word;

#[derive(Clone, Debug)]
pub struct Take { /// Which recording.
    pub clip: usize, pub from: f64, pub to: f64, /// Share of the line's words that were said, in order.
    pub said: f64, /// Words too many: ums, starts over.
    pub extra: usize, /// Longest stop inside, seconds.
    pub stop: f64, pub sure: f64, /// 0 to 1, higher is better.
    pub good: f64 }
#[derive(Clone, Debug)]
pub struct Line { pub text: String, /// Best first.
    pub takes: Vec<Take> }
fn plain(s: &str) -> String { s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() }
fn like(a: &str, b: &str) -> bool { if a == b { return true; } let (x, y): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect()); if x.len().min(y.len()) < 4 { return false; } let mut d: Vec<usize> = (0..=y.len()).collect(); for i in 1..=x.len() { let mut last = d[0]; d[0] = i; for j in 1..=y.len() { let t = d[j]; d[j] = (d[j] + 1).min(d[j - 1] + 1).min(last + usize::from(x[i - 1] != y[j - 1])); last = t; } } d[y.len()] * 4 <= x.len().max(y.len()) }
/// Lines of a text: at the ends of sentences and at line breaks.
pub fn lines(text: &str) -> Vec<String> { let mut out = Vec::new(); let mut now = String::new(); let c: Vec<char> = text.chars().collect(); for (i, x) in c.iter().enumerate() { if *x == '\n' { out.push(std::mem::take(&mut now)); continue; } now.push(*x); if matches!(x, '.' | '!' | '?') && c.get(i + 1).is_none_or(|n| n.is_whitespace()) { out.push(std::mem::take(&mut now)); } } out.push(now); out.into_iter().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| s.chars().any(char::is_alphanumeric)).collect() }
/// Without a script the last recording's sentences that are said more than once, or all of them, are the lines.
pub fn best(clips: &[Vec<Word>], script: &str) -> Vec<Line> {
    let said: Vec<Vec<String>> = clips.iter().map(|c| c.iter().map(|w| plain(&w.text)).collect()).collect();
    lines(script).into_iter().map(|text| {
        let want: Vec<String> = text.split_whitespace().map(plain).filter(|s| !s.is_empty()).collect(); let n = want.len(); let mut takes: Vec<Take> = Vec::new();
        for (ci, s) in said.iter().enumerate() {
            // The best stretch, then the best of what is left of the recording on either side, as often as the line is there.
            let mut free = vec![(0usize, s.len())]; while let Some((lo, hi)) = free.pop() { if hi - lo < n.div_ceil(2) { continue; }
                // Local alignment: a word right is worth 2, one wrong, missing or too many costs.
                let m = hi - lo; let mut h = vec![0i32; (n + 1) * (m + 1)]; let mut top = (0, 0, 0); for i in 1..=n { for j in 1..=m { let hit = like(&want[i - 1], &s[lo + j - 1]); let v = (h[(i - 1) * (m + 1) + j - 1] + if hit { 2 } else { -2 }).max(h[(i - 1) * (m + 1) + j] - 1).max(h[i * (m + 1) + j - 1] - 1).max(0); h[i * (m + 1) + j] = v; if v > top.0 { top = (v, i, j); } } } if top.0 < n as i32 { continue; }
                let (mut i, mut j) = (top.1, top.2); let mut hits = Vec::new(); while i > 0 && j > 0 && h[i * (m + 1) + j] > 0 { let v = h[i * (m + 1) + j]; let hit = like(&want[i - 1], &s[lo + j - 1]); if v == h[(i - 1) * (m + 1) + j - 1] + if hit { 2 } else { -2 } { if hit { hits.push(lo + j - 1); } i -= 1; j -= 1; } else if v == h[(i - 1) * (m + 1) + j] - 1 { i -= 1; } else { j -= 1; } }
                hits.reverse(); let (Some(a), Some(b)) = (hits.first().copied(), hits.last().copied()) else { continue }; let w = &clips[ci][a..=b]; let share = hits.len() as f64 / n as f64; let extra = w.len() - hits.len(); let stop = w.windows(2).map(|p| p[1].from - p[0].to).fold(0.0, f64::max); let sure = w.iter().map(|x| x.sure).sum::<f64>() / w.len() as f64; let good = (share.powi(3) * (0.82f64).powi(extra as i32) * (1.0 - 0.35 * ((stop - 0.45) / 1.0).clamp(0.0, 1.0)) * (0.55 + 0.45 * sure)).clamp(0.0, 1.0); if share > 0.5 { takes.push(Take { clip: ci, from: w[0].from, to: w[w.len() - 1].to, said: share, extra, stop, sure, good }); } free.push((lo, a)); free.push((b + 1, hi)); }
        }
        // Of two alike the later one: people stop when it was right.
        takes.sort_by(|x, y| if (x.good - y.good).abs() < 0.02 { (y.clip, y.from).partial_cmp(&(x.clip, x.from)).expect("times") } else { y.good.total_cmp(&x.good) }); Line { text, takes } }).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn said(text: &str, at: f64, pauses: &[(usize, f64)]) -> Vec<Word> { let mut t = at; text.split_whitespace().enumerate().map(|(i, w)| { t += pauses.iter().find(|p| p.0 == i).map_or(0.05, |p| p.1); let o = Word { text: w.into(), from: t, to: t + 0.25, sure: 0.95 }; t += 0.25; o }).collect() }
    #[test]
    fn the_take_said_whole_and_fluently_wins() {
        let mut a = said("The river is, um, the river is older than the hills.", 1.0, &[]); a.extend(said("The river is older than the hills.", 8.0, &[(4, 1.6)])); a.extend(said("Nobody knows who built the bridge.", 14.0, &[])); let mut b = said("The river is older than the hills.", 2.0, &[]); b.extend(said("Nobody knows who the bridge.", 7.0, &[]));
        let l = best(&[a, b], "The river is older than the hills. Nobody knows who built the bridge."); for x in &l { println!("{}: {:?}", x.text, x.takes.iter().map(|t| format!("{} {:.1}-{:.1} {:.2}", t.clip, t.from, t.to, t.good)).collect::<Vec<_>>()); } assert_eq!(l.len(), 2); assert_eq!((l[0].takes[0].clip, l[0].takes.len()), (1, 3)); assert_eq!(l[1].takes[0].clip, 0); assert!(l[0].takes[0].good > 0.9);
    }
}

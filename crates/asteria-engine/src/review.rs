//! 選んだ文の見直し(「思考時間」の 2 回目、2026-12-02)。
//!
//! 1 回目で選んだ文の文節ごとに、先頭の語を辞書の同じ読みの別の表記に 1 か所だけ入れ替えた文を作り
//! (図る → 測る・計る・量る)、前の文に続く文としての自然さ(LLM)で今の文と比べる。1 回目の採点が
//! 見ていない候補を足すので、同じモデルでも外れを直せる。はっきり自然なときだけ入れ替える。

use asteria_dict::Dictionary;
use asteria_lm::rerank::{CancelToken, Scorer};

/// 文節ごとに試す別の表記の数。
const PER_SEGMENT: usize = 3;
/// 全体で試す文の数。
const MAX_TEXTS: usize = 12;

/// 入れ替えるのに要る差(自然対数)。評価で変えられる(ASTERIA_ENGINE_REVIEW_MARGIN)。
pub fn review_margin() -> f64 {
    std::env::var("ASTERIA_ENGINE_REVIEW_MARGIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0)
}

/// 見直しをするか。既定ではしない(ASTERIA_ENGINE_REVIEW=1 でする)。調整用では打ち間違い 202 → 206/241 で
/// 外れなしだったが、判定用では差し引き 0(直った 1・外れた 1)で、Space の待ちが中央値 +16 ms。思考時間の
/// 「じっくり」の段で使う(2026-12-02)。
pub fn review_enabled() -> bool {
    std::env::var("ASTERIA_ENGINE_REVIEW").as_deref() == Ok("1")
}

fn has_kanji(s: &str) -> bool {
    s.chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c) || c == '々')
}

/// 文節(読みの文字数, 表記)の並びと読みから、1 か所だけ入れ替えた文節の並びを作る。
pub fn segment_alternatives(
    dict: &Dictionary,
    reading: &str,
    segments: &[(usize, String)],
) -> Vec<Vec<(usize, String)>> {
    let chars: Vec<char> = reading.chars().collect();
    let mut out = Vec::new();
    let mut at = 0;
    for (i, (len, surface)) in segments.iter().enumerate() {
        let end = (at + len).min(chars.len());
        let seg_reading: String = chars[at..end].iter().collect();
        at = end;
        if seg_reading.is_empty() || !has_kanji(surface) {
            continue;
        }
        // 文節の先頭の語: 読みの前方一致のうち、今の表記がその語の表記で始まる、いちばん長いもの。
        let mut best: Option<(String, Vec<String>)> = None;
        for m in dict.prefix_search(&seg_reading) {
            let entries: Vec<String> = m.entries().map(|e| e.surface.into_owned()).collect();
            if let Some(current) = entries
                .iter()
                .filter(|e| surface.starts_with(e.as_str()) && has_kanji(e))
                .max_by_key(|e| e.chars().count())
            {
                best = Some((current.clone(), entries));
            }
        }
        let Some((current, entries)) = best else {
            continue;
        };
        let rest = &surface[current.len()..];
        let mut n = 0;
        for alt in entries {
            if n >= PER_SEGMENT {
                break;
            }
            // 送りがなが同じものだけ(譲る → 譲 のように語の終わりのかなを落とさない)。
            if alt == current || !has_kanji(&alt) || kana_tail(&alt) != kana_tail(&current) {
                continue;
            }
            let mut segs = segments.to_vec();
            segs[i].1 = format!("{alt}{rest}");
            out.push(segs);
            n += 1;
        }
    }
    out.truncate(MAX_TEXTS);
    out
}

/// 今の文 `current`(文節の並び)より、1 か所入れ替えた文がはっきり自然なら、その文節の並びを返す。
pub fn review(
    dict: &Dictionary,
    scorer: &mut dyn Scorer,
    reading: &str,
    current: &[(usize, String)],
    left_context: &str,
    cancel: &CancelToken,
) -> Option<Vec<(usize, String)>> {
    let alts = segment_alternatives(dict, reading, current);
    if alts.is_empty() || cancel.is_cancelled() {
        return None;
    }
    let join =
        |segs: &[(usize, String)]| -> String { segs.iter().map(|(_, s)| s.as_str()).collect() };
    let mut texts = vec![join(current)];
    texts.extend(alts.iter().map(|s| join(s)));
    // 1 回目と同じ採点(変換用の AI と LLM の和)で比べる。LLM だけで比べると、前の文がない短い文で
    // 早く → 速く、厚い本 → 熱い本 のように正しい表記まで入れ替えた(2026-12-02)。
    let request = asteria_lm::rerank::RerankRequest {
        left_context: left_context.to_owned(),
        reading: reading.to_owned(),
        candidates: texts.clone(),
    };
    let lp = scorer.score(&request, cancel)?;
    if lp.len() != texts.len() {
        return None;
    }
    let base = f64::from(lp[0]);
    let margin = review_margin();
    let mut best: Option<(f64, usize)> = None;
    for (i, &s) in lp.iter().enumerate().skip(1) {
        let s = f64::from(s);
        if s - base > margin && best.map_or(true, |(b, _)| s > b) {
            best = Some((s, i));
        }
    }
    if std::env::var_os("ASTERIA_ENGINE_TYPO_DEBUG").is_some() {
        eprintln!(
            "[review] base={base:.2} {} alts={} best={}",
            texts[0],
            alts.len(),
            best.map_or(String::new(), |(s, i)| format!(
                "{} (+{:.2})",
                texts[i],
                s - base
            ))
        );
    }
    best.map(|(_, i)| alts[i - 1].clone())
}

/// 表記の終わりのかな(送りがな)。
fn kana_tail(s: &str) -> String {
    let tail: Vec<char> = s
        .chars()
        .rev()
        .take_while(|c| {
            ('\u{3041}'..='\u{3096}').contains(c) || ('\u{30a1}'..='\u{30fa}').contains(c)
        })
        .collect();
    tail.into_iter().rev().collect()
}

//! 書き終えた文の、変換の間違い(「機能は雨だった」の「機能」)を探す(docs/adr/0111)。
//!
//! 語ごとに、同じ読みの別の語(昨日・帰納 …)へ替えた文を作り、2 つの AI に比べさせる。文全体の自然さを見る LLM と、読みから
//! 字を選ぶ変換用の AI の、どちらもが「替えたほうがよい」とはっきり言うときだけ指摘する。書いた人が選んだ字なので、変換のときより
//! 慎重にする。正しい字への余計な指摘は、見落としより困る。
//!
//! - もっとよく使う語に替えるときは、よく使う分を引く([`crate::repeat`] と同じ)。
//! - 漢字の違いだけを見る。送りがなだけの違い(落とし物・落し物)と、かなで書いた字(イイ・ため息)は、間違いではない。
//! - 人や会社の名前(早紀・東急)は疑わない。書いた人のほうがよく知っている。
//!
//! 読みは、書いた人の頭の中にしかないので、変換器の逆引きで求めたものを受け取る。読みと字が対応しない文は見ない。

use std::ops::Range;
use std::time::{Duration, Instant};

use asteria_dict::Dictionary;
use asteria_lm::rerank::{CancelToken, RerankRequest, Scorer};

use crate::rank::notation_only;
use crate::repeat::{alternatives, is_kanji, is_name, Sentence};
use crate::{hira_to_kata, knobs};

/// 1 回に採点する文字数。採点は 1 回分が終わるまで止まらないので、変換 1 回の採点と同じくらいにして、打ち始めた人を待たせない。
const BATCH_CHARS: usize = 400;
/// 1 文にかける時間の目安。遅い GPU で長い文に当たったら、前の語から順に、間に合った所までで決める。
const BUDGET: Duration = Duration::from_secs(4);

/// もっとよく使う語へ替えるときに引く分の重み。
fn common_weight() -> f64 {
    knobs::number("ASTERIA_ENGINE_PROOFREAD_COMMON", 1.0)
}

/// LLM の差がこれ以上なら、変換用の AI にも尋ねる(自然対数)。
fn accept() -> f64 {
    knobs::number("ASTERIA_ENGINE_PROOFREAD_ACCEPT", 6.0)
}

/// 変換用の AI の差もこれ以上なら、指摘する(自然対数)。
fn agree() -> f64 {
    knobs::number("ASTERIA_ENGINE_PROOFREAD_AGREE", 3.0)
}

/// 2 つの表記の違う所が、どちらも漢字か(次点・時点)。かなで書くか漢字で書くかは、書く人の好み(イイ・良い)。
fn differs_in_kanji(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[head..], &b[head..]);
    let tail = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    [&a[..a.len() - tail], &b[..b.len() - tail]]
        .iter()
        .all(|part| part.iter().any(|c| is_kanji(*c)))
}

/// 語を別の表記に替えてみた結果 1 つ。
#[derive(Debug, Clone, PartialEq)]
pub struct Trial {
    /// 文の中の場所(文字数で数える)。
    pub at: Range<usize>,
    /// 書いてある表記。
    pub written: String,
    /// 替えた表記。
    pub right: String,
    /// 文全体の自然さが、どれだけ上がるか(自然対数)。
    pub gain: f64,
    /// 書いてある表記より、どれだけよく使うか(自然対数)。
    pub common: f64,
    /// 変換用の AI の点が、どれだけ上がるか(自然対数)。LLM の差が小さくて尋ねていないときと、尋ねられなかったときは `None`。
    pub converter: Option<f64>,
}

impl Trial {
    /// どれだけはっきりした間違いか。
    pub fn score(&self) -> f64 {
        self.gain - common_weight() * self.common
    }

    /// 変換用の AI にも尋ねるほど、LLM の差がはっきりしているか。
    fn is_clear(&self) -> bool {
        self.score().is_finite() && self.score() >= accept()
    }

    /// どちらの AI も、替えたほうがよいとはっきり言っているか。
    fn is_mistake(&self) -> bool {
        self.is_clear()
            && self
                .converter
                .is_some_and(|c| c.is_finite() && c >= agree())
    }
}

/// 文 `surface`(読み `reading`)の語を、1 つずつ別の漢字に替えて比べる。打ち切られたら `None`。
pub fn trials(
    dict: &Dictionary,
    scorer: &mut dyn Scorer,
    reading: &str,
    surface: &str,
    left_context: &str,
    cancel: &CancelToken,
) -> Option<Vec<Trial>> {
    trials_within(BUDGET, dict, scorer, reading, surface, left_context, cancel)
}

pub(crate) fn trials_within(
    budget: Duration,
    dict: &Dictionary,
    scorer: &mut dyn Scorer,
    reading: &str,
    surface: &str,
    left_context: &str,
    cancel: &CancelToken,
) -> Option<Vec<Trial>> {
    let started = Instant::now();
    let reading = hira_to_kata(reading);
    let Some(sentence) = Sentence::new(dict, &reading, surface) else {
        return Some(Vec::new());
    };
    let mut found: Vec<(Trial, String)> = Vec::new();
    let mut begin = 0;
    for (i, word) in sentence.0.iter().enumerate() {
        let at = begin..begin + word.text.chars().count();
        begin = at.end;
        if word.group.is_none() || is_name(dict, word) {
            continue;
        }
        for alt in alternatives(dict, word) {
            if notation_only(&word.text, &alt.text) || !differs_in_kanji(&word.text, &alt.text) {
                continue;
            }
            let whole = sentence.whole(Some((i, &alt.text)));
            let trial = Trial {
                at: at.clone(),
                written: word.text.clone(),
                right: alt.text,
                gain: 0.0,
                common: alt.common,
                converter: None,
            };
            found.push((trial, whole));
        }
    }
    if found.is_empty() {
        return Some(Vec::new());
    }
    let texts: Vec<String> = std::iter::once(surface.to_owned())
        .chain(found.iter().map(|(_, whole)| whole.clone()))
        .collect();
    let mut scores = Vec::with_capacity(texts.len());
    for part in texts.chunks((BATCH_CHARS / begin).max(2)) {
        if !scores.is_empty() && started.elapsed() >= budget {
            break;
        }
        let some = scorer.lm_scores(left_context, part, cancel)?;
        if some.len() != part.len() {
            return None;
        }
        scores.extend(some);
    }
    found.truncate(scores.len() - 1);
    for ((trial, _), score) in found.iter_mut().zip(&scores[1..]) {
        trial.gain = f64::from(*score) - f64::from(scores[0]);
    }
    let mut clear: Vec<&mut (Trial, String)> =
        found.iter_mut().filter(|(t, _)| t.is_clear()).collect();
    if !clear.is_empty() {
        let request = RerankRequest {
            left_context: left_context.to_owned(),
            reading,
            candidates: std::iter::once(surface.to_owned())
                .chain(clear.iter().map(|(_, whole)| whole.clone()))
                .collect(),
        };
        let scores = scorer
            .converter_scores(&request, cancel)
            .filter(|scores| scores.len() == request.candidates.len());
        if let Some(scores) = scores {
            for ((trial, _), score) in clear.iter_mut().zip(&scores[1..]) {
                trial.converter = Some(f64::from(*score) - f64::from(scores[0]));
            }
        } else if cancel.is_cancelled() {
            return None;
        }
    }
    Some(found.into_iter().map(|(trial, _)| trial).collect())
}

/// 文 `surface`(読み `reading`)の変換の間違いを、前から順に返す。打ち切られたら `None`。
pub fn mistakes(
    dict: &Dictionary,
    scorer: &mut dyn Scorer,
    reading: &str,
    surface: &str,
    left_context: &str,
    cancel: &CancelToken,
) -> Option<Vec<Trial>> {
    let mut found: Vec<Trial> = Vec::new();
    for trial in trials(dict, scorer, reading, surface, left_context, cancel)? {
        if !trial.is_mistake() {
            continue;
        }
        // 1 つの語には、いちばんはっきりした表記を 1 つだけ。
        match found.last_mut().filter(|best| best.at == trial.at) {
            Some(best) if best.score() >= trial.score() => {}
            Some(best) => *best = trial,
            None => found.push(trial),
        }
    }
    Some(found)
}

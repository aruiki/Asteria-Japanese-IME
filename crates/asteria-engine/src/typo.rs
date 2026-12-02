//! 打ったキーから打ち間違いを直す(docs/adr/0093 の段 2c)。
//!
//! 打ったキーを観測、読みを仮説とみなす(noisy channel)。打ったキーに 1 か所だけ手を入れたキーの並び
//! (隣のキー・抜け・余分・入れ替え)をかなにし、ラティスの言語モデルと打ち間違いの起こりやすさで
//! 上位数件に絞ってから、AI(前の文に続く文としての自然さ)と打ち間違いの起こりやすさの和で、
//! 打ったままの文と比べる。直した文がはっきり上回るときだけ直す。

use std::collections::HashMap;

use asteria_composer::{Composer, RomajiTable};
use asteria_dict::Dictionary;
use asteria_lattice::{
    generate_multi_boundary_sentences, typo_log_ratio, Config, Lattice, TypoChannel,
};
use asteria_lm::rerank::{CancelToken, Scorer};

/// 直すのを試すキーの数の範囲(短すぎると仮説が多すぎ、長すぎると時間がかかる)。
const MIN_KEYS: usize = 4;
const MAX_KEYS: usize = 48;
/// ラティスで調べる読みの仮説の上限(打ち間違いの起こりやすさの順)。
const MAX_READINGS: usize = 2000;
/// 直した所の前後に含めるかなの数(ラティスのコストを比べる範囲)。
const WINDOW: usize = 4;
/// AI で比べる直した文の数。
const MAX_AI: usize = 4;
/// 1 番目に子音が残るときに AI で比べる読みの数と、読みごとの文の数。子音を消す直し方は残った所のまわりにしかないので
/// 仮説が少なく、文全体のラティスで比べられる。読みが合っていても辞書の 1 位の文だと「にし九州新幹線」になるので、
/// 文も数件ずつ AI に選ばせる(2026-12-02)。
const LEFTOVER_READINGS: usize = 6;
const LEFTOVER_SENTENCES: usize = 3;
/// 同じ読みの 2 番目以降の文に付ける減点(順位 1 つにつき、自然対数)。AI がはっきり好むときだけ辞書の 1 位から外す
/// (付けないと「くすりを飲む」「郵貯銀行」のように、読みは合っていて書き方だけが外れた)。
fn rank_penalty() -> f64 {
    std::env::var("ASTERIA_ENGINE_TYPO_RANK_PENALTY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0)
}
/// ラティスのコストを対数確率(自然対数)に直す係数(Mozc のコストは約 -500 × log)。
const COST_PER_NAT: f64 = 500.0;
/// ラティスと打ち間違いの起こりやすさで、打ったままより悪くてもよい幅(自然対数)。
const PREFILTER_SLACK: f64 = 2.0;
/// 今の 1 番目に子音が残る(「休みまs」)ときに要る差。残った子音は打ち間違いでしかないので、
/// かなになる直し方が同じくらい自然なら直す(2026-12-02、調整用のセットで外れた 59 問のうち 9 問がこれだった)。
const LEFTOVER_MARGIN: f64 = 0.0;

/// 打ち間違いを直す道具。
pub struct TypoFixer {
    table: std::sync::Arc<RomajiTable>,
    channel: TypoChannel,
    /// 直すのに要る差(自然対数)。調整用のセットで決める。
    pub margin: f64,
}

impl Default for TypoFixer {
    fn default() -> Self {
        Self {
            table: std::sync::Arc::new(RomajiTable::ms_ime()),
            channel: TypoChannel::default(),
            margin: default_margin(),
        }
    }
}

fn default_margin() -> f64 {
    std::env::var("ASTERIA_ENGINE_TYPO_MARGIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2.0)
}

/// 直した結果。
#[derive(Debug, Clone, PartialEq)]
pub struct TypoFix {
    /// 直した読み(カタカナ)。
    pub reading: String,
    /// 直した文。
    pub surface: String,
    /// 打ち間違いの起こりやすさ(打ったままとの対数比)。
    pub channel: f64,
}

impl TypoFixer {
    /// キーの並びをかな(カタカナ)にする。かなにならないキーが残れば `None`。
    pub fn reading_of(&self, keys: &str) -> Option<String> {
        let mut c = Composer::new(self.table.clone());
        for ch in keys.chars() {
            c.push(ch);
        }
        c.flush();
        let r = c.reading();
        if r.is_empty() || r.chars().any(|ch| ch.is_ascii_alphabetic()) {
            return None;
        }
        Some(crate::hira_to_kata(&r))
    }

    /// キーの並びをかな(カタカナ)にする。かなにならないキーは英字のまま残す(「ヤスミマs」)。
    pub fn raw_reading_of(&self, keys: &str) -> String {
        let mut c = Composer::new(self.table.clone());
        for ch in keys.chars() {
            c.push(ch);
        }
        c.flush();
        crate::hira_to_kata(&c.reading())
    }

    /// 1 か所だけ手を入れたキーの並びの、読み → 打ち間違いの起こりやすさ(読みごとに最大)。
    pub fn hypotheses(&self, typed: &str, typed_reading: &str) -> Vec<(String, f64)> {
        let bytes = typed.as_bytes();
        let n = bytes.len();
        let letters = b"abcdefghijklmnopqrstuvwxyz";
        let mut best: HashMap<String, f64> = HashMap::new();
        let mut try_keys = |v: Vec<u8>| {
            let Ok(v) = String::from_utf8(v) else { return };
            let Some(r) = self.reading_of(&v) else { return };
            if r == typed_reading {
                return;
            }
            let ch = typo_log_ratio(typed, &v, self.channel);
            if !ch.is_finite() {
                return;
            }
            let e = best.entry(r).or_insert(f64::NEG_INFINITY);
            if ch > *e {
                *e = ch;
            }
        };
        for i in 0..n {
            if !bytes[i].is_ascii_lowercase() {
                continue;
            }
            // 余分に打った(消す)。
            let mut v = bytes.to_vec();
            v.remove(i);
            try_keys(v);
            // 隣どうしの入れ替え。
            if i + 1 < n && bytes[i + 1].is_ascii_lowercase() && bytes[i] != bytes[i + 1] {
                let mut v = bytes.to_vec();
                v.swap(i, i + 1);
                try_keys(v);
            }
            // 別のキーを打った(置き換え)。
            for &c in letters {
                if c != bytes[i] {
                    let mut v = bytes.to_vec();
                    v[i] = c;
                    try_keys(v);
                }
            }
        }
        // 打ち抜けた(足す)。
        for i in 0..=n {
            for &c in letters {
                let mut v = bytes.to_vec();
                v.insert(i, c);
                try_keys(v);
            }
        }
        let mut out: Vec<(String, f64)> = best.into_iter().collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out.truncate(MAX_READINGS);
        out
    }

    /// 打ったままの文 `typed_surface`(読み `typed_reading`)より、直した文がはっきり自然なら返す。
    #[allow(clippy::too_many_arguments)]
    pub fn fix(
        &self,
        dict: &Dictionary,
        scorer: &mut dyn Scorer,
        typed: &str,
        typed_reading: &str,
        typed_surface: &str,
        left_context: &str,
        cancel: &CancelToken,
    ) -> Option<TypoFix> {
        if typed.len() < MIN_KEYS || typed.len() > MAX_KEYS || !typed.is_ascii() {
            return None;
        }
        // 打ったままの読み。子音が残ること(「ヤスミマｓ」)もある。Mozc は残った英字を全角にするので、そろえて比べる。
        let raw = self.raw_reading_of(typed);
        if raw.is_empty() || fold_letters(&raw) != fold_letters(typed_reading) {
            return None;
        }
        // 今の 1 番目に子音が残っているときだけ(Mozc の側の補正で「西九州新幹線」のように直っていれば、ふつうに比べる。
        // 直っている文まで差 0 で置き換えて 4 問外した、2026-12-02)。
        let leftover = raw.chars().any(|c| c.is_ascii_alphabetic())
            && fold_letters(typed_surface)
                .chars()
                .any(|c| c.is_ascii_alphabetic());
        // 全体の文(AI に渡す)。
        let sentences = |reading: &str, k: usize| -> Vec<String> {
            let mut lattice = Lattice::new(Config::default());
            lattice.set_reading(dict, reading);
            generate_multi_boundary_sentences(&lattice, dict, k)
                .into_iter()
                .map(|h| h.surface())
                .collect()
        };
        // 文全体のラティスのコスト(子音が残るとき、仮説どうしを比べる)。
        let whole_cost = |reading: &str| -> Option<i64> {
            let mut lattice = Lattice::new(Config::default());
            lattice.set_reading(dict, reading);
            lattice.best_path(dict).map(|(_, c)| c)
        };
        // 直した所のまわりだけのラティスのコスト(全体を毎回作ると、数百の仮説で 1 秒を超えた)。
        let local_cost = |chars: &[char]| -> Option<i64> {
            let s: String = chars.iter().collect();
            let mut lattice = Lattice::new(Config::default());
            lattice.set_reading(dict, &s);
            lattice.best_path(dict).map(|(_, c)| c)
        };
        let typed_chars: Vec<char> = typed_reading.chars().collect();
        let mut typed_cache: HashMap<(usize, usize), Option<i64>> = HashMap::new();
        let started = std::time::Instant::now();
        let hyps = self.hypotheses(typed, typed_reading);
        let n_hyps = hyps.len();
        let mut pool: Vec<(f64, TypoFix)> = Vec::new();
        for (reading, channel) in hyps {
            if cancel.is_cancelled() {
                return None;
            }
            let chars: Vec<char> = reading.chars().collect();
            let prefix = typed_chars
                .iter()
                .zip(&chars)
                .take_while(|(a, b)| a == b)
                .count();
            let max_suffix = typed_chars.len().min(chars.len()) - prefix;
            let suffix = typed_chars
                .iter()
                .rev()
                .zip(chars.iter().rev())
                .take(max_suffix)
                .take_while(|(a, b)| a == b)
                .count();
            if leftover {
                let Some(cost) = whole_cost(&reading) else {
                    continue;
                };
                pool.push((
                    channel - cost as f64 / COST_PER_NAT,
                    TypoFix {
                        reading,
                        surface: String::new(),
                        channel,
                    },
                ));
                continue;
            }
            let start = prefix.saturating_sub(WINDOW);
            let typed_end = (typed_chars.len() - suffix + WINDOW).min(typed_chars.len());
            let end = (chars.len() - suffix + WINDOW).min(chars.len());
            let Some(cost) = local_cost(&chars[start..end]) else {
                continue;
            };
            let typed_cost = *typed_cache
                .entry((start, typed_end))
                .or_insert_with(|| local_cost(&typed_chars[start..typed_end]));
            let Some(typed_cost) = typed_cost else {
                continue;
            };
            let prior = (typed_cost - cost) as f64 / COST_PER_NAT + channel;
            if prior > -PREFILTER_SLACK {
                pool.push((
                    prior,
                    TypoFix {
                        reading,
                        surface: String::new(),
                        channel,
                    },
                ));
            }
        }
        if pool.is_empty() {
            return None;
        }
        pool.sort_by(|a, b| b.0.total_cmp(&a.0));
        pool.truncate(if leftover { LEFTOVER_READINGS } else { MAX_AI });
        let per_reading = if leftover { LEFTOVER_SENTENCES } else { 1 };
        let mut pool: Vec<(f64, TypoFix)> = pool
            .into_iter()
            .flat_map(|(_, f)| {
                let penalty = rank_penalty();
                sentences(&f.reading, per_reading)
                    .into_iter()
                    .enumerate()
                    .map(move |(rank, surface)| {
                        (
                            -penalty * rank as f64,
                            TypoFix {
                                surface,
                                ..f.clone()
                            },
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut seen = std::collections::HashSet::new();
        pool.retain(|(_, f)| seen.insert(f.surface.clone()));
        pool.retain(|(_, f)| !f.surface.is_empty() && f.surface != typed_surface);
        if pool.is_empty() {
            return None;
        }
        let mut texts = vec![typed_surface.to_owned()];
        texts.extend(pool.iter().map(|(_, f)| f.surface.clone()));
        let lm = scorer.lm_scores(left_context, &texts, cancel)?;
        if lm.len() != texts.len() {
            return None;
        }
        let base = f64::from(lm[0]);
        if std::env::var_os("ASTERIA_ENGINE_TYPO_DEBUG").is_some() {
            eprintln!(
                "[typo] typed={typed} hyps={n_hyps} {:.0}ms base={base:.2} {typed_surface}",
                started.elapsed().as_secs_f64() * 1000.0
            );
            for (i, (prior, f)) in pool.iter().enumerate() {
                eprintln!(
                    "[typo]   prior={prior:.2} ch={:.2} lm={:.2} {} ({})",
                    f.channel,
                    lm[i + 1],
                    f.surface,
                    f.reading
                );
            }
        }
        let margin = if leftover {
            LEFTOVER_MARGIN
        } else {
            self.margin
        };
        let mut best: Option<(f64, &TypoFix)> = None;
        for (i, (rank_penalty, f)) in pool.iter().enumerate() {
            let total = f64::from(lm[i + 1]) + f.channel + rank_penalty;
            if total - base > margin && best.map_or(true, |(b, _)| total > b) {
                best = Some((total, f));
            }
        }
        best.map(|(_, f)| f.clone())
    }
}

/// 全角の英字を半角の小文字にそろえる(Mozc は残った子音を全角で渡す)。
fn fold_letters(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'Ａ'..='Ｚ' | 'ａ'..='ｚ' => {
                char::from_u32(c as u32 - 0xFEE0).map_or(c, |a| a.to_ascii_lowercase())
            }
            'A'..='Z' => c.to_ascii_lowercase(),
            _ => c,
        })
        .collect()
}

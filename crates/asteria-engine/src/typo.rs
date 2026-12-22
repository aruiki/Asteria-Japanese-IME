//! 打ったキーから打ち間違いを直す(docs/adr/0093 の段 2c)。
//!
//! 打ったキーを観測、読みを仮説とみなす(noisy channel)。打ったキーに 1 か所だけ手を入れたキーの並び
//! (隣のキー・抜け・余分・入れ替え)をかなにし、ラティスの言語モデルと打ち間違いの起こりやすさで
//! 上位数件に絞ってから、AI(前の文に続く文としての自然さ)と打ち間違いの起こりやすさの和で、
//! 打ったままの文と比べる。直した文がはっきり上回るときだけ直す。

use std::collections::HashMap;

use asteria_composer::{KanaTrace, RomajiTable};
use asteria_dict::Dictionary;
use asteria_lattice::{
    generate_multi_boundary_sentences, BestCost, Config, Lattice, TypoChannel, TypoScorer,
};
use asteria_lm::rerank::{CancelToken, Scorer};

use crate::knobs;

/// 直すのを試すキーの数の範囲(短すぎると仮説が多すぎ、長すぎると時間がかかる)。
const MIN_KEYS: usize = 4;
const MAX_KEYS: usize = 48;
/// ラティスで調べる読みの仮説の上限(打ち間違いの起こりやすさの順)。
const MAX_READINGS: usize = 2000;
/// 直した所の前後に含めるかなの数(ラティスのコストを比べる範囲)。
const WINDOW: usize = 4;
/// AI で比べる読みの数(子音が残らない打ち間違い)。正しい読み(いまから)が 4 件に絞ると落ちていた。
pub(crate) const MAX_AI: usize = 6;
/// 読みごとに AI に選ばせる文の数(子音が残らない打ち間違い)。辞書の 1 位の文だけだと、読みが合っていても
/// 「もうすぐつきます」「早く走る」のように書き方で外れた(2026-12-02。4 件・1 文 → 6 件・3 文・差 0 で、
/// 調整用の打ち間違い 192 → 202/241、正しく打った文・日常・同音語・短文は変わらず)。
pub(crate) const NORMAL_SENTENCES: usize = 3;
/// 1 番目に子音が残るときに AI で比べる読みの数と、読みごとの文の数。子音を消す直し方は残った所のまわりにしかないので
/// 仮説が少なく、文全体のラティスで比べられる。読みが合っていても辞書の 1 位の文だと「にし九州新幹線」になるので、
/// 文も数件ずつ AI に選ばせる(2026-12-02)。
const LEFTOVER_READINGS: usize = 6;
const LEFTOVER_SENTENCES: usize = 3;
/// 同じ読みの 2 番目以降の文に付ける減点(順位 1 つにつき、自然対数)。AI がはっきり好むときだけ辞書の 1 位から外す
/// (付けないと「くすりを飲む」「郵貯銀行」のように、読みは合っていて書き方だけが外れた)。
fn rank_penalty() -> f64 {
    knobs::number("ASTERIA_ENGINE_TYPO_RANK_PENALTY", 1.0)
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
    /// 直すのに要る差(自然対数)。打ち間違いの起こりやすさ(1 か所で約 -4.8)に加えて要る分。2.0 → 0.0 で
    /// 調整用のセットの正しく打った文は変わらず、打ち抜け(充電が切れす)が直った(2026-12-02)。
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
    knobs::number("ASTERIA_ENGINE_TYPO_MARGIN", 0.0)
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
        let r = self.raw_reading_of(keys);
        (!r.is_empty() && !r.contains(|c: char| c.is_ascii_alphabetic())).then_some(r)
    }

    /// キーの並びをかな(カタカナ)にする。かなにならないキーは英字のまま残す(「ヤスミマs」)。
    pub fn raw_reading_of(&self, keys: &str) -> String {
        crate::hira_to_kata(KanaTrace::new(&self.table, keys).kana())
    }

    /// 1 か所だけ手を入れたキーの並びの、読み → 打ち間違いの起こりやすさ(読みごとに最大)。
    /// 起こりやすい順に、多くても [`MAX_READINGS`] 件。英字でないキーには手を入れない(足すのはどこにでも)。
    ///
    /// 40 キーで 2,000 通りほどになる。かなは手を入れた所の近くだけ読み直す([`KanaTrace`])。
    pub fn hypotheses(&self, typed: &str, typed_reading: &str) -> Vec<(String, f64)> {
        if !typed.is_ascii() {
            return Vec::new();
        }
        let trace = KanaTrace::new(&self.table, typed);
        let mut scorer = TypoScorer::new(self.channel);
        let mut best: HashMap<String, f64> = HashMap::new();
        let mut keys = String::with_capacity(typed.len() + 1);
        // `from..to` 番目のキーを `with` に替えてみる。
        let mut attempt = |from: usize, to: usize, with: &[u8]| {
            let mut inserted = ['\0'; 2];
            for (slot, &k) in inserted.iter_mut().zip(with) {
                *slot = char::from(k);
            }
            let inserted = &inserted[..with.len()];
            let reading = trace.replaced(from, to, inserted);
            // かなにならないキーが残る並びは試さない。
            if reading.is_empty()
                || reading == typed_reading
                || reading.bytes().any(|b| b.is_ascii_alphabetic())
            {
                return;
            }
            keys.clear();
            keys.push_str(&typed[..from]);
            keys.extend(inserted);
            keys.push_str(&typed[to..]);
            let channel = scorer.log_ratio(typed, &keys);
            if channel.is_finite() {
                let e = best.entry(reading).or_insert(f64::NEG_INFINITY);
                *e = e.max(channel);
            }
        };
        let bytes = typed.as_bytes();
        for (i, &key) in bytes.iter().enumerate() {
            if !key.is_ascii_lowercase() {
                continue;
            }
            // 余分に打った(消す)。
            attempt(i, i + 1, &[]);
            // 隣どうしの入れ替え。
            if let Some(&next) = bytes.get(i + 1) {
                if next.is_ascii_lowercase() && next != key {
                    attempt(i, i + 2, &[next, key]);
                }
            }
            // 別のキーを打った(置き換え)。
            for c in (b'a'..=b'z').filter(|c| *c != key) {
                attempt(i, i + 1, &[c]);
            }
        }
        // 打ち抜けた(足す)。
        for i in 0..=bytes.len() {
            for c in b'a'..=b'z' {
                attempt(i, i, &[c]);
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
        let plan = self.prepare(dict, typed, typed_reading, cancel)?;
        self.decide(plan, scorer, typed, typed_surface, left_context, cancel)
    }

    /// 直した文の候補を作る(CPU だけ。AI で文を選び直している間に、別のスレッドで作れる。2026-12-02)。
    /// 今の 1 番目の文はまだ要らない。
    pub fn prepare(
        &self,
        dict: &Dictionary,
        typed: &str,
        typed_reading: &str,
        cancel: &CancelToken,
    ) -> Option<TypoPlan> {
        if typed.len() < MIN_KEYS || typed.len() > MAX_KEYS || !typed.is_ascii() {
            return None;
        }
        // 打ったままの読み。子音が残ること(「ヤスミマｓ」)もある。Mozc は残った英字を全角にするので、そろえて比べる。
        let raw = self.raw_reading_of(typed);
        if raw.is_empty() || fold_letters(&raw) != fold_letters(typed_reading) {
            return None;
        }
        let raw_has_letters = raw.chars().any(|c| c.is_ascii_alphabetic());
        let started = std::time::Instant::now();
        let hyps = self.hypotheses(typed, typed_reading);
        let t_hyps = started.elapsed();
        let n_hyps = hyps.len();
        let likely = rank_readings(dict, typed_reading, hyps, raw_has_letters, cancel)?;
        let t_rank = started.elapsed();
        let n_normal = likely.normal.len();
        // 子音が残らない打ち間違いで AI に比べさせる読みの数と、読みごとの文の数(評価で変えられる)。
        // 既定は思考時間の段で決まる(標準 = MAX_AI × NORMAL_SENTENCES)。
        let (readings, sentences) = crate::effort::typo_budget();
        let normal = expand(
            dict,
            likely.normal,
            knobs::number("ASTERIA_ENGINE_TYPO_READINGS", readings),
            knobs::number("ASTERIA_ENGINE_TYPO_SENTENCES", sentences),
        );
        let leftover = expand(dict, likely.leftover, LEFTOVER_READINGS, LEFTOVER_SENTENCES);
        if knobs::timing() {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
            eprintln!(
                "[prep-time] keys={} hyps={n_hyps} kept={n_normal} hyps_ms={:.1} lattice_ms={:.1} expand_ms={:.1}",
                typed.len(),
                ms(t_hyps),
                ms(t_rank - t_hyps),
                ms(started.elapsed() - t_rank)
            );
        }
        Some(TypoPlan {
            raw_has_letters,
            normal,
            leftover,
            n_hyps,
            cpu: started.elapsed(),
        })
    }

    /// `prepare` で作った候補を、今の 1 番目の文 `typed_surface` と AI で比べる。
    #[allow(clippy::too_many_arguments)]
    pub fn decide(
        &self,
        plan: TypoPlan,
        scorer: &mut dyn Scorer,
        typed: &str,
        typed_surface: &str,
        left_context: &str,
        cancel: &CancelToken,
    ) -> Option<TypoFix> {
        // 今の 1 番目に子音が残っているときだけ(Mozc の側の補正で「西九州新幹線」のように直っていれば、ふつうに比べる。
        // 直っている文まで差 0 で置き換えて 4 問外した、2026-12-02)。
        let leftover = plan.raw_has_letters
            && fold_letters(typed_surface)
                .chars()
                .any(|c| c.is_ascii_alphabetic());
        let n_hyps = plan.n_hyps;
        let mut pool = if leftover { plan.leftover } else { plan.normal };
        pool.retain(|(_, f)| f.surface != typed_surface);
        if pool.is_empty() || cancel.is_cancelled() {
            return None;
        }
        let started = std::time::Instant::now();
        let mut texts = vec![typed_surface.to_owned()];
        texts.extend(pool.iter().map(|(_, f)| f.surface.clone()));
        let lm = scorer.lm_scores(left_context, &texts, cancel)?;
        if lm.len() != texts.len() {
            return None;
        }
        let base = f64::from(lm[0]);
        if knobs::timing() {
            eprintln!(
                "[typo-time] hyps={n_hyps} texts={} cpu={:.1} llm={:.1} leftover={leftover}",
                texts.len(),
                plan.cpu.as_secs_f64() * 1000.0,
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        if knobs::trace() {
            eprintln!("[typo] typed={typed} hyps={n_hyps} base={base:.2} {typed_surface}");
            for (i, (penalty, f)) in pool.iter().enumerate() {
                eprintln!(
                    "[typo]   penalty={penalty:.2} ch={:.2} lm={:.2} {} ({})",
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

/// 直した読みと、その良さ(自然対数)。
type Rated = Vec<(f64, TypoFix)>;

/// もっともらしい直し方。
struct Likely {
    /// ふだんの比べ方。打ったままの読みと比べて、大きくは悪くならないもの。
    normal: Rated,
    /// 1 番目の文に子音が残るときの比べ方。打ったままの読みは文にならないので、直し方どうしを比べる。
    leftover: Rated,
}

/// 直した読みを、辞書のコストと打ち間違いの起こりやすさで評価する。途中で打ち切られたら `None`。
///
/// 前は 1 つの CPU で 46 ms ほどかかり、4 つに分けて動かしていた。コストだけを求めるようにして([`BestCost`])
/// 数 ms になったので、分けない(2026-12-22)。
fn rank_readings(
    dict: &Dictionary,
    typed_reading: &str,
    hyps: Vec<(String, f64)>,
    raw_has_letters: bool,
    cancel: &CancelToken,
) -> Option<Likely> {
    let typed: Vec<char> = typed_reading.chars().collect();
    let mut costs = BestCost::new(dict, Config::default());
    let mut typed_costs: HashMap<(usize, usize), Option<i64>> = HashMap::new();
    let mut out = Likely {
        normal: Vec::new(),
        leftover: Vec::new(),
    };
    for (reading, channel) in hyps {
        if cancel.is_cancelled() {
            return None;
        }
        let chars: Vec<char> = reading.chars().collect();
        let fix = TypoFix {
            reading,
            surface: String::new(),
            channel,
        };
        if raw_has_letters {
            if let Some(cost) = costs.of(&chars) {
                let rating = channel - cost as f64 / COST_PER_NAT;
                out.leftover.push((rating, fix.clone()));
            }
        }
        // 直した所のまわりだけのコストを、打ったままの読みの同じ所と比べる。
        let same = |a: &(&char, &char)| a.0 == a.1;
        let prefix = typed.iter().zip(&chars).take_while(same).count();
        let max_suffix = typed.len().min(chars.len()) - prefix;
        let suffix = (typed.iter().rev())
            .zip(chars.iter().rev())
            .take(max_suffix)
            .take_while(same)
            .count();
        let start = prefix.saturating_sub(WINDOW);
        let typed_end = (typed.len() - suffix + WINDOW).min(typed.len());
        let end = (chars.len() - suffix + WINDOW).min(chars.len());
        let Some(cost) = costs.of(&chars[start..end]) else {
            continue;
        };
        let typed_cost = *typed_costs
            .entry((start, typed_end))
            .or_insert_with(|| costs.of(&typed[start..typed_end]));
        let Some(typed_cost) = typed_cost else {
            continue;
        };
        let rating = (typed_cost - cost) as f64 / COST_PER_NAT + channel;
        if rating > -PREFILTER_SLACK {
            out.normal.push((rating, fix));
        }
    }
    Some(out)
}

/// 良い順に `readings` 件の読みから、それぞれ `per_reading` 件までの文を作る。返す点は、同じ読みの 2 番目以降の
/// 文に付ける減点。
fn expand(dict: &Dictionary, mut pool: Rated, readings: usize, per_reading: usize) -> Rated {
    pool.sort_by(|a, b| b.0.total_cmp(&a.0));
    pool.truncate(readings);
    let penalty = rank_penalty();
    let mut out = Rated::new();
    let mut seen = std::collections::HashSet::new();
    for (_, fix) in pool {
        let mut lattice = Lattice::new(Config::default());
        lattice.set_reading(dict, &fix.reading);
        let sentences = generate_multi_boundary_sentences(&lattice, dict, per_reading);
        for (rank, sentence) in sentences.into_iter().enumerate() {
            let surface = sentence.surface();
            if !surface.is_empty() && seen.insert(surface.clone()) {
                let fix = TypoFix {
                    surface,
                    ..fix.clone()
                };
                out.push((-penalty * rank as f64, fix));
            }
        }
    }
    out
}

/// `TypoFixer::prepare` の結果(直した文の候補)。
pub struct TypoPlan {
    raw_has_letters: bool,
    normal: Rated,
    leftover: Rated,
    n_hyps: usize,
    cpu: std::time::Duration,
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

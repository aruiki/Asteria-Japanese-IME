//! 打ったキーから打ち間違いを直す(docs/adr/0093 の段 2c)。
//!
//! 打ったキーを観測、読みを仮説とみなす(noisy channel)。打ったキーに 1 か所だけ手を入れたキーの並び
//! (隣のキー・抜け・余分・入れ替え)をかなにし、ラティスの言語モデルと打ち間違いの起こりやすさで
//! 上位数件に絞ってから、AI(前の文に続く文としての自然さ)と打ち間違いの起こりやすさの和で、
//! 打ったままの文と比べる。直した文がはっきり上回るときだけ直す。

use std::collections::{HashMap, HashSet};

use asteria_composer::{KanaTrace, RomajiTable};
use asteria_dict::Dictionary;
use asteria_lattice::{kana_slip_hypotheses, BestCost, Config, TypoChannel, TypoScorer};
use asteria_lm::rerank::{CancelToken, Scorer};

use crate::knobs;
use crate::rewrite::{common_ends, convert, Base, Rewrite};

/// 直すのを試すキーの数の範囲(短すぎると仮説が多すぎ、長すぎると時間がかかる)。
const MIN_KEYS: usize = 4;
const MAX_KEYS: usize = 100;
/// かなの単位の打ち間違いを試す、読みの短い方の限り(文字数)。もっと短いと、入れ替えただけで別の言葉になる
/// (「寝よ」→「米」。よね)。
const MIN_SLIP_CHARS: usize = 4;
/// ラティスで調べる読みの仮説の上限(打ち間違いの起こりやすさの順)。
const MAX_READINGS: usize = 2000;
/// 直した所の前後に含めるかなの数(ラティスのコストを比べる範囲)。まず狭い範囲で粗く絞り、残ったものを広い範囲で
/// 比べ直す。狭い範囲だけで決めると、端で切れる長い語(「中性洗剤」「生クリーム」)の良さが見えない(2026-12-23)。
const NEAR: usize = 4;
const WIDE: usize = 16;
/// 上の範囲で、ラティスと打ち間違いの起こりやすさの和が、打ったままより悪くてもよい幅(自然対数)。
const NEAR_SLACK: f64 = 6.0;
const WIDE_SLACK: f64 = 2.0;
/// 文を作る読みの数と、読みごとの文の数。その中から良い順に [`crate::effort::typo_budget`] 件を AI に比べさせる。
/// 読みが合っていても、辞書の 1 位の文だけだと「早く走る」「にし九州新幹線」のように書き方で外れるので、何件か作る。
/// 前は読み 6 × 文 3 をそのまま比べていた。まとめて良い順に選ぶと、8 件でも前の 15 件ほどより多く正しい文が入る
/// (481 文のうち 421 → 433、2026-12-23)。
const READINGS: usize = 8;
const SENTENCES: usize = 6;
/// 同じ読みの 2 番目以降の文に付ける減点(順位 1 つにつき、自然対数)。AI がはっきり好むときだけ辞書の 1 位から外す
/// (付けないと「くすりを飲む」「郵貯銀行」のように、読みは合っていて書き方だけが外れた)。
fn rank_penalty() -> f64 {
    knobs::number("ASTERIA_ENGINE_TYPO_RANK_PENALTY", 1.0)
}
/// ラティスのコストを対数確率(自然対数)に直す係数(Mozc のコストは約 -500 × log)。
const COST_PER_NAT: f64 = 500.0;
/// 今の 1 番目に子音が残る(「休みまs」)ときに要る差。残った子音は打ち間違いでしかないので、
/// かなになる直し方が同じくらい自然なら直す(2026-12-02、調整用のセットで外れた 59 問のうち 9 問がこれだった)。
const LEFTOVER_MARGIN: f64 = 0.0;
/// GPU のない PC で変換し直す直し方に要る良さ(自然対数)。打ったままより 90 倍ほどもっともらしいものだけ。正しく打った文で
/// 変換し直すのは 200 文に 1 文ほどなので、ふだんの待ちは延びない。3(20 倍)では、変換し直しても見分けられない書き換え
/// (「粗相した」→「そうした」、「増枠」→「増額」)が 12,000 文に 16 あった。4.5 では 8(docs/verification/typo-fix-20261223.md)。
const CONVERT_RATING: f64 = 4.5;
/// 同じく、変換し直す読みの数。2 つ目は、良さが 1 つ目と近いとき([`CONVERT_GAP`]、7 倍以内)だけ。離れた 2 つ目を変換しても、
/// 待ちが延びるだけで、直る文は増えない。
const CONVERT_READINGS: usize = 2;
const CONVERT_GAP: f64 = 2.0;
/// 変換し直す時間がないとき、辞書だけで直してよい良さ(自然対数。約 3,000 倍)。
const SURE_RATING: f64 = 8.0;
/// 残った子音を英語とみなす、つづく英字の数。
const MIN_WORD_LETTERS: usize = 3;

/// 打ち間違いを直す道具。
pub struct TypoFixer {
    table: std::sync::Arc<RomajiTable>,
    channel: TypoChannel,
    /// 直すのに要る差(自然対数)。打ち間違いの起こりやすさ(1 か所で約 -4.8)に加えて要る分([`default_margin`])。
    pub margin: f64,
}

impl Default for TypoFixer {
    fn default() -> Self {
        Self {
            table: std::sync::Arc::new(RomajiTable::mozc()),
            channel: TypoChannel::default(),
            margin: default_margin(),
        }
    }
}

/// 正しく打った文を書き換える損を、直し損ねる損の 9 倍と見る(9:1 = 確からしさ 0.9。辞書だけの補正と同じ。docs/adr/0089)。
/// 前は差 0 で直していて、人が書いた正しい文を 2,600 文に 6 件書き換えた(「知る旅に」→「するたびに」。差は最大 1.4)。
/// 9 倍にすると 6 件とも起きず、打ち間違い 241 文のうち直るのは 200 → 197(docs/verification/typo-fix-20261223.md)。
fn default_margin() -> f64 {
    knobs::number("ASTERIA_ENGINE_TYPO_MARGIN", 9f64.ln())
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

    /// 1 か所だけ手を入れたキーの並び(と、かなの単位で 1 か所だけ手を入れたもの)の、読み → 打ち間違いの起こりやすさ
    /// (読みごとに最大)。起こりやすい順に、多くても [`MAX_READINGS`] 件。キーで手を入れるのは英字と、伸ばす音の `-` だけ
    /// (足すのはどこにでも)。
    ///
    /// 40 キーで 2,000 通りほどになる。かなは手を入れた所の近くだけ読み直す([`KanaTrace`])。
    pub fn hypotheses(&self, typed: &str, typed_reading: &str) -> Vec<(String, f64)> {
        if !typed.is_ascii() {
            return Vec::new();
        }
        let trace = KanaTrace::new(&self.table, typed);
        let marks = style_marks(typed_reading);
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
                || (with.iter().any(|k| b"xlz".contains(k)) && style_marks(&reading) > marks)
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
        // わざと伸ばした音を縮めた読み。かなの重ね打ちとしても試さない。
        let mut shortened = HashSet::new();
        let editable = |key: u8| key.is_ascii_lowercase() || key == b'-';
        for (i, &key) in bytes.iter().enumerate() {
            if !editable(key) {
                continue;
            }
            // 余分に打った(消す)。
            if is_stretched(bytes, i) {
                shortened.insert(crate::hira_to_kata(&trace.replaced(i, i + 1, &[])));
            } else {
                attempt(i, i + 1, &[]);
            }
            // 隣どうしの入れ替え。
            if let Some(&next) = bytes.get(i + 1) {
                if editable(next) && next != key {
                    attempt(i, i + 2, &[next, key]);
                }
            }
            // 別のキーを打った(置き換え)。
            if key != b'-' {
                for c in (b'a'..=b'z').filter(|c| *c != key) {
                    attempt(i, i + 1, &[c]);
                }
            }
        }
        // 打ち抜けた(足す)。
        for i in 0..=bytes.len() {
            for c in (b'a'..=b'z').chain(*b"-") {
                attempt(i, i, &[c]);
            }
        }
        // かなの単位の打ち間違い(同じかなを 2 度打つ・隣どうしのかなの入れ替え・濁点や「ゃゅょ」の抜け)。キーで見ると
        // 2 か所以上になるので、上では試していない。
        if !has_letters(typed_reading) && typed_reading.chars().count() >= MIN_SLIP_CHARS {
            let typed = asteria_common::kana::kata_to_hira(typed_reading);
            for (reading, channel) in kana_slip_hypotheses(&typed, self.channel) {
                let reading = crate::hira_to_kata(&reading);
                if !shortened.contains(&reading) {
                    let e = best.entry(reading).or_insert(f64::NEG_INFINITY);
                    *e = e.max(channel);
                }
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
        self.decide(
            dict,
            plan,
            scorer,
            typed,
            typed_surface,
            left_context,
            cancel,
        )
    }

    /// もっともらしい直し方(読み)を選ぶ(CPU だけ。AI で文を選び直している間に、別のスレッドで選べる。2026-12-02)。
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
        if knobs::timing() {
            eprintln!(
                "[prep-time] keys={} hyps={n_hyps} kept={} hyps_ms={:.1} lattice_ms={:.1}",
                typed.len(),
                likely.normal.len(),
                ms(t_hyps),
                ms(started.elapsed() - t_hyps),
            );
        }
        Some(TypoPlan {
            typed_reading: typed_reading.to_owned(),
            raw_has_letters,
            likely,
            n_hyps,
        })
    }

    /// `prepare` で選んだ読みから文を作り、今の 1 番目の文 `typed_surface` と AI で比べる。
    #[allow(clippy::too_many_arguments)]
    pub fn decide(
        &self,
        dict: &Dictionary,
        plan: TypoPlan,
        scorer: &mut dyn Scorer,
        typed: &str,
        typed_surface: &str,
        left_context: &str,
        cancel: &CancelToken,
    ) -> Option<TypoFix> {
        // 今の 1 番目に子音が残っているときだけ(Mozc の側の補正で「西九州新幹線」のように直っていれば、ふつうに比べる。
        // 直っている文まで差 0 で置き換えて 4 問外した、2026-12-02)。
        let leftover = plan.raw_has_letters && has_letters(typed_surface);
        let started = std::time::Instant::now();
        let (mut guesses, margin) = if leftover {
            (plan.likely.leftover, LEFTOVER_MARGIN)
        } else {
            (plan.likely.normal, self.margin)
        };
        if guesses.is_empty() {
            return None;
        }
        guesses.sort_by(|a, b| b.rating.total_cmp(&a.rating));
        guesses.truncate(READINGS);
        let base = Base::new(dict, &plan.typed_reading, typed_surface);
        let mut pool = expand(dict, base.as_ref(), guesses, SENTENCES);
        pool.sort_by(|a, b| b.rating.total_cmp(&a.rating));
        pool.truncate(crate::effort::typo_budget());
        let label = format!(
            "typed={typed} hyps={} aligned={} expand={:.1}",
            plan.n_hyps,
            base.is_some(),
            ms(started.elapsed())
        );
        compare(
            pool,
            margin,
            scorer,
            &label,
            typed_surface,
            left_context,
            cancel,
        )
    }

    /// 文を見比べる AI がない PC(GPU なし)での決め方。直した読みを `convert` で変換し直し、その点数と打ち間違いの
    /// 起こりやすさの和を、打ったままの読みの点数 `typed_score` と比べる。1 回の変換が重いので、辞書だけで見ても
    /// はっきりもっともらしい直し方([`CONVERT_RATING`])だけを試す。
    ///
    /// `convert` は、読み(カタカナ)の 1 番目の文と点数(自然対数)。時間が足りなければ `None` を返し、1 つも変換し直せなかった
    /// ときは辞書だけで決める。
    pub fn decide_by_converting(
        &self,
        dict: &Dictionary,
        plan: TypoPlan,
        typed: &str,
        typed_surface: &str,
        typed_score: f64,
        mut convert: impl FnMut(&str) -> Option<(String, f64)>,
    ) -> Option<TypoFix> {
        let leftover = plan.raw_has_letters;
        // 打った綴りのままの英語(「新しいtestです」)の子音は、打ち間違いではない。
        if leftover && spells_typed_word(typed, typed_surface) {
            return None;
        }
        let mut guesses = plan.best(leftover, CONVERT_READINGS);
        if let Some(lowest) = guesses.first().map(|g| g.rating - CONVERT_GAP) {
            guesses.retain(|g| g.rating >= lowest);
        }
        let margin = if leftover {
            LEFTOVER_MARGIN
        } else {
            self.margin
        };
        let mut best: Option<(f64, TypoFix)> = None;
        let mut converted = false;
        for guess in guesses
            .iter()
            .filter(|g| leftover || g.rating >= CONVERT_RATING)
        {
            let Some((surface, score)) = convert(&guess.reading) else {
                break;
            };
            converted = true;
            let gain = score + guess.channel - typed_score;
            if knobs::trace() {
                eprintln!(
                    "[typo] typed={typed} rate={:.2} ch={:.2} gain={gain:.2} {surface} ({})",
                    guess.rating, guess.channel, guess.reading
                );
            }
            if gain > margin
                && surface != typed_surface
                && best.as_ref().map_or(true, |(b, _)| gain > *b)
            {
                let fix = TypoFix {
                    reading: guess.reading.clone(),
                    surface,
                    channel: guess.channel,
                };
                best = Some((gain, fix));
            }
        }
        if converted {
            return best.map(|(_, fix)| fix);
        }
        let sure = guesses
            .into_iter()
            .next()
            .filter(|g| leftover || g.rating >= SURE_RATING)?;
        let base = Base::new(dict, &plan.typed_reading, typed_surface);
        expand(dict, base.as_ref(), vec![sure.clone()], 1)
            .into_iter()
            .map(|p| p.fix)
            .find(|fix| fix.surface != typed_surface)
    }
}

/// 直した文の候補 `pool` のうち、打ち間違いの起こりやすさを足しても、今の 1 番目の文 `current` より `margin`(自然対数)を
/// 超えて自然なもの。文を見比べる AI がないときと、打ち切られたときは直さない。
fn compare(
    mut pool: Vec<Proposal>,
    margin: f64,
    scorer: &mut dyn Scorer,
    label: &str,
    current: &str,
    left_context: &str,
    cancel: &CancelToken,
) -> Option<TypoFix> {
    pool.retain(|p| p.fix.surface != current);
    if cancel.is_cancelled() {
        return None;
    }
    // どの候補でも今の文と同じ終わりの所は、読ませない。
    let rest = pool.iter().map(|p| p.rest).min()?;
    let started = std::time::Instant::now();
    let texts: Vec<String> = std::iter::once(current)
        .chain(pool.iter().map(|p| p.fix.surface.as_str()))
        .map(|s| s[..s.len() - rest].to_owned())
        .collect();
    let lm = scorer.lm_scores(left_context, &texts, cancel)?;
    if lm.len() != texts.len() {
        return None;
    }
    let base = f64::from(lm[0]);
    if knobs::timing() {
        eprintln!(
            "[typo-time] {label} texts={} llm={:.1}",
            texts.len(),
            ms(started.elapsed())
        );
    }
    if knobs::trace() {
        eprintln!("[typo] {label} rest={rest} base={base:.2} {current}");
        for (p, lm) in pool.iter().zip(&lm[1..]) {
            eprintln!(
                "[typo]   penalty={:.2} ch={:.2} lm={lm:.2} rate={:.2} {} ({})",
                p.penalty, p.fix.channel, p.rating, p.fix.surface, p.fix.reading
            );
        }
    }
    let mut best: Option<(f64, &TypoFix)> = None;
    for (p, &lm) in pool.iter().zip(&lm[1..]) {
        let total = f64::from(lm) + p.fix.channel + p.penalty;
        if total - base > margin && best.map_or(true, |(b, _)| total > b) {
            best = Some((total, &p.fix));
        }
    }
    best.map(|(_, f)| f.clone())
}

/// 直した読み。
#[derive(Debug, Clone, PartialEq)]
pub struct Guess {
    /// 良さ(自然対数)。
    pub rating: f64,
    /// 直した読み(カタカナ)。
    pub reading: String,
    /// 打ち間違いの起こりやすさ(打ったままとの対数比)。
    pub channel: f64,
}

/// AI に比べさせる文。
struct Proposal {
    /// 良さ(自然対数)。読みの良さと、その読みの中での文の良さ。
    rating: f64,
    /// 同じ読みの 2 番目以降の文に付ける減点。
    penalty: f64,
    /// 今の文と同じで、読ませなくてよい終わりの長さ([`Rewrite::rest`])。
    rest: usize,
    fix: TypoFix,
}

/// もっともらしい直し方。
struct Likely {
    /// ふだんの比べ方。打ったままの読みと比べて、大きくは悪くならないもの。
    normal: Vec<Guess>,
    /// 1 番目の文に子音が残るときの比べ方。打ったままの読みは文にならないので、直し方どうしを比べる。
    leftover: Vec<Guess>,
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
        if raw_has_letters {
            if let Some(cost) = costs.of(&chars) {
                out.leftover.push(Guess {
                    rating: channel - cost as f64 / COST_PER_NAT,
                    reading: reading.clone(),
                    channel,
                });
            }
        }
        // 直した所のまわりだけのコストを、打ったままの読みの同じ所と比べる。
        let (prefix, suffix) = common_ends(&typed, &chars);
        let mut rate = |around: usize| {
            let start = prefix.saturating_sub(around);
            let typed_end = (typed.len() - suffix + around).min(typed.len());
            let end = (chars.len() - suffix + around).min(chars.len());
            let cost = costs.of(&chars[start..end])?;
            let typed_cost = (*typed_costs
                .entry((start, typed_end))
                .or_insert_with(|| costs.of(&typed[start..typed_end])))?;
            Some((typed_cost - cost) as f64 / COST_PER_NAT + channel)
        };
        if !rate(NEAR).is_some_and(|near| near > -NEAR_SLACK) {
            continue;
        }
        let Some(rating) = rate(WIDE).filter(|&rating| rating > -WIDE_SLACK) else {
            continue;
        };
        out.normal.push(Guess {
            rating,
            reading,
            channel,
        });
    }
    Some(out)
}

/// 直した読みごとに、`per_reading` 件までの文を作る。今の文を語に分けられれば(`base`)、直した所のまわりだけを
/// 変換し直す。分けられなければ全体を変換する。
fn expand(
    dict: &Dictionary,
    base: Option<&Base>,
    guesses: Vec<Guess>,
    per_reading: usize,
) -> Vec<Proposal> {
    let penalty = rank_penalty();
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for guess in guesses {
        let sentences = match base {
            Some(base) => base.rewrite(dict, &guess.reading, per_reading),
            None => convert(dict, &guess.reading, per_reading),
        };
        let best = sentences.first().map_or(0, |s| s.cost);
        for (rank, sentence) in sentences.into_iter().enumerate() {
            let Rewrite {
                surface,
                cost,
                rest,
            } = sentence;
            if !surface.is_empty() && seen.insert(surface.clone()) {
                out.push(Proposal {
                    rating: guess.rating - (cost - best) as f64 / COST_PER_NAT,
                    penalty: -penalty * rank as f64,
                    rest,
                    fix: TypoFix {
                        reading: guess.reading.clone(),
                        surface,
                        channel: guess.channel,
                    },
                });
            }
        }
    }
    out
}

/// `TypoFixer::prepare` の結果。
pub struct TypoPlan {
    /// 打ったままの読み。
    typed_reading: String,
    raw_has_letters: bool,
    likely: Likely,
    n_hyps: usize,
}

impl TypoPlan {
    /// 良い順に `n` 件までの直し方。`leftover` は、打ったままの読みに子音が残るとき(良さは、打ったままとの比ではない)。
    pub fn best(&self, leftover: bool, n: usize) -> Vec<&Guess> {
        let guesses = if leftover {
            &self.likely.leftover
        } else {
            &self.likely.normal
        };
        let mut out: Vec<&Guess> = guesses.iter().collect();
        out.sort_by(|a, b| b.rating.total_cmp(&a.rating));
        out.truncate(n);
        out
    }
}

fn ms(d: std::time::Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// 英字(全角も)が残っているか。
fn has_letters(s: &str) -> bool {
    fold_letters(s).chars().any(|c| c.is_ascii_alphabetic())
}

/// `i` 番目のキーが、わざと伸ばした音か(「長ーい」の「ー」と、「よかったなああ」のように 3 つ以上つづく同じ母音)。
fn is_stretched(keys: &[u8], i: usize) -> bool {
    let key = keys[i];
    let same = |k: &&u8| **k == key;
    key == b'-'
        || b"aiueo".contains(&key)
            && keys[..i].iter().rev().take_while(same).count()
                + keys[i..].iter().take_while(same).count()
                >= 3
}

/// 書き方の好みで選ぶ字の数。前のかなの母音を小さく書いた字(「なぁ」「ねぇ」)と、`z.` などで打つ記号(「…」「→」)。
/// 「なあ」を「なぁ」にするのは、打ち間違いを直したことにならない。
fn style_marks(reading: &str) -> usize {
    const SAME_VOWEL: [(char, &str); 5] = [
        ('ァ', "アカガサザタダナハバパマヤラワァャヮ"),
        ('ィ', "イキギシジチヂニヒビピミリィ"),
        ('ゥ', "ウクグスズツヅヌフブプムユルヴゥュ"),
        ('ェ', "エケゲセゼテデネヘベペメレェ"),
        ('ォ', "オコゴソゾトドノホボポモヨロヲォョ"),
    ];
    let mut before = None;
    reading
        .chars()
        .filter(|&c| {
            let before = before.replace(c);
            "…‥〜・←↓↑→『』".contains(c)
                || SAME_VOWEL
                    .iter()
                    .any(|(small, kana)| *small == c && before.is_some_and(|b| kana.contains(b)))
        })
        .count()
}

/// 文 `surface` に、打った綴りのままの英語があるか。
fn spells_typed_word(typed: &str, surface: &str) -> bool {
    fold_letters(surface)
        .split(|c: char| !c.is_ascii_alphabetic())
        .any(|word| word.len() >= MIN_WORD_LETTERS && typed.contains(word))
}

/// 読みの字の形をそろえる。Mozc は残った子音を全角で渡し、その後ろの「ー」を「−」にする。
fn fold_letters(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'Ａ'..='Ｚ' | 'ａ'..='ｚ' => {
                char::from_u32(c as u32 - 0xFEE0).map_or(c, |a| a.to_ascii_lowercase())
            }
            'A'..='Z' => c.to_ascii_lowercase(),
            'ー' | '−' | '－' => '-',
            _ => c,
        })
        .collect()
}

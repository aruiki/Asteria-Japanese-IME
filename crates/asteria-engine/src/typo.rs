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
    std::env::var("ASTERIA_ENGINE_TYPO_MARGIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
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
        let mut variants: Vec<Vec<u8>> = Vec::new();
        for i in 0..n {
            if !bytes[i].is_ascii_lowercase() {
                continue;
            }
            // 余分に打った(消す)。
            let mut v = bytes.to_vec();
            v.remove(i);
            variants.push(v);
            // 隣どうしの入れ替え。
            if i + 1 < n && bytes[i + 1].is_ascii_lowercase() && bytes[i] != bytes[i + 1] {
                let mut v = bytes.to_vec();
                v.swap(i, i + 1);
                variants.push(v);
            }
            // 別のキーを打った(置き換え)。
            for &c in letters {
                if c != bytes[i] {
                    let mut v = bytes.to_vec();
                    v[i] = c;
                    variants.push(v);
                }
            }
        }
        // 打ち抜けた(足す)。
        for i in 0..=n {
            for &c in letters {
                let mut v = bytes.to_vec();
                v.insert(i, c);
                variants.push(v);
            }
        }
        // かなにするのは数百〜千回あり、1 つの CPU では 90 ms ほどかかったので、いくつかに分けて並べて動かす
        // (2026-12-02)。読みごとに最大を取るので、分け方で結果は変わらない。
        let try_all = |chunk: &[Vec<u8>]| -> HashMap<String, f64> {
            let mut best: HashMap<String, f64> = HashMap::new();
            for v in chunk {
                let Ok(v) = std::str::from_utf8(v) else {
                    continue;
                };
                let Some(r) = self.reading_of(v) else {
                    continue;
                };
                if r == typed_reading {
                    continue;
                }
                let ch = typo_log_ratio(typed, v, self.channel);
                if !ch.is_finite() {
                    continue;
                }
                let e = best.entry(r).or_insert(f64::NEG_INFINITY);
                if ch > *e {
                    *e = ch;
                }
            }
            best
        };
        let chunk = variants.len().div_ceil(worker_threads()).max(1);
        let parts: Vec<HashMap<String, f64>> = std::thread::scope(|scope| {
            let handles: Vec<_> = variants
                .chunks(chunk)
                .map(|c| scope.spawn(move || try_all(c)))
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        let mut best: HashMap<String, f64> = HashMap::new();
        for part in parts {
            for (r, ch) in part {
                let e = best.entry(r).or_insert(f64::NEG_INFINITY);
                if ch > *e {
                    *e = ch;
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
        let started = std::time::Instant::now();
        let hyps = self.hypotheses(typed, typed_reading);
        let t_hyps = started.elapsed();
        let n_hyps = hyps.len();
        // 仮説ごとのラティスのコストも、いくつかに分けて並べて動かす(1 つの CPU では 46 ms ほど、2026-12-02)。
        // 番号を付けておき、つなげた後に元の順に戻す(同じ点のときの並びを、分けなかったときと同じにする)。
        type Scored = Vec<(usize, f64, TypoFix)>;
        let score_chunk = |base: usize, chunk: &[(String, f64)]| -> Option<(Scored, Scored)> {
            let mut typed_cache: HashMap<(usize, usize), Option<i64>> = HashMap::new();
            let mut normal: Scored = Vec::new();
            let mut leftover: Scored = Vec::new();
            for (j, (reading, channel)) in chunk.iter().enumerate() {
                if cancel.is_cancelled() {
                    return None;
                }
                let idx = base + j;
                let channel = *channel;
                let fix = TypoFix {
                    reading: reading.clone(),
                    surface: String::new(),
                    channel,
                };
                // 1 番目に子音が残るときの比べ方(子音が残る読みのときだけ要る)。
                if raw_has_letters {
                    if let Some(cost) = whole_cost(&fix.reading) {
                        leftover.push((idx, channel - cost as f64 / COST_PER_NAT, fix.clone()));
                    }
                }
                let chars: Vec<char> = fix.reading.chars().collect();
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
                    normal.push((idx, prior, fix));
                }
            }
            Some((normal, leftover))
        };
        let chunk = hyps.len().div_ceil(worker_threads()).max(1);
        let parts: Vec<Option<(Scored, Scored)>> = std::thread::scope(|scope| {
            let handles: Vec<_> = hyps
                .chunks(chunk)
                .enumerate()
                .map(|(k, c)| {
                    let score_chunk = &score_chunk;
                    scope.spawn(move || score_chunk(k * chunk, c))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().ok().flatten())
                .collect()
        });
        let mut normal: Scored = Vec::new();
        let mut leftover: Scored = Vec::new();
        for part in parts {
            let (n, l) = part?;
            normal.extend(n);
            leftover.extend(l);
        }
        normal.sort_by_key(|x| x.0);
        leftover.sort_by_key(|x| x.0);
        let normal: Vec<(f64, TypoFix)> = normal.into_iter().map(|(_, p, f)| (p, f)).collect();
        let leftover: Vec<(f64, TypoFix)> = leftover.into_iter().map(|(_, p, f)| (p, f)).collect();
        // 読みを絞り、読みごとに文を作る。2 番目以降の文には減点を付ける。
        let expand = |mut pool: Vec<(f64, TypoFix)>, readings: usize, per_reading: usize| {
            pool.sort_by(|a, b| b.0.total_cmp(&a.0));
            pool.truncate(readings);
            let penalty = rank_penalty();
            let mut out: Vec<(f64, TypoFix)> = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for (_, f) in pool {
                for (rank, surface) in sentences(&f.reading, per_reading).into_iter().enumerate() {
                    if !surface.is_empty() && seen.insert(surface.clone()) {
                        out.push((
                            -penalty * rank as f64,
                            TypoFix {
                                surface,
                                ..f.clone()
                            },
                        ));
                    }
                }
            }
            out
        };
        let t_loop = started.elapsed();
        let n_normal = normal.len();
        // 子音が残らない打ち間違いで AI に比べさせる読みの数と、読みごとの文の数(評価で変えられる)。
        // 既定は思考時間の段で決まる(標準 = MAX_AI × NORMAL_SENTENCES)。
        let (readings, sentences) = crate::effort::typo_budget();
        let normal = expand(
            normal,
            env_usize("ASTERIA_ENGINE_TYPO_READINGS", readings),
            env_usize("ASTERIA_ENGINE_TYPO_SENTENCES", sentences),
        );
        let leftover = if raw_has_letters {
            expand(leftover, LEFTOVER_READINGS, LEFTOVER_SENTENCES)
        } else {
            Vec::new()
        };
        if std::env::var_os("ASTERIA_ENGINE_TIME").is_some() {
            eprintln!(
                "[prep-time] keys={} hyps={n_hyps} kept={n_normal} hyps_ms={:.1} lattice_ms={:.1} expand_ms={:.1}",
                typed.len(),
                t_hyps.as_secs_f64() * 1000.0,
                (t_loop - t_hyps).as_secs_f64() * 1000.0,
                (started.elapsed() - t_loop).as_secs_f64() * 1000.0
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
        if std::env::var_os("ASTERIA_ENGINE_TIME").is_some() {
            eprintln!(
                "[typo-time] hyps={n_hyps} texts={} cpu={:.1} llm={:.1} leftover={leftover}",
                texts.len(),
                plan.cpu.as_secs_f64() * 1000.0,
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        if std::env::var_os("ASTERIA_ENGINE_TYPO_DEBUG").is_some() {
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

/// `TypoFixer::prepare` の結果(直した文の候補)。
pub struct TypoPlan {
    raw_has_letters: bool,
    normal: Vec<(f64, TypoFix)>,
    leftover: Vec<(f64, TypoFix)>,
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

/// 打ち間違いの候補作りを分けるスレッドの数(AI の計算に CPU を残すため、多くても 4)。
fn worker_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .saturating_sub(2)
        .clamp(1, 4)
}

fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

//! 1 回の変換の手順([`Engine::choose`])。
//!
//! 1. 集める([`Pool`]): 辞書のラティス・外の文(Mozc)・mitsume から文を集める。
//! 2. 並べる: AI で採点して並べ、[`crate::rank`] の規則で直す。その間に、打ち間違いの直しの候補を作っておく。
//! 3. 打ったキーから直す: 混ぜて打った英単語と、打ち間違い。GPU のない PC では、mitsume で確かめる。
//! 4. 見直す: 1 番目の文の一部を別の表記にした文と比べる(文節・同じ読みの語・同じ読みの名詞の並び・カタカナ)。
//!    最後に、今の文ではまず書かないもの(「あした」の「朝」など)を直す([`usual`])。
//!
//! 3 と 4 は、どれも「今の 1 番目より、はっきり良い文があれば 1 番目に置く」([`Choices::promote`])。
//! 足すときは、段を 1 つ書いて `choose` に並べる。

use std::time::{Duration, Instant};

use asteria_common::kana::kata_to_hira;
use asteria_dict::Dictionary;
use asteria_lattice::{generate_multi_boundary_sentences, Config, Lattice};
use asteria_lm::rerank::{CancelToken, RerankRequest};

use crate::kana_keys::KanaTyped;
use crate::rank::{self, RankedSurfaces};
use crate::typo::{Kind, TypoFixer, TypoPlan};
use crate::{
    closing, hira_to_kata, knobs, numerals, repeat, review, same_run, short, spelling, usual,
    AiOutcome, Choice, ChooseRequest, ChooseResult, Engine, Source, TOP,
};

/// GPU のない PC で、同じ読みの名詞の並びを直すときに mitsume に頼む文の数。
const SAME_RUN_TEXTS: u32 = 24;

/// 打ち間違いを直したときに並べる、直した読みの別の書き方の数。
const MEANT_TEXTS: usize = 4;

/// 短い読みで、辞書のコストを引くために集める文の数。
const SHORT_COSTS: usize = 100;

/// 要求を、段で使う形にしたもの。
struct Input<'a> {
    req: &'a ChooseRequest,
    /// 読み(カタカナ)。
    reading: String,
    /// 読みの文字数。
    len: usize,
    /// 打ったキー(小文字)。なければ空。
    typed: String,
    /// 大文字を混ぜて打ったか(「TVwomiru」)。残った英字は打ち間違いではない。
    capitals: bool,
    /// かな入力で打ったなら、その打ち方。
    kana: Option<KanaTyped>,
}

impl<'a> Input<'a> {
    fn new(req: &'a ChooseRequest) -> Self {
        let reading = hira_to_kata(&req.reading);
        let keys: String = req.keys.iter().map(|k| k.key.as_str()).collect();
        let kana = KanaTyped::of(&keys, &reading);
        Self {
            len: reading.chars().count(),
            reading,
            typed: keys.to_ascii_lowercase(),
            capitals: keys.chars().any(|c| c.is_ascii_uppercase()),
            kana,
            req,
        }
    }

    /// 打ったキーから直すか。大文字を混ぜて打った文は、英字を残すつもりで打っているので直さない(かな入力の「っ」も、キーは
    /// 大文字で届く)。
    fn may_fix_typed(&self) -> bool {
        !self.typed.is_empty() && (!self.capitals || self.kana.is_some())
    }

    /// 打ったキーの読み方の候補(打ち間違いを直した読みと、混ぜて打った英単語)を選ぶ。
    fn plan(&self, fixer: &TypoFixer, dict: &Dictionary, cancel: &CancelToken) -> Option<TypoPlan> {
        match &self.kana {
            Some(kana) => fixer.prepare_kana(dict, &self.typed, kana, &self.reading, cancel),
            None => fixer.prepare(dict, &self.typed, &self.reading, cancel),
        }
    }

    fn left(&self) -> &'a str {
        &self.req.left_context
    }
}

/// 集めた文 1 つ。
struct Known {
    surface: String,
    segments: Vec<(usize, String)>,
    source: Source,
}

/// 集めた文。同じ表記は先に足したもの(ラティス → 外の文 → mitsume の順)だけを持つ。
#[derive(Default)]
struct Pool {
    known: Vec<Known>,
    /// AI が採点する分(先頭から並べた順)。
    head: RankedSurfaces,
    /// 採点しない分。ラティスの順のまま、並べた文の後ろに付ける。
    tail: RankedSurfaces,
    /// GPU のない PC で先頭に置く文(良い順)。ふつうは mitsume の 1 番目だけ。短い読みで選び直したとき([`short`])は、
    /// 選んだ文と mitsume の 1 番目。
    lead: Vec<String>,
    /// GPU のない PC で、打ち間違いを確かめるときに比べる相手。
    typed: Option<Typed>,
}

/// GPU のない PC での、打ったままの読みの変換。
struct Typed {
    /// mitsume の 1 番目の点数(自然対数)。
    score: f64,
    /// 変換にかかった時間。
    took: Duration,
    /// 打ち間違いの直し方。
    plan: TypoPlan,
}

impl Pool {
    fn find(&self, surface: &str) -> Option<&Known> {
        self.known.iter().find(|k| k.surface == surface)
    }

    /// 新しい表記なら足す。もうあるか、空か、数字の幅が混ざっていれば `false`。
    fn add(&mut self, surface: &str, segments: Vec<(usize, String)>, source: Source) -> bool {
        if surface.is_empty() || mixes_digit_width(surface) || self.find(surface).is_some() {
            return false;
        }
        self.known.push(Known {
            surface: surface.to_owned(),
            segments,
            source,
        });
        true
    }

    /// 並べた順の表記を候補にする。集めた文にない表記は AI が作った文(読み全体で 1 文節)。
    fn into_choices(self, ranked: RankedSurfaces, input: &Input) -> Choices {
        let mut out = Choices(Vec::with_capacity(ranked.len() + self.tail.len()));
        for (surface, _) in ranked.iter().chain(&self.tail) {
            let (segments, source) = match self.find(surface) {
                Some(k) => (k.segments.clone(), k.source),
                None => (vec![(input.len, surface.clone())], Source::Generated),
            };
            let choice = Choice {
                segments: segments
                    .into_iter()
                    .map(|(n, s)| (n, rank::symbols_like_reading(&s, &input.reading)))
                    .collect(),
                reading: input.reading.clone(),
                source,
            };
            let surface = choice.surface();
            if out.0.iter().all(|c| c.surface() != surface) {
                out.0.push(choice);
            }
        }
        out
    }
}

/// 良い順の候補。
struct Choices(Vec<Choice>);

impl Choices {
    /// `choice` を 1 番目に置く。同じ表記が下にあれば取り除く。
    fn promote(&mut self, choice: Choice) {
        let surface = choice.surface();
        self.0.retain(|c| c.surface() != surface);
        self.0.insert(0, choice);
    }

    /// 今の 1 番目の一部を書き換えた文(読み全体で 1 文節)を 1 番目に置く。読みと出どころは引き継ぐ。
    fn promote_rewrite(&mut self, len: usize, text: String) {
        if let Some(first) = self.0.first().cloned() {
            self.promote(Choice {
                segments: vec![(len, text)],
                ..first
            });
        }
    }
}

impl Choices {
    /// 打ち間違いを直した読み `reading` の文 `made`(良い順)を並べる。1 番目の次に別の書き方を [`MEANT_TEXTS`] 件まで置き、
    /// 打ったままの読みの文はその後ろに残す(直さなくてよかったときに選べるように)。
    fn put_meant(&mut self, len: usize, reading: &str, made: &[String]) {
        // 読みの文字数が違うので、文節には分けない。かなのままの文は、打ったままの読みのものと見分けにくいので並べない。
        let hiragana = kata_to_hira(reading);
        let other = |s: &&String| **s != hiragana && **s != reading;
        let mut shown: Vec<&String> = made.iter().take(1).collect();
        shown.extend(made.iter().skip(1).filter(other).take(MEANT_TEXTS));
        for surface in shown.into_iter().rev() {
            self.promote(Choice {
                segments: vec![(len, surface.clone())],
                reading: reading.to_owned(),
                source: Source::Corrected,
            });
        }
    }
}

impl Choices {
    /// 打ったとおりの文が 1 番目のとき、Shift が遅れたと読める文 `slip`(読みと表記)を最後に足す。並べる所は受け取る側
    /// (rewriter/lm_rewriter.cc)が決める。
    fn add_late_shift(&mut self, len: usize, slip: Option<(String, String)>) {
        let typed = (self.0.first()).is_some_and(|c| c.source != Source::Corrected);
        if let Some((reading, surface)) = slip.filter(|_| typed) {
            if self.0.iter().all(|c| c.surface() != surface) {
                self.0.push(Choice {
                    segments: vec![(len, surface)],
                    reading,
                    source: Source::Corrected,
                });
            }
        }
    }
}

/// 段ごとの時間(`ASTERIA_ENGINE_TIME` のとき標準エラーに出す)。
struct Clock {
    start: Instant,
    gathered: Duration,
    ranked: Duration,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// 見直しを 1 つ動かし、`ASTERIA_ENGINE_TIME` のときは時間を出す。
fn timed<T>(name: &str, run: impl FnOnce() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    let got = run();
    if knobs::timing() {
        eprintln!(
            "[{name}-time] {:.1} changed={}",
            ms(start.elapsed()),
            got.is_some()
        );
    }
    got
}

impl Engine {
    /// 読みと前後の文から文の候補を良い順に返す。
    ///
    /// 「。」を打っていなくても、文の終わりの形なら「。」を付けた文として選ぶ([`closing`])。GPU のない PC では逆に、
    /// 「。」を外して変換する([`crate::mitsume::Converter::convert_sentence`])。
    pub fn choose(&mut self, req: &ChooseRequest, cancel: &CancelToken) -> ChooseResult {
        let closed = self.scorer.as_ref().and_then(|_| closing::close(req));
        if let Some(closed) = closed {
            let mut result = self.choose_as_typed(&closed, cancel);
            closing::open(&mut result);
            if !result.choices.is_empty() {
                return result;
            }
        }
        self.choose_as_typed(req, cancel)
    }

    fn choose_as_typed(&mut self, req: &ChooseRequest, cancel: &CancelToken) -> ChooseResult {
        let start = Instant::now();
        let input = Input::new(req);
        let mut pool = self.gather(&input, cancel);
        let gathered = start.elapsed();
        let (ranked, ai, plan) = self.rank(&input, &mut pool, cancel);
        let clock = Clock {
            start,
            gathered,
            ranked: start.elapsed(),
        };
        let typed = pool.typed.take();
        let mut choices = pool.into_choices(ranked, &input);
        let late_shift = (input.kana.as_ref())
            .and(plan.as_ref().or(typed.as_ref().map(|t| &t.plan)))
            .and_then(|plan| self.late_shift(plan, &choices));
        // AI で並べ替えられたときだけ。打ち切られたら、残りの段はしない。
        if ai == AiOutcome::Ranked {
            if !input.typed.is_empty() && !cancel.is_cancelled() {
                self.fix_typed(&input, plan, &mut choices, &clock, cancel);
                if self.convert_as_meant(&input, &mut choices, cancel) {
                    return ChooseResult {
                        choices: choices.0,
                        ai,
                    };
                }
                if let Some(typed) = typed {
                    self.fix_typed_by_mitsume(&input, typed, &mut choices, cancel);
                }
            }
            self.review(&input, &mut choices, clock.gathered, cancel);
            let usual = choices.0.first().and_then(|first| {
                usual::fix(&self.dict, &first.reading, &first.surface(), input.left())
            });
            if let Some(text) = usual {
                choices.promote_rewrite(input.len, text);
            }
            self.write_as_usual(&input, &mut choices);
            choices.add_late_shift(input.len, late_shift);
        }
        ChooseResult {
            choices: choices.0,
            ai,
        }
    }

    /// かな入力で Shift が遅れたと読める文と、その読み([`TypoFixer::late_shift`])。
    fn late_shift(&self, plan: &TypoPlan, choices: &Choices) -> Option<(String, String)> {
        let first = choices.0.first()?.surface();
        (self.typo.as_ref()?).late_shift(&self.dict, plan, &first)
    }

    /// 段 1: 文を集める。
    fn gather(&mut self, input: &Input, cancel: &CancelToken) -> Pool {
        let Self {
            dict,
            scorer,
            mitsume,
            typo,
            k,
            ..
        } = self;
        // AI なしは上位 10 件だけ(評価の `evaluate_item` と同じ件数。件数で境界の違う文の混ざり方が変わる)。
        let scored = scorer.is_some();
        let n = if scored { TOP.max(*k) } else { TOP };
        // mitsume の変換は CPU で 10〜100 ms かかるので、ラティスを作る間に別のスレッドで回す。
        let hiragana = kata_to_hira(&input.reading);
        let choose_short = !scored && closing::sentence_len(&input.reading) <= short::MAX_READING;
        // GPU のない PC では、その間に打ち間違いの直し方も選んでおく(GPU のある PC では、AI が並べている間。`rank`)。
        let fixer = typo
            .as_ref()
            .filter(|_| !scored && mitsume.is_some() && input.may_fix_typed());
        let (hyps, costs, made, took, plan) = std::thread::scope(|scope| {
            let job = mitsume.as_mut().map(|m| {
                scope.spawn(|| {
                    let start = Instant::now();
                    (
                        m.convert_sentence(input.left(), &hiragana, None),
                        start.elapsed(),
                    )
                })
            });
            let planning = fixer.map(|f| scope.spawn(|| input.plan(f, dict, cancel)));
            let mut lattice = Lattice::new(Config::default());
            lattice.set_reading(dict, &input.reading);
            let hyps = generate_multi_boundary_sentences(&lattice, dict, n);
            // 選ぶときだけ使うコストの表。候補に出す文の並びは変えない。
            let costs: RankedSurfaces = if choose_short && job.is_some() {
                generate_multi_boundary_sentences(&lattice, dict, SHORT_COSTS)
                    .iter()
                    .map(|h| (h.surface(), h.cost))
                    .collect()
            } else {
                Vec::new()
            };
            let (mut made, took) = job
                .and_then(|j| j.join().ok())
                .unwrap_or_else(|| (Vec::new(), Duration::ZERO));
            usual::heed_reading(dict, &input.reading, &mut made);
            let plan = planning.and_then(|p| p.join().ok().flatten());
            (hyps, costs, made, took, plan)
        });

        let mut pool = Pool::default();
        let mut lattice: RankedSurfaces = Vec::with_capacity(hyps.len());
        for h in hyps {
            let surface = h.surface();
            if pool.add(&surface, h.segments, Source::Lattice) {
                lattice.push((surface, h.cost));
            }
        }
        let head_len = if scored { (*k).min(lattice.len()) } else { 0 };
        let base_cost = lattice.first().map_or(0, |c| c.1);
        let mut extras: RankedSurfaces = Vec::new();
        for e in &input.req.extra {
            let surface = e.surface();
            if pool.add(&surface, e.segments.clone(), Source::Extra) {
                extras.push((surface, base_cost));
            }
        }
        let number = is_number(dict, &input.reading, &hiragana, &made);
        pool.lead = short::lead(&made, &lattice, if number { &[] } else { &costs });
        pool.typed = plan.zip(made.first()).map(|(plan, (_, score))| Typed {
            score: f64::from(*score),
            took,
            plan,
        });
        // 先頭に置く文が辞書の文の下の方(AI が採点しない所)にあるときは、採点する所へ足す。
        for top in &pool.lead {
            if lattice[head_len..].iter().any(|(s, _)| s == top) {
                extras.push((top.clone(), base_cost));
            }
        }
        for (surface, _) in made {
            let segments = vec![(input.len, surface.clone())];
            if pool.add(&surface, segments, Source::Generated) {
                extras.push((surface, base_cost));
            }
        }
        let window = scorer
            .as_ref()
            .and_then(|s| s.scored_window())
            .unwrap_or(usize::MAX);
        pool.tail = lattice.split_off(head_len);
        pool.head = rank::place_extras(&lattice, extras, window);
        pool
    }

    /// 段 2: AI で並べる。打ち間違いの直しの候補(CPU だけ)は、AI(GPU)が並べている間に別のスレッドで作る。
    /// 打ってすぐ Space を押すと、直しの候補作りが Space の後の待ちに 70 ms ほど足されていた(2026-12-02)。
    fn rank(
        &mut self,
        input: &Input,
        pool: &mut Pool,
        cancel: &CancelToken,
    ) -> (RankedSurfaces, AiOutcome, Option<TypoPlan>) {
        let head = std::mem::take(&mut pool.head);
        // GPU のない PC(docs/adr/0096): 採点器の代わりに mitsume の 1 番目(短い読みでは選び直したもの)を答えにする。
        let Some(scorer) = self.scorer.as_mut() else {
            if pool.lead.is_empty() {
                return (head, AiOutcome::NoScorer, None);
            }
            let mut ranked = head;
            rank::put_first(&mut ranked, &pool.lead);
            return (ranked, AiOutcome::Ranked, None);
        };
        let fixer = self.typo.as_ref().filter(|_| input.may_fix_typed());
        let dict = &self.dict;
        let weights = &self.weights;
        std::thread::scope(|scope| {
            let planning = fixer.map(|f| scope.spawn(|| input.plan(f, dict, cancel)));
            let scored = if head.is_empty() {
                None
            } else {
                rank::rank_surfaces_scored(
                    scorer.as_mut(),
                    weights,
                    input.left(),
                    &input.reading,
                    &head,
                    cancel,
                )
            };
            let (ranked, ai) = match scored {
                Some((ranked, scores)) => (settle(input, ranked, scores), AiOutcome::Ranked),
                None => (head, AiOutcome::Failed),
            };
            let plan = planning.and_then(|h| h.join().ok().flatten());
            (ranked, ai, plan)
        })
    }

    /// 段 3: 打ったキーから、混ぜて打った英単語と打ち間違いを直す(docs/adr/0093 の段 2c)。
    fn fix_typed(
        &mut self,
        input: &Input,
        plan: Option<TypoPlan>,
        choices: &mut Choices,
        clock: &Clock,
        cancel: &CancelToken,
    ) {
        let (Some(fixer), Some(scorer), Some(first)) = (
            self.typo.as_ref(),
            self.scorer.as_mut(),
            choices.0.first().map(Choice::surface),
        ) else {
            return;
        };
        let fix = plan.and_then(|p| {
            fixer.decide(&self.dict, p, scorer.as_mut(), &first, input.left(), cancel)
        });
        if knobs::timing() {
            eprintln!(
                "[engine] chars={} lattice={:.1} rank={:.1} typo={:.1} fixed={}",
                input.len,
                ms(clock.gathered),
                ms(clock.ranked - clock.gathered),
                ms(clock.start.elapsed() - clock.ranked),
                fix.is_some()
            );
        }
        if let Some(fix) = fix {
            choices.promote(Choice {
                segments: fix.segments,
                reading: fix.reading,
                source: Source::Corrected,
            });
        }
    }

    /// 打ち間違いを直したら、直した読みを、はじめからそう打ったときと同じ手順で変換し直す。直す所を選ぶときに比べる文は、
    /// 読みごとに 3 件まで([`TypoFixer::decide`])なので、「宜しくお願いします」のように、書き方だけがふだんと違うことがあった(#504)。
    /// 別の書き方も、直した読みのものを並べる。変換し直せなければ何もせず `false`。
    fn convert_as_meant(
        &mut self,
        input: &Input,
        choices: &mut Choices,
        cancel: &CancelToken,
    ) -> bool {
        // 英単語を混ぜた文は、読みが画面と同じ。
        let fixed = |c: &&Choice| c.source == Source::Corrected && c.reading != input.reading;
        let Some(fixed) = choices.0.first().filter(fixed) else {
            return false;
        };
        let reading = fixed.reading.clone();
        let meant = ChooseRequest {
            keys: Vec::new(),
            reading: reading.clone(),
            extra: Vec::new(),
            ..input.req.clone()
        };
        let made = timed("meant", || {
            let made = self.choose_as_typed(&meant, cancel);
            (made.ai == AiOutcome::Ranked && !made.choices.is_empty()).then_some(made.choices)
        });
        let Some(made) = made else {
            return false;
        };
        let surfaces: Vec<String> = made.iter().map(Choice::surface).collect();
        choices.put_meant(input.len, &reading, &surfaces);
        true
    }

    /// 段 3(GPU のない PC): 打ち間違いを直した読みを mitsume で変換し直し、打ったままの点数と比べる(docs/adr/0101)。
    fn fix_typed_by_mitsume(
        &mut self,
        input: &Input,
        typed: Typed,
        choices: &mut Choices,
        cancel: &CancelToken,
    ) {
        let (Some(fixer), Some(mitsume), Some(first)) = (
            self.typo.as_ref(),
            self.mitsume.as_mut(),
            choices.0.first().map(Choice::surface),
        ) else {
            return;
        };
        let dict = &self.dict;
        // 同じくらいの長さの読みなので、同じくらいかかる。揺れる分の余裕を見て、間に合わないなら始めない(途中で止められない)。
        let need = typed.took * 3 / 2;
        let mut others: Vec<(String, Vec<String>)> = Vec::new();
        let convert = |reading: &str, kind: Kind| {
            if cancel.is_cancelled() || !cancel.has_time_for(need) {
                return None;
            }
            let hiragana = kata_to_hira(reading);
            let mut made = mitsume.convert_sentence(input.left(), &hiragana, None);
            if kind == Kind::Typo {
                usual::heed_reading(dict, reading, &mut made);
            }
            let (text, score) = made.first()?;
            let surface = match kind {
                Kind::Typo => lead_of(dict, reading, &hiragana, &made)?,
                Kind::Mixed => text.clone(),
            };
            let like = |s: &str| rank::symbols_like_reading(s, reading);
            let texts = made.iter().map(|(s, _)| like(s)).collect();
            others.push((reading.to_owned(), texts));
            Some((like(&surface), f64::from(*score)))
        };
        let fix = timed("typo", || {
            fixer.decide_by_converting(dict, typed.plan, &first, typed.score, convert)
        });
        if let Some(fix) = fix {
            // 変換し直したときに一緒に出た、直した読みの別の書き方も並べる([`Engine::convert_as_meant`] と同じ)。
            let made = (others.into_iter()).find(|(reading, _)| *reading == fix.reading);
            if let Some((reading, made)) = made.filter(|_| fix.reading != input.reading) {
                let mut surfaces = vec![fix.surface.clone()];
                surfaces.extend(made.into_iter().filter(|s| *s != fix.surface));
                choices.put_meant(input.len, &reading, &surfaces);
                return;
            }
            choices.promote(Choice {
                segments: fix.segments,
                reading: fix.reading,
                source: Source::Corrected,
            });
        }
    }

    /// 段 5: 1 番目の文の書き方(数と、かな・漢字)を、人がふだん書く形にそろえる。元の文は 2 番目に残る。
    fn write_as_usual(&self, input: &Input, choices: &mut Choices) {
        let Some(first) = choices.0.first() else {
            return;
        };
        let spelled = spelling::fix(&first.segments, input.left());
        let segments = spelled.as_ref().unwrap_or(&first.segments);
        let numbered = numerals::fix(&self.dict, &first.reading, segments, input.left());
        if let Some(segments) = numbered.or(spelled) {
            let choice = Choice {
                segments,
                ..first.clone()
            };
            choices.promote(choice);
        }
    }

    /// 段 4: 1 番目の文を見直す。前の見直しで 1 番目が変わったら、次はその文を見直す。
    /// `gathered` は、段 1 にかかった時間。
    fn review(
        &mut self,
        input: &Input,
        choices: &mut Choices,
        gathered: Duration,
        cancel: &CancelToken,
    ) {
        self.review_with_scorer(input, choices, cancel);
        // 「記者の記者が記者で記者した」のような、人がまず書かない形を直す。GPU のない PC でもする。
        // そこでは文を作り直すので、段 1 と同じくらいかかる。間に合わないなら始めない(途中で止められない)。
        let in_time = self.scorer.is_some() || cancel.has_time_for(gathered);
        if same_run::enabled() && in_time && !cancel.is_cancelled() {
            if let Some(text) = timed("same-run", || self.fix_same_run(input, choices, cancel)) {
                choices.promote_rewrite(input.len, text);
            }
        }
    }

    /// 同じ読みの名詞の並びを直した文([`same_run`])。形に合う文のうち、AI がいちばん高く見るもの。
    fn fix_same_run(
        &mut self,
        input: &Input,
        choices: &Choices,
        cancel: &CancelToken,
    ) -> Option<String> {
        let first = choices.0.first()?;
        let surface = first.surface();
        let mut fix = same_run::find(&self.dict, &first.reading, &surface, input.left())?;
        let (best, score, now) = if let Some(scorer) = self.scorer.as_mut() {
            fix.texts.push(surface);
            let request = RerankRequest {
                left_context: input.left().to_owned(),
                reading: first.reading.clone(),
                candidates: fix.texts.clone(),
            };
            let mut scores = scorer.score(&request, cancel)?;
            let now = scores.pop()?;
            fix.texts.pop();
            let (best, score) = scores
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))?;
            (fix.texts.swap_remove(best), *score, Some(now))
        } else {
            let hiragana = kata_to_hira(&first.reading);
            let made = self.mitsume.as_mut()?.convert_sentence(
                input.left(),
                &hiragana,
                Some(SAME_RUN_TEXTS),
            );
            let now = made.iter().find(|(s, _)| *s == surface).map(|(_, p)| *p);
            let (best, score) = made.into_iter().find(|(s, _)| fix.texts.contains(s))?;
            (best, score, now)
        };
        // 「する」だけの直しは、AI がはっきり反対するならしない(「教授する」は、辞書に「する」の付く語として載っていない)。
        let against = now.map_or(0.0, |now| f64::from(now) - f64::from(score));
        (fix.run || against <= same_run::suru_margin()).then_some(best)
    }

    /// 文を見比べる AI(GPU)での見直し。
    fn review_with_scorer(&mut self, input: &Input, choices: &mut Choices, cancel: &CancelToken) {
        let Some(scorer) = self.scorer.as_mut() else {
            return;
        };
        let scorer = scorer.as_mut();
        // 文節を 1 か所ずつ、同じ読みの別の表記にした文と比べる(思考時間の「じっくり」)。
        if review::review_enabled() && !cancel.is_cancelled() {
            if let Some(first) = choices.0.first().cloned() {
                let better = timed("review", || {
                    review::review(
                        &self.dict,
                        scorer,
                        &first.reading,
                        &first.segments,
                        input.left(),
                        cancel,
                    )
                });
                if let Some(segments) = better {
                    choices.promote(Choice { segments, ..first });
                }
            }
        }
        // 同じ読みの語が文に何度も出るとき、前の語をまねた所を選び直す(#371・#372)。
        if repeat::enabled() && !cancel.is_cancelled() {
            if let Some(first) = choices.0.first() {
                let surface = first.surface();
                let better = timed("repeat", || {
                    repeat::review(
                        &self.dict,
                        scorer,
                        &first.reading,
                        &surface,
                        input.left(),
                        rank::same_sentence_context(input.left()),
                        cancel,
                    )
                });
                if let Some(text) = better {
                    choices.promote_rewrite(input.len, text);
                }
            }
        }
        // カタカナの語を英語にした文(クラウドフレア → Cloudflare)と比べる(思考時間の「じっくり」)。
        if review::katakana_enabled() && !cancel.is_cancelled() {
            if let (Some(lexicon), Some(first)) =
                (self.katakana_english.as_ref(), choices.0.first())
            {
                let surface = first.surface();
                let better =
                    review::review_katakana(lexicon, scorer, &surface, input.left(), cancel);
                if let Some(text) = better {
                    choices.promote_rewrite(input.len, text);
                }
            }
        }
    }
}

/// 1 つの数の中に、半角と全角の数字が混ざっているか(「2161２１」)。ラティスは数字を 1 字ずつ 2 通りにするので、桁の多い数では
/// 混ざったものばかりになり、AI が見る所と一覧を埋めていた(#504)。「12月２日」のように別の数なら混ざっていてよい。
fn mixes_digit_width(surface: &str) -> bool {
    let wide = |c: char| ('０'..='９').contains(&c);
    surface
        .split(|c: char| !c.is_ascii_digit() && !wide(c))
        .any(|number| number.contains(wide) && number.contains(|c: char| c.is_ascii_digit()))
}

/// mitsume の 1 番目が数か(じゅうはち → 18)。辞書のコストが当てにならないので、短い読みでも選び直さない。
fn is_number(dict: &Dictionary, reading: &str, hiragana: &str, made: &[(String, f32)]) -> bool {
    let reading = reading.trim_end_matches('。');
    made.first().is_some_and(|(top, _)| {
        let top = top.trim_end_matches('。');
        short::is_number(top, hiragana) && asteria_lattice::matches_reading(dict, reading, top)
    })
}

/// mitsume の文 `made` から決める、読み `reading` の 1 番目([`Engine::gather`] の `lead` と同じ決め方)。
fn lead_of(
    dict: &Dictionary,
    reading: &str,
    hiragana: &str,
    made: &[(String, f32)],
) -> Option<String> {
    let (mut top, mut costs) = (Vec::new(), Vec::new());
    if closing::sentence_len(reading) <= short::MAX_READING
        && !is_number(dict, reading, hiragana, made)
    {
        let mut lattice = Lattice::new(Config::default());
        lattice.set_reading(dict, reading);
        let ranked = |n: usize| -> RankedSurfaces {
            generate_multi_boundary_sentences(&lattice, dict, n)
                .iter()
                .map(|h| (h.surface(), h.cost))
                .collect()
        };
        (top, costs) = (ranked(TOP), ranked(SHORT_COSTS));
    }
    short::lead(made, &top, &costs).into_iter().next()
}

/// AI の点数の順を、点数だけでは決められない所だけ規則で直す。
fn settle(input: &Input, mut ranked: RankedSurfaces, mut scores: Vec<f32>) -> RankedSurfaces {
    // 手がかりのない文で AI が寄りすぎる同音の字(治/直)を戻す。
    rank::apply_homophone_bias(&mut ranked, &mut scores, input.left());
    // 文の頭の「ことの次第」を「事の次第」にする(#396)。
    rank::apply_leading_koto(&mut ranked, &mut scores, input.left());
    // 前の文がないときは、AI がはっきり上回らない限り辞書(Mozc)の 1 番目を残す(カード 99)。
    let (true, Some(first)) = (input.left().is_empty(), input.req.extra.first()) else {
        return ranked;
    };
    let incumbent = first.surface();
    let before = knobs::trace_keep().then(|| {
        let gap = ranked
            .iter()
            .position(|(s, _)| *s == incumbent)
            .map(|p| scores[0] - scores[p]);
        (ranked.first().map(|c| c.0.clone()).unwrap_or_default(), gap)
    });
    let margins = rank::keep_margins(closing::sentence_len(&input.reading));
    let kept = rank::keep_incumbent(&mut ranked, &mut scores, &incumbent, margins);
    if !kept {
        rank::incumbent_second(&mut ranked, &mut scores, &incumbent);
    }
    if let Some((top, gap)) = before {
        eprintln!(
            "[keep] 読み={} 辞書={incumbent} AI={top} 差={gap:?} 残した={kept}",
            input.reading
        );
    }
    ranked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_number_does_not_mix_digit_widths() {
        for mixed in ["21612１", "2161２１円", "計１２3"] {
            assert!(mixes_digit_width(mixed), "{mixed}");
        }
        for fine in ["216121", "２１６１２１", "216,121", "12月２日", "二羽", ""] {
            assert!(!mixes_digit_width(fine), "{fine}");
        }
    }

    /// 打ち間違いを直した文は、ふだんの書き方・別の書き方・打ったままの読みの文の順に並ぶ(#504)。
    #[test]
    fn a_word_with_a_late_shift_is_added_last() {
        let choice = |surface: &str, source| Choice {
            segments: vec![(5, surface.to_owned())],
            reading: "ビヨウイン".to_owned(),
            source,
        };
        let slip = || Some(("ビョウイン".to_owned(), "病院".to_owned()));
        let surfaces = |c: &Choices| c.0.iter().map(Choice::surface).collect::<Vec<_>>();
        let mut choices = Choices(vec![choice("美容院", Source::Lattice)]);
        choices.add_late_shift(5, slip());
        assert_eq!(surfaces(&choices), ["美容院", "病院"]);
        assert_eq!(choices.0[1].reading, "ビョウイン");
        assert_eq!(choices.0[1].source, Source::Corrected);
        choices.add_late_shift(5, slip());
        assert_eq!(choices.0.len(), 2);
        // もう直した文が 1 番目なら足さない。
        let mut fixed = Choices(vec![choice("病院", Source::Corrected)]);
        fixed.add_late_shift(5, Some(("ビョウイン".to_owned(), "美容員".to_owned())));
        assert_eq!(surfaces(&fixed), ["病院"]);
    }

    #[test]
    fn other_spellings_of_the_meant_reading_come_before_the_typed_one() {
        let choice = |surface: &str, reading: &str, source| Choice {
            segments: vec![(12, surface.to_owned())],
            reading: reading.to_owned(),
            source,
        };
        let (typed, meant) = ("ヨロシクオネギアシマス", "ヨロシクオネガイシマス");
        let mut choices = Choices(vec![
            choice("宜しくお願いします", meant, Source::Corrected),
            choice("よろしく尾根ギアします", typed, Source::Generated),
        ]);
        let made = [
            "よろしくお願いします",
            "宜しくお願いします",
            "よろしくおねがいします",
            "宜しく御願いします",
        ]
        .map(str::to_owned);
        choices.put_meant(12, meant, &made);
        let got: Vec<(String, &str)> = choices
            .0
            .iter()
            .map(|c| (c.surface(), c.reading.as_str()))
            .collect();
        let want = [
            ("よろしくお願いします", meant),
            ("宜しくお願いします", meant),
            ("宜しく御願いします", meant),
            ("よろしく尾根ギアします", typed),
        ]
        .map(|(s, r)| (s.to_owned(), r));
        assert_eq!(got, want);
    }
}

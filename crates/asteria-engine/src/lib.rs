//! 読みと前後の文から最良の文を選ぶ(docs/adr/0093)。
//!
//! 評価の道具(`asteria-ime-eval`)と製品の DLL(`asteria-engine-ffi`)が同じ手順を使うための crate。
//! 手順は次のとおりで、docs/verification/engine-vs-ai-20261130.md の数値(heldout 296/300、ajimee 191/200)を
//! 出したものと同じ。
//!
//! 1. 読みのラティスから文の候補を作る(`generate_multi_boundary_sentences`、上位 `max(10, k)` 件)。
//! 2. 上位 `k` 件(と外から渡された文の候補)を AI で採点し、生成した候補も加えて並べ替える
//!    ([`rank_surfaces`])。採点器は [`open_scorer`] で開き、文脈の学習([`HistoryScorer`])を重ねる。
//! 3. 残りの候補はラティスの順のまま後ろに付ける。
//!
//! 打ったキーの並び([`KeyStroke`])は受け取るだけで、まだ使わない(ADR 0093 の段 2c で読みの候補を作るのに使う)。
//! 受け渡しの形を先に決めておき、段 2c で Mozc を作り直さずに済むようにする。

pub mod effort;
mod english;
mod knobs;
pub mod mitsume;
pub(crate) mod review;
mod scorer;
mod typo;
mod worker;

#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use asteria_dict::Dictionary;
use asteria_lattice::{generate_multi_boundary_sentences, Config, Lattice};
use asteria_learn::{cues_of, ContextHistory, LearnSegmentRequest, LearnedSentence};
use asteria_lm::rerank::{CancelToken, RerankRequest, Scorer};
use asteria_lm::ScoreWeights;
use asteria_proto::ipc::InputScope;

pub use english::EnglishFixer;
pub use scorer::{open_scorer, HistoryScorer, ScorerOptions, CONTEXT_HISTORY_MARGIN};
pub use typo::{TypoFix, TypoFixer};
pub use worker::{ChooseError, EngineHandle, EngineStatus};

/// 既定で AI が採点する上位の件数(REQ-6-1 の K)。
pub const DEFAULT_K: usize = 16;
/// 結果に残す最小の件数(評価の Acc@10 と同じ)。
pub const TOP: usize = 10;

/// 打ったキー 1 つ。`key` はキーが生んだ文字(ローマ字の 1 文字など)、`time_ms` は打った時刻(ミリ秒、起点は任意)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyStroke {
    pub key: String,
    pub time_ms: u64,
}

/// 外から渡す文の候補(Mozc の文など)。`segments` は文節ごとの(読みの文字数, 表記)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentenceCandidate {
    pub segments: Vec<(usize, String)>,
}

impl SentenceCandidate {
    pub fn surface(&self) -> String {
        self.segments.iter().map(|(_, s)| s.as_str()).collect()
    }
}

/// 文を選ぶ要求。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChooseRequest {
    /// 打ったキーの並び(段 2c まで使わない)。
    pub keys: Vec<KeyStroke>,
    /// 読み(ひらがなかカタカナ)。
    pub reading: String,
    /// カーソルの前の文(左文脈)。
    pub left_context: String,
    /// カーソルの後ろの文(まだ採点に使わない)。
    pub following: String,
    /// 外から渡す文の候補。ラティスの上位と一緒に採点する。
    pub extra: Vec<SentenceCandidate>,
}

/// 候補の出どころ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Rust のラティス。
    Lattice,
    /// 外から渡された文の候補。
    Extra,
    /// AI が生成した文(文節の区切りはない。読み全体を 1 文節にする)。
    Generated,
    /// 打ったキーの打ち間違いを直した文(読みは直した読み。打った読み全体を 1 文節にする)。
    Corrected,
}

/// 選んだ文の候補 1 つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// 文節ごとの(読みの文字数, 表記)。
    pub segments: Vec<(usize, String)>,
    /// この文の読み(カタカナ)。今は常に要求の読み。段 2c で打ち間違いを直した読みになりうる。
    pub reading: String,
    pub source: Source,
}

impl Choice {
    pub fn surface(&self) -> String {
        self.segments.iter().map(|(_, s)| s.as_str()).collect()
    }
}

/// AI で並べ替えられたか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiOutcome {
    /// 採点して並べ替えた。
    Ranked,
    /// 採点器がない(AI なし)。ラティスの順。
    NoScorer,
    /// 採点できなかった(打ち切り・失敗)。ラティスの順。
    Failed,
}

/// 文を選んだ結果。`choices` は良い順。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChooseResult {
    pub choices: Vec<Choice>,
    pub ai: AiOutcome,
}

/// 学習に渡す 1 文節。`first` は変換したときの第 1 候補、`chosen` は利用者が確定した表記。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LearnSegment {
    pub reading: String,
    pub chosen: String,
    pub first: String,
}

/// ひらがなをカタカナにする(それ以外はそのまま)。
pub fn hira_to_kata(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// 候補(表記とラティスのコスト、コストの昇順)を AI で採点し、生成した候補も含めて並べ替える。
///
/// 評価で測った手順そのもの(もとは `asteria-ime-eval` の `Rerank::reorder_surfaces`)。生成した候補と
/// ラティスの外の候補のコストは、先頭の候補のコストにする。採点できなければ `None`。
pub fn rank_surfaces(
    scorer: &mut dyn Scorer,
    weights: &ScoreWeights,
    left_context: &str,
    reading_kata: &str,
    candidates: &[(String, i64)],
    cancel: &CancelToken,
) -> Option<Vec<(String, i64)>> {
    rank_surfaces_scored(
        scorer,
        weights,
        left_context,
        reading_kata,
        candidates,
        cancel,
    )
    .map(|(ranked, _)| ranked)
}

/// 並べた候補(表記とコスト)。
pub type RankedSurfaces = Vec<(String, i64)>;

/// [`rank_surfaces`] と同じ並べ替えに、並べた順の点数も付けて返す。点数は並べるのに使ったもの
/// (AI の点数だけ、またはラティスのコストと混ぜたもの)。
pub fn rank_surfaces_scored(
    scorer: &mut dyn Scorer,
    weights: &ScoreWeights,
    left_context: &str,
    reading_kata: &str,
    candidates: &[(String, i64)],
    cancel: &CancelToken,
) -> Option<(RankedSurfaces, Vec<f32>)> {
    let request = RerankRequest {
        left_context: left_context.to_owned(),
        reading: reading_kata.to_owned(),
        candidates: candidates.iter().map(|(s, _)| s.clone()).collect(),
    };
    let gen = scorer.score_and_generate(&request, cancel)?;
    if gen.scores.len() != gen.candidates.len() {
        return None;
    }
    let base_cost = candidates.first().map_or(0, |c| c.1);
    let mut order: Vec<usize> = (0..gen.candidates.len()).collect();
    let by_score = gen.includes_llm || gen.pure_lm_ranking;
    let combined: Vec<f32> = if by_score {
        order.sort_by(|&a, &b| gen.scores[b].total_cmp(&gen.scores[a]));
        gen.scores.clone()
    } else {
        let costs: Vec<i64> = (0..gen.candidates.len())
            .map(|i| candidates.get(i).map_or(base_cost, |c| c.1))
            .collect();
        order = weights.order(&gen.scores, &costs)?;
        gen.scores
            .iter()
            .zip(&costs)
            .map(|(&logp, &cost)| weights.combine(logp, cost, 0.0))
            .collect()
    };
    let scores = order.iter().map(|&i| combined[i]).collect();
    let ranked = order
        .into_iter()
        .map(|i| {
            let cost = candidates.get(i).map_or(base_cost, |c| c.1);
            (gen.candidates[i].clone(), cost)
        })
        .collect();
    Some((ranked, scores))
}

/// 前の文がないとき、辞書(Mozc)の 1 番目を AI が変えるのに求める点数の差(カード 99)。
///
/// 前の文がない短い入力では、AI が辞書の正しい答えを別の書き方・別の語に変える数と、直す数がほぼ同じだった
/// (docs/verification/ai-override-20261208.md)。差がこれより小さければ辞書の 1 番目を残す。
/// 別の語に変えるとき(金麦・綾鷹のように直すものと、票決・宝生流のように壊すもの)は差では分けられないので、
/// ほぼ同点(0.3 未満)のときだけ辞書の 1 番目を残す。よろしく → 宜しく(差 0.12)を止め、
/// サムライジャパン → 侍ジャパン(差 0.5)は通す。1.0 にすると侍ジャパンが戻って悪くなった(2026-12-09)。
/// 送り仮名だけ違うとき(晴れ風 → 晴風、落とし物 → 落し物)は大きくする。
/// `ASTERIA_ENGINE_KEEP_MARGIN`・`ASTERIA_ENGINE_KEEP_NOTATION_MARGIN` で変えられる(0 で歯止めなし。比べるため)。
pub const DEFAULT_KEEP_MARGIN: f32 = 0.3;
pub const DEFAULT_KEEP_NOTATION_MARGIN: f32 = 8.0;

fn env_margin(name: &str, default: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(default)
}

fn keep_margins() -> (f32, f32) {
    (
        env_margin("ASTERIA_ENGINE_KEEP_MARGIN", DEFAULT_KEEP_MARGIN),
        env_margin(
            "ASTERIA_ENGINE_KEEP_NOTATION_MARGIN",
            DEFAULT_KEEP_NOTATION_MARGIN,
        ),
    )
}

/// 2 つの表記の違いが、送り仮名だけか(晴れ風/晴風、落とし物/落し物)。
///
/// 平仮名を除いた残り(漢字・カタカナ・記号)が同じなら送り仮名だけの違いとみなす。かなを漢字にする違い
/// (なる/鳴る、つきます/着きます)は AI が直すことが多いので含めない(開発セットで確かめた、2026-12-08)。
pub fn notation_only(a: &str, b: &str) -> bool {
    if a == b {
        return false;
    }
    let strip =
        |s: &str| -> String { s.chars().filter(|c| !('ぁ'..='ゖ').contains(c)).collect() };
    let (x, y) = (strip(a), strip(b));
    !x.is_empty() && x == y
}

/// 前の文がないとき、AI の 1 番目と辞書の 1 番目(`incumbent`)の点数の差が、決めた差より小さければ、
/// 辞書の 1 番目を先頭に戻す。戻したら `true`。`scores` は `ranked` と同じ順。
/// `margins` は(別の語のとき、書き方だけ違うとき)。
pub fn keep_incumbent(
    ranked: &mut Vec<(String, i64)>,
    scores: &mut Vec<f32>,
    incumbent: &str,
    margins: (f32, f32),
) -> bool {
    if ranked.len() != scores.len() || ranked.is_empty() || ranked[0].0 == incumbent {
        return false;
    }
    let Some(pos) = ranked.iter().position(|(s, _)| s == incumbent) else {
        return false;
    };
    let margin = if notation_only(&ranked[0].0, incumbent) {
        margins.1
    } else {
        margins.0
    };
    if margin <= 0.0
        || !scores[0].is_finite()
        || !scores[pos].is_finite()
        || scores[0] - scores[pos] >= margin
    {
        return false;
    }
    let item = ranked.remove(pos);
    ranked.insert(0, item);
    let score = scores.remove(pos);
    scores.insert(0, score);
    true
}

/// 同音の字の組で、AI(zenz と判定役の両方)が手がかりのない文でも片方へ寄りすぎるもの(2026-12-12)。
///
/// 「これは直ってないよ」「まだ直ってない」「もう直った？」を AI は「治」にする(差 2〜3.6)。病気・怪我の文
/// (風邪が治った、咳が治らない、傷が治った)では「治」の差は 4.1〜10。今の文と、前の文脈のうち最後の区切り
/// より後ろ(同じ文)に手がかりの語がないときだけ、`to` の字の文に `bias` を足す。前の文脈の別の文
/// (「歯医者に行く　これは…」の「歯医者」)では足すのをやめない。
pub struct HomophoneBias {
    pub from: char,
    pub to: char,
    pub cues: &'static [&'static str],
    pub bias: f32,
}

pub const HOMOPHONE_BIASES: &[HomophoneBias] = &[HomophoneBias {
    from: '治',
    to: '直',
    cues: &[
        "病",
        "風邪",
        "カゼ",
        "怪我",
        "ケガ",
        "傷",
        "キズ",
        "咳",
        "熱",
        "痛",
        "症",
        "医",
        "薬",
        "骨折",
        "捻挫",
        "喉",
        "腫",
        "炎",
        "アレルギー",
        "肌",
        "歯",
        "湿疹",
        "体調",
        "火傷",
        "やけど",
        "治療",
        "鼻水",
        "下痢",
        "便秘",
        "頭痛",
        "腹痛",
        "腰痛",
        "癌",
        "がん",
    ],
    bias: 5.0,
}];

/// 前の文脈のうち、最後の文の区切り(。！？・改行・空白)より後ろ。
fn same_sentence_context(left: &str) -> &str {
    match left.char_indices().rev().find(|(_, c)| {
        matches!(
            c,
            '。' | '！' | '？' | '!' | '?' | '\n' | '\r' | '　' | ' ' | '．'
        )
    }) {
        Some((i, c)) => &left[i + c.len_utf8()..],
        None => left,
    }
}

/// `HOMOPHONE_BIASES` を当てて並べ直す。足したら `true`。`scores` は `ranked` と同じ順。
pub fn apply_homophone_bias(
    ranked: &mut Vec<(String, i64)>,
    scores: &mut Vec<f32>,
    left_context: &str,
) -> bool {
    if ranked.len() != scores.len() || ranked.len() < 2 {
        return false;
    }
    let tail = same_sentence_context(left_context);
    let mut changed = false;
    for b in HOMOPHONE_BIASES {
        if b.cues.iter().any(|c| tail.contains(c)) {
            continue;
        }
        for i in 0..ranked.len() {
            let surface = &ranked[i].0;
            if !scores[i].is_finite() || b.cues.iter().any(|c| surface.contains(c)) {
                continue;
            }
            let chars: Vec<char> = surface.chars().collect();
            // 1 か所だけ `from` に替えた文が候補にあるとき(同じ読みの同音の語)だけ足す。
            let paired = chars.iter().enumerate().any(|(at, &c)| {
                c == b.to && {
                    let swapped: String = chars
                        .iter()
                        .enumerate()
                        .map(|(j, &d)| if j == at { b.from } else { d })
                        .collect();
                    ranked.iter().any(|(t, _)| *t == swapped)
                }
            });
            if paired {
                scores[i] += b.bias;
                changed = true;
            }
        }
    }
    if changed {
        let mut order: Vec<usize> = (0..ranked.len()).collect();
        order.sort_by(|&x, &y| {
            scores[y]
                .partial_cmp(&scores[x])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let r: Vec<(String, i64)> = order.iter().map(|&i| ranked[i].clone()).collect();
        let sc: Vec<f32> = order.iter().map(|&i| scores[i]).collect();
        *ranked = r;
        *scores = sc;
    }
    changed
}

/// 前の文がないとき、AI が辞書(Mozc)の 1 番目を変えたら、辞書の 1 番目を候補の 2 番目に置く(カード 99)。
///
/// 前の文がない単語(ひょうけつ → 票決/氷結、ほうしょうりゅう → 宝生流/豊昇龍)は、どちらとも取れて、AI の点数でも
/// 辞書のコストでも、直すもの(侍ジャパン・等々力渓谷)と壊すものを分けられなかった
/// (docs/verification/ai-override-20261208.md)。1 番目は AI のままにし、外れたときに Space 1 回で辞書の答えに届くようにする。
/// 動かしたら `true`。`scores` は `ranked` と同じ順。
pub fn incumbent_second(
    ranked: &mut Vec<(String, i64)>,
    scores: &mut Vec<f32>,
    incumbent: &str,
) -> bool {
    if ranked.len() != scores.len() || ranked.len() < 3 || ranked[0].0 == incumbent {
        return false;
    }
    let Some(pos) = ranked.iter().position(|(s, _)| s == incumbent) else {
        return false;
    };
    if pos <= 1 {
        return false;
    }
    let item = ranked.remove(pos);
    ranked.insert(1, item);
    let score = scores.remove(pos);
    scores.insert(1, score);
    true
}

/// 表記の半角の記号を、読みにある書き方(全角)に合わせる。
///
/// Mozc は読み(入力中の文字)の記号の書き方をそのまま変換の結果に使う(既定の「前回の書き方」は、
/// 選んだことがなければ変えない)。Rust の辞書や AI の生成は「（」を「(」にすることがあるので、読みに全角の
/// 記号があって同じ半角の記号がないときだけ全角に戻す。英数字は変えない。
pub fn symbols_like_reading(surface: &str, reading: &str) -> String {
    if !surface.chars().any(|c| c.is_ascii_punctuation()) {
        return surface.to_owned();
    }
    surface
        .chars()
        .map(|c| {
            if !c.is_ascii_punctuation() || reading.contains(c) {
                return c;
            }
            match char::from_u32(c as u32 + 0xFEE0) {
                Some(w) if reading.contains(w) => w,
                _ => c,
            }
        })
        .collect()
}

/// 採点器が採点する先頭の `window` 件に、外から渡す文が入るように並べる(ADR 0093 の段 2)。
///
/// 外の文(Mozc の文など)をラティスの候補の後ろに置くと、採点器が先頭の数件しか採点しないとき、
/// 一度も採点されずに最下位になる。外の文には窓の半分までを譲り、残りをラティスの上位に使う。
/// 外の文がなければ `lattice` のまま(Rust だけの評価の数値は変わらない)。
pub fn place_extras(
    lattice: &[(String, i64)],
    extras: Vec<(String, i64)>,
    window: usize,
) -> Vec<(String, i64)> {
    let keep = extras.len().min(window / 2);
    let lattice_head = window.saturating_sub(keep).min(lattice.len());
    let mut out = Vec::with_capacity(lattice.len() + extras.len());
    out.extend_from_slice(&lattice[..lattice_head]);
    out.extend(extras);
    out.extend_from_slice(&lattice[lattice_head..]);
    out
}

/// 表記と、その文節・出どころ。
type Known = (String, Vec<(usize, String)>, Source);

/// 文を選ぶもの。採点器はスレッドをまたげないことがあるので、別のスレッドから使うときは
/// [`EngineHandle`] に入れる。
pub struct Engine {
    dict: Arc<Dictionary>,
    scorer: Option<Box<dyn Scorer>>,
    weights: ScoreWeights,
    k: usize,
    user_history: Option<Arc<ContextHistory>>,
    typo: Option<TypoFixer>,
    english: Option<EnglishFixer>,
    /// カタカナ → 英語の表(カタカナの見直しに使う)。
    katakana_english: Option<std::sync::Arc<asteria_dict::EnglishLexicon>>,
    /// mitsume の変換(候補の出どころを足す。試作、環境変数があるときだけ)。
    mitsume: Option<mitsume::Mitsume>,
}

impl Engine {
    /// `scorer` が `None` なら AI なし(ラティスの順)。
    pub fn new(
        dict: Arc<Dictionary>,
        scorer: Option<Box<dyn Scorer>>,
        weights: ScoreWeights,
        k: usize,
    ) -> Self {
        Self {
            dict,
            scorer,
            weights,
            k,
            user_history: None,
            // ASTERIA_ENGINE_TYPO=0 で打ち間違いを直さない(比べるため)。
            typo: (std::env::var("ASTERIA_ENGINE_TYPO").as_deref() != Ok("0"))
                .then(TypoFixer::default),
            // ASTERIA_ENGINE_ENGLISH=0 で英語の名前を試さない(比べるため)。
            english: (std::env::var("ASTERIA_ENGINE_ENGLISH").as_deref() != Ok("0"))
                .then(EnglishFixer::default),
            katakana_english: None,
            mitsume: mitsume::Mitsume::from_env(),
        }
    }

    /// mitsume の変換を使う(GPU のない PC では、採点器の代わりに mitsume の 1 番目を答えにする)。
    #[must_use]
    pub fn with_mitsume(mut self, mitsume: Option<mitsume::Mitsume>) -> Self {
        if mitsume.is_some() {
            self.mitsume = mitsume;
        }
        self
    }

    /// mitsume を使っているか。
    pub fn has_mitsume(&self) -> bool {
        self.mitsume.is_some()
    }

    /// 英単語の一覧(KotoriEnglish.tsv)を英語の名前の判定に足す。
    #[must_use]
    pub fn with_english_lexicon(mut self, lexicon: asteria_dict::EnglishLexicon) -> Self {
        self.katakana_english = Some(std::sync::Arc::new(lexicon.clone()));
        self.english = self.english.take().map(|e| e.with_lexicon(lexicon));
        self
    }

    /// 利用者の文脈の学習。採点器の [`HistoryScorer`] に同じものを渡しておくと、学習が次の選択に効く。
    #[must_use]
    pub fn with_user_history(mut self, history: Arc<ContextHistory>) -> Self {
        self.user_history = Some(history);
        self
    }

    pub fn has_scorer(&self) -> bool {
        self.scorer.is_some()
    }

    /// 読みと前後の文から文の候補を良い順に返す。
    pub fn choose(&mut self, req: &ChooseRequest, cancel: &CancelToken) -> ChooseResult {
        // ASTERIA_ENGINE_TIME があれば、段ごとの時間を標準エラーに出す(待ちの内訳を調べる、2026-12-02)。
        let timing = std::env::var_os("ASTERIA_ENGINE_TIME").is_some();
        let t0 = std::time::Instant::now();
        let reading = hira_to_kata(&req.reading);
        let reading_len = reading.chars().count();
        // mitsume の変換は CPU で 10〜100 ms かかるので、ラティスを作る間に別のスレッドで回す。
        let mitsume_hira = asteria_common::kana::kata_to_hira(&reading);
        let mitsume_job = self.mitsume.take().map(|mut m| {
            let ctx = req.left_context.clone();
            std::thread::spawn(move || {
                let got = m.convert(&ctx, &mitsume_hira);
                (m, got)
            })
        });
        let mut lattice = Lattice::new(Config::default());
        lattice.set_reading(&self.dict, &reading);
        // AI なしは上位 10 件だけ(評価の `evaluate_item` と同じ件数。件数で境界の違う文の混ざり方が変わる)。
        let n = if self.scorer.is_some() {
            TOP.max(self.k)
        } else {
            TOP
        };
        let hyps = generate_multi_boundary_sentences(&lattice, &self.dict, n);

        // 表記 → (文節, 出どころ)。同じ表記は先に出たものを使う(ラティスが先)。
        let mut known: Vec<Known> = Vec::new();
        let mut lattice_cands: Vec<(String, i64)> = Vec::with_capacity(hyps.len());
        for h in hyps {
            let surface = h.surface();
            if known.iter().any(|(s, _, _)| *s == surface) {
                continue;
            }
            known.push((surface.clone(), h.segments, Source::Lattice));
            lattice_cands.push((surface, h.cost));
        }
        let head_len = if self.scorer.is_some() {
            self.k.min(lattice_cands.len())
        } else {
            0
        };
        let base_cost = lattice_cands.first().map_or(0, |c| c.1);
        let mut extras: Vec<(String, i64)> = Vec::new();
        for e in &req.extra {
            let surface = e.surface();
            if surface.is_empty() || known.iter().any(|(s, _, _)| *s == surface) {
                continue;
            }
            known.push((surface.clone(), e.segments.clone(), Source::Extra));
            extras.push((surface, base_cost));
        }
        let mut mitsume_top: Option<String> = None;
        if let Some(job) = mitsume_job {
            let (m, got) = match job.join() {
                Ok((m, got)) => (Some(m), got),
                Err(_) => (None, Vec::new()),
            };
            self.mitsume = m;
            mitsume_top = got.first().cloned().filter(|s| !s.is_empty());
            // mitsume の 1 番目が辞書の文の下の方(AI が採点しない所)にあるときは、採点する所へ足す。
            if let Some(top) = &mitsume_top {
                let in_head = lattice_cands[..head_len].iter().any(|(s, _)| s == top)
                    || extras.iter().any(|(s, _)| s == top);
                if !in_head && known.iter().any(|(s, _, _)| s == top) {
                    extras.push((top.clone(), base_cost));
                }
            }
            for surface in got {
                if surface.is_empty() || known.iter().any(|(s, _, _)| *s == surface) {
                    continue;
                }
                known.push((
                    surface.clone(),
                    vec![(reading_len, surface.clone())],
                    Source::Generated,
                ));
                extras.push((surface, base_cost));
            }
        }
        let window = self
            .scorer
            .as_ref()
            .and_then(|s| s.scored_window())
            .unwrap_or(usize::MAX);
        let head = place_extras(&lattice_cands[..head_len], extras, window);
        let tail: Vec<(String, i64)> = lattice_cands[head_len..].to_vec();

        let t_lattice = t0.elapsed();
        let typed: String = req
            .keys
            .iter()
            .map(|k| k.key.as_str())
            .collect::<String>()
            .to_ascii_lowercase();
        // 打ち間違いの直しの候補(CPU だけ)は、AI で文を選び直している間(GPU)に別のスレッドで作る。
        // 打ってすぐ Space を押すと、直しの候補作りが Space の後の待ちに 70 ms ほど足されていた(2026-12-02)。
        let dict = &self.dict;
        let fixer = self
            .typo
            .as_ref()
            .filter(|_| self.scorer.is_some() && !typed.is_empty());
        // 設定で「打ち間違いを補正する」を切ったときは、直しの候補を作らない(英語の名前は直す)。
        let typo_on = crate::effort::typo_on();
        let (ranked, ai, plan) = std::thread::scope(|scope| {
            let planning = fixer
                .filter(|_| typo_on)
                .map(|f| scope.spawn(|| f.prepare(dict, &typed, &reading, cancel)));
            let (ranked, ai) = match self.scorer.as_mut() {
                // GPU のない PC(docs/adr/0096): 採点器の代わりに mitsume の 1 番目を答えにする。
                None => match &mitsume_top {
                    Some(top) => {
                        let mut r = head;
                        if let Some(pos) = r.iter().position(|(s, _)| s == top) {
                            let item = r.remove(pos);
                            r.insert(0, item);
                        }
                        (r, AiOutcome::Ranked)
                    }
                    None => (head, AiOutcome::NoScorer),
                },
                Some(_) if head.is_empty() => (head, AiOutcome::Failed),
                Some(scorer) => match rank_surfaces_scored(
                    scorer.as_mut(),
                    &self.weights,
                    &req.left_context,
                    &reading,
                    &head,
                    cancel,
                ) {
                    Some((mut r, mut scores)) => {
                        // 手がかりのない文で AI が寄りすぎる同音の字(治/直)を戻す。
                        apply_homophone_bias(&mut r, &mut scores, &req.left_context);
                        // 前の文がないときは、AI がはっきり上回らない限り辞書(Mozc)の 1 番目を残す(カード 99)。
                        if let (true, Some(first)) =
                            (req.left_context.is_empty(), req.extra.first())
                        {
                            let incumbent = first.surface();
                            let top = r.first().map(|c| c.0.clone()).unwrap_or_default();
                            let gap = r
                                .iter()
                                .position(|(s, _)| *s == incumbent)
                                .map(|p| scores[0] - scores[p]);
                            let kept =
                                keep_incumbent(&mut r, &mut scores, &incumbent, keep_margins());
                            if !kept {
                                incumbent_second(&mut r, &mut scores, &incumbent);
                            }
                            if std::env::var_os("ASTERIA_ENGINE_KEEP_DEBUG").is_some() {
                                eprintln!(
                                    "[keep] 読み={} 辞書={} AI={} 差={:?} 残した={}",
                                    reading, incumbent, top, gap, kept
                                );
                            }
                        }
                        (r, AiOutcome::Ranked)
                    }
                    None => (head, AiOutcome::Failed),
                },
            };
            let plan = planning.and_then(|h| h.join().ok().flatten());
            (ranked, ai, plan)
        });

        let t_rank = t0.elapsed();
        let mut choices = Vec::with_capacity(ranked.len() + tail.len());
        for (surface, _) in ranked.into_iter().chain(tail) {
            let (segments, source) = match known.iter().find(|(s, _, _)| *s == surface) {
                Some((_, segs, src)) => (segs.clone(), *src),
                None => (vec![(reading_len, surface)], Source::Generated),
            };
            let segments: Vec<(usize, String)> = segments
                .into_iter()
                .map(|(n, s)| (n, symbols_like_reading(&s, &reading)))
                .collect();
            let surface: String = segments.iter().map(|(_, s)| s.as_str()).collect();
            if choices.iter().any(|c: &Choice| c.surface() == surface) {
                continue;
            }
            choices.push(Choice {
                segments,
                reading: reading.clone(),
                source,
            });
        }
        // 打ったキーから、英語の名前と打ち間違いを直す(docs/adr/0093 の段 2c)。AI で並べ替えられたときだけ。
        if ai == AiOutcome::Ranked && !req.keys.is_empty() && !cancel.is_cancelled() {
            if let (Some(fixer), Some(scorer), Some(first)) =
                (self.typo.as_ref(), self.scorer.as_mut(), choices.first())
            {
                let first = first.surface();
                let english = self.english.as_ref().and_then(|e| {
                    e.fix(
                        &self.dict,
                        fixer,
                        scorer.as_mut(),
                        &typed,
                        &reading,
                        &first,
                        &req.left_context,
                        cancel,
                    )
                });
                let t_english = t0.elapsed();
                let fix = match english {
                    Some(surface) => Some((reading.clone(), surface)),
                    None => plan
                        .and_then(|p| {
                            fixer.decide(
                                p,
                                scorer.as_mut(),
                                &typed,
                                &first,
                                &req.left_context,
                                cancel,
                            )
                        })
                        .map(|f| (f.reading, f.surface)),
                };
                if timing {
                    eprintln!(
                        "[engine] chars={reading_len} lattice={:.1} rank={:.1} english={:.1} typo={:.1} fixed={}",
                        t_lattice.as_secs_f64() * 1000.0,
                        (t_rank - t_lattice).as_secs_f64() * 1000.0,
                        (t_english - t_rank).as_secs_f64() * 1000.0,
                        (t0.elapsed() - t_english).as_secs_f64() * 1000.0,
                        fix.is_some()
                    );
                }
                if let Some((fixed_reading, surface)) = fix {
                    choices.retain(|c| c.surface() != surface);
                    choices.insert(
                        0,
                        Choice {
                            segments: vec![(reading_len, surface)],
                            reading: fixed_reading,
                            source: Source::Corrected,
                        },
                    );
                }
            }
        }
        // 見直し(思考時間の 2 回目): 選んだ文の文節を 1 か所ずつ同じ読みの別の表記にした文と比べる。
        if ai == AiOutcome::Ranked && review::review_enabled() && !cancel.is_cancelled() {
            if let (Some(scorer), Some(first)) = (self.scorer.as_mut(), choices.first().cloned()) {
                let t = std::time::Instant::now();
                let reviewed = review::review(
                    &self.dict,
                    scorer.as_mut(),
                    &first.reading,
                    &first.segments,
                    &req.left_context,
                    cancel,
                );
                if timing {
                    eprintln!(
                        "[review-time] {:.1} changed={}",
                        t.elapsed().as_secs_f64() * 1000.0,
                        reviewed.is_some()
                    );
                }
                if let Some(segments) = reviewed {
                    let choice = Choice {
                        segments,
                        reading: first.reading.clone(),
                        source: first.source,
                    };
                    let surface = choice.surface();
                    choices.retain(|c| c.surface() != surface);
                    choices.insert(0, choice);
                }
            }
        }
        // Asteria: 同じ読みの語が文に何度も出るとき、前の文の語をまねたときの見直し(#372)。場所ごとに表記を選び直す。
        if ai == AiOutcome::Ranked && review::repeated_enabled() && !cancel.is_cancelled() {
            if let (Some(scorer), Some(first)) = (self.scorer.as_mut(), choices.first().cloned()) {
                let t = std::time::Instant::now();
                let surface = first.surface();
                let reviewed = review::review_repeated(
                    &self.dict,
                    scorer.as_mut(),
                    &first.reading,
                    &surface,
                    &req.left_context,
                    same_sentence_context(&req.left_context),
                    cancel,
                );
                if timing {
                    eprintln!(
                        "[repeat-time] {:.1} changed={}",
                        t.elapsed().as_secs_f64() * 1000.0,
                        reviewed.is_some()
                    );
                }
                if let Some(text) = reviewed {
                    choices.retain(|c| c.surface() != text);
                    choices.insert(
                        0,
                        Choice {
                            segments: vec![(reading_len, text)],
                            reading: first.reading.clone(),
                            source: first.source,
                        },
                    );
                }
            }
        }
        // カタカナの見直し: 1 番目の文のカタカナの語を英語にした文(クラウドフレア → Cloudflare)と比べる。
        if ai == AiOutcome::Ranked && review::katakana_enabled() && !cancel.is_cancelled() {
            if let (Some(scorer), Some(lexicon), Some(first)) = (
                self.scorer.as_mut(),
                self.katakana_english.as_ref(),
                choices.first().cloned(),
            ) {
                let surface = first.surface();
                if let Some(text) = review::review_katakana(
                    lexicon,
                    scorer.as_mut(),
                    &surface,
                    &req.left_context,
                    cancel,
                ) {
                    choices.retain(|c| c.surface() != text);
                    choices.insert(
                        0,
                        Choice {
                            segments: vec![(reading_len, text)],
                            reading: first.reading.clone(),
                            source: first.source,
                        },
                    );
                }
            }
        }
        ChooseResult { choices, ai }
    }

    /// 確定した結果を文脈の学習へ渡す(asteria-server の確定の学習と同じ手順、docs/adr/0082)。
    /// 選び直した文節がなければ何もしない。学習がなければ何もしない。
    pub fn learn(&self, reading: &str, left_context: &str, segments: &[LearnSegment]) {
        let Some(history) = &self.user_history else {
            return;
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let mut cues = cues_of(left_context, 2);
        for s in segments {
            for cue in cues_of(&s.chosen, 2) {
                if !cues.contains(&cue) {
                    cues.push(cue);
                }
            }
        }
        let mut changed_any = false;
        for s in segments {
            if s.chosen != s.first {
                changed_any = true;
                history.learn_checked(LearnSegmentRequest {
                    scope: InputScope::Default,
                    incognito: false,
                    reading: &s.reading,
                    chosen: &s.chosen,
                    rejected: &s.first,
                    cues: &cues,
                    now,
                });
            }
        }
        if changed_any {
            let sent = LearnedSentence {
                keys: segments.iter().map(|s| s.reading.clone()).collect(),
                values: segments.iter().map(|s| s.chosen.clone()).collect(),
            };
            history.learn_sentence_checked(
                InputScope::Default,
                false,
                &hira_to_kata(reading),
                left_context,
                &sent,
                now,
            );
            let _ = history.save();
        }
    }
}

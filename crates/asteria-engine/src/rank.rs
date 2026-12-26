//! 候補の並べ替え: AI の点数で並べ、点数だけでは決められない所を規則で直す。
//!
//! - [`rank_surfaces`] は、採点して並べる(評価の道具と同じ手順)。
//! - [`keep_incumbent`]・[`incumbent_second`] は、前の文がないとき、辞書の 1 番目を守る。
//! - [`apply_homophone_bias`] は、手がかりのない文で AI が片方へ寄りすぎる同音の字を戻す。
//! - [`place_extras`]・[`symbols_like_reading`] は、採点の前後の並べ方と、記号の書き方。

use asteria_lm::multi_model::is_kanji_swap;
use asteria_lm::rerank::{CancelToken, RerankRequest, Scorer};
use asteria_lm::ScoreWeights;

use crate::knobs;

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
/// 送り仮名だけ違うとき(晴れ風 → 晴風、落とし物 → 落し物)は大きくする。ただし短い読み(語だけの入力)に限る。
/// 文章では反対に AI の方が正しい(お話します → お話しします、個人情報の取扱 → 取り扱い)。開発用の 4,000 問ほどで、
/// 語は辞書が正しいもの 4・AI 0、文章は辞書 2・AI 12 だった(docs/verification/notation-in-sentences-20261223.md)。
/// 漢字の語を別の漢字の語に変えるだけのとき(古い橋で → 古い箸で)は、文章では残さない([`DEFAULT_KEEP_SWAP_MARGIN_SENTENCE`])。
/// `ASTERIA_ENGINE_KEEP_MARGIN`・`ASTERIA_ENGINE_KEEP_NOTATION_MARGIN`・`ASTERIA_ENGINE_KEEP_SWAP_MARGIN` で変えられる
/// (0 で歯止めなし。比べるため)。
pub const DEFAULT_KEEP_MARGIN: f32 = 0.3;
pub const DEFAULT_KEEP_NOTATION_MARGIN: f32 = 8.0;
/// 文章(読みが [`SENTENCE_READING`] 字以上)で、送り仮名だけ違うときの差。
pub const DEFAULT_KEEP_NOTATION_MARGIN_SENTENCE: f32 = 1.0;
/// 文章で、漢字の語を別の漢字の語に変えるだけのときの差。0 は、点の高い方をそのまま選ぶ。
///
/// どちらの語かは文の意味で決まり、辞書は文の意味を見ない。「古い箸でラーメンを食べた」は差 0.79 で通るのに、「。」を
/// 付けると差が 0.17 に縮み、辞書の「橋」へ戻っていた(#371)。開発用の問題で分かれた所を数えると、差が 1.5 未満でも
/// AI が 22、辞書が 11 で正しい(docs/verification/homophone-tie-20261226.md)。かなと漢字の書き分け(すべて/全て)は、
/// ほぼ同点では半々なので、今までどおり辞書を残す。
pub const DEFAULT_KEEP_SWAP_MARGIN_SENTENCE: f32 = 0.0;
/// 読みがこの字数以上なら、語だけの入力ではなく文章とみなす。
pub const SENTENCE_READING: usize = 10;

/// 辞書の 1 番目を変えるのに求める点数の差。違いの種類ごとに持つ。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeepMargins {
    /// 送り仮名だけ違う([`notation_only`])。
    pub notation: f32,
    /// 漢字の語を別の漢字の語に変えるだけ([`is_kanji_swap`])。
    pub swap: f32,
    /// そのほか(かなと漢字の書き分け、区切りの違う語)。
    pub other: f32,
}

impl KeepMargins {
    /// 辞書の 1 番目 `incumbent` を `top` に変えるのに要る差。
    fn between(self, top: &str, incumbent: &str) -> f32 {
        if notation_only(top, incumbent) {
            self.notation
        } else if is_kanji_swap(top, incumbent) {
            self.swap
        } else {
            self.other
        }
    }
}

/// 今の歯止めの差。`reading_len` は読みの字数。
pub(crate) fn keep_margins(reading_len: usize) -> KeepMargins {
    let (notation, swap) = if reading_len < SENTENCE_READING {
        (DEFAULT_KEEP_NOTATION_MARGIN, DEFAULT_KEEP_MARGIN)
    } else {
        (
            DEFAULT_KEEP_NOTATION_MARGIN_SENTENCE,
            DEFAULT_KEEP_SWAP_MARGIN_SENTENCE,
        )
    };
    KeepMargins {
        notation: knobs::margin("ASTERIA_ENGINE_KEEP_NOTATION_MARGIN", notation),
        swap: knobs::margin("ASTERIA_ENGINE_KEEP_SWAP_MARGIN", swap),
        other: knobs::margin("ASTERIA_ENGINE_KEEP_MARGIN", DEFAULT_KEEP_MARGIN),
    }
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
pub fn keep_incumbent(
    ranked: &mut Vec<(String, i64)>,
    scores: &mut Vec<f32>,
    incumbent: &str,
    margins: KeepMargins,
) -> bool {
    if ranked.len() != scores.len() || ranked.is_empty() || ranked[0].0 == incumbent {
        return false;
    }
    let Some(pos) = ranked.iter().position(|(s, _)| s == incumbent) else {
        return false;
    };
    let margin = margins.between(&ranked[0].0, incumbent);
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
///
/// 足す量を 4 に減らすと「まだ直ってない」、3 では「これは直ってないよ」「もう直った？」も「治」に戻る。
/// 量は変えず、手がかりの語に、かなの「けが」や体の場所を足した(「けがをした足首が、まだ完全には治っていない」、
/// docs/verification/kanji-by-meaning-20261223.md)。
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
        "けが",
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
        "かぜ",
        "ウイルス",
        "インフル",
        "コロナ",
        "膝",
        "ひざ",
        "腰",
        "肩",
        "肘",
        "足首",
        "手首",
        "筋",
        "耳",
        "鼻",
        "胃",
        "患",
        "かゆ",
        "痒",
        "ニキビ",
        "にきび",
        "二日酔い",
    ],
    bias: 5.0,
}];

/// 前の文脈のうち、最後の文の区切り(。！？・改行・空白)より後ろ。
pub(crate) fn same_sentence_context(left: &str) -> &str {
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
        sort_by_score(ranked, scores);
    }
    changed
}

/// 点数の高い順に並べ直す。
fn sort_by_score(ranked: &mut Vec<(String, i64)>, scores: &mut Vec<f32>) {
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

/// 文の頭で「事」と書く言い回し(「事」に続く部分)と、足す点数(#396)。
///
/// 前に言葉のない「こと」は、「〜すること」のような形だけの名詞ではなく「事柄」の意味なので、漢字で書く。
/// 人が書いた 51 万文でも、文の頭の「事の(真相・成り行き・運び・是非)」は 7 文とも漢字で、かなは 0 だった。
/// AI は 0.6〜2.5 の差でかなを選んでいた。
const LEADING_KOTO: &[&str] = &[
    "の次第",
    "の真相",
    "の顛末",
    "の成り行き",
    "の成行",
    "の経緯",
    "の起こり",
    "の発端",
    "の始まり",
    "の運び",
    "の本質",
    "の重大さ",
    "の深刻さ",
    "の是非",
    "の真偽",
    "は重大",
    "は急を要",
    "を荒立",
    "ここに至",
];
const LEADING_KOTO_BIAS: f32 = 4.0;

/// 文の頭の「ことの次第」「ことは重大」を「事の次第」「事は重大」にする。足したら `true`。
/// 前の言葉に続くとき(「死刑にする」+「ことの是非」)は足さない。`scores` は `ranked` と同じ順。
pub fn apply_leading_koto(
    ranked: &mut Vec<(String, i64)>,
    scores: &mut Vec<f32>,
    left_context: &str,
) -> bool {
    if ranked.len() != scores.len() || ranked.len() < 2 {
        return false;
    }
    let opens = |before: &str| {
        before
            .chars()
            .next_back()
            .map_or(true, |c| "、。，．！？「『（ 　\n\r".contains(c))
    };
    let at_head = opens(left_context);
    let mut changed = false;
    for i in 0..ranked.len() {
        if !scores[i].is_finite() {
            continue;
        }
        let surface = &ranked[i].0;
        let paired = surface.match_indices('事').any(|(at, koto)| {
            let (before, after) = (&surface[..at], &surface[at + koto.len()..]);
            let head = if before.is_empty() {
                at_head
            } else {
                opens(before)
            };
            head && LEADING_KOTO.iter().any(|tail| after.starts_with(tail)) && {
                let kana = format!("{before}こと{after}");
                ranked.iter().any(|(s, _)| *s == kana)
            }
        });
        if paired {
            scores[i] += LEADING_KOTO_BIAS;
            changed = true;
        }
    }
    if changed {
        sort_by_score(ranked, scores);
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

/// `lead` の文を、その順で先頭へ動かす。ほかの順は変えない。`ranked` にない文は飛ばす。
pub(crate) fn put_first(ranked: &mut RankedSurfaces, lead: &[String]) {
    for top in lead.iter().rev() {
        if let Some(at) = ranked.iter().position(|(s, _)| s == top) {
            ranked[..=at].rotate_right(1);
        }
    }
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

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

/// 見直しをするか。思考時間が「じっくり」のときにする(ASTERIA_ENGINE_REVIEW=1 / 0 で上書き)。調整用では打ち間違い 202 → 206/241 で
/// 外れなしだったが、判定用では差し引き 0(直った 1・外れた 1)で、Space の待ちが中央値 +16 ms。思考時間の
/// 「じっくり」の段で使う(2026-12-02)。
pub fn review_enabled() -> bool {
    crate::effort::switch("ASTERIA_ENGINE_REVIEW", crate::effort::DEEP)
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

/// Asteria: 同じ読みの別の表記がある漢字の語のうち、文の中で選び直すもの(#372)。
///
/// - 文に 2 回以上出る語(「甘いかき・新鮮なかき・花を生けたかき」が全部「牡蠣」になる)。変換用の AI は
///   文をまとめて作るので、同じ読みを場所ごとに別の表記にした文を作りにくい。
/// - 同じ文の前の部分(「、」の前で先に確定した所など)にもある語(前の文の「柿」をまねて「新鮮な柿」にする)。
///
/// 返すのは (語, 同じ読みの別の表記)。
pub fn repeated_words(
    dict: &Dictionary,
    reading: &str,
    surface: &str,
    sentence_context: &str,
) -> Vec<(String, Vec<String>)> {
    let chars: Vec<char> = reading.chars().collect();
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for i in 0..chars.len() {
        let rest: String = chars[i..].iter().collect();
        for m in dict.prefix_search(&rest) {
            // 読みが 1 文字の語(採った・取った の「と」)は、動詞の頭が多く、ここでは見ない。
            if m.reading_chars() < 2 {
                continue;
            }
            // 表記ごとに一番低いコストと、その品詞。「書き」「欠き」のように仮名が続く語の頭の字(書・欠)は、
            // 名詞としてはまれなので外す(「作ったばかりの書に花を生けた」になった。2026-12-22)。
            let all: Vec<(String, i16, u16)> = m
                .entries()
                .map(|e| (e.surface.into_owned(), e.cost, e.lid))
                .collect();
            let stems: Vec<String> = all
                .iter()
                .filter_map(|(s, _, _)| {
                    let k: String = s.chars().take_while(|c| is_kanji(*c)).collect();
                    (!k.is_empty() && k.len() < s.len()).then_some(k)
                })
                .collect();
            let mut entries: Vec<(String, i16, u16)> = Vec::new();
            for (s, cost, lid) in all {
                if !is_all_kanji(&s) || stems.contains(&s) {
                    continue;
                }
                match entries.iter_mut().find(|(t, _, _)| *t == s) {
                    Some(e) if cost < e.1 => *e = (s, cost, lid),
                    Some(_) => {}
                    None => entries.push((s, cost, lid)),
                }
            }
            if entries.len() < 2 {
                continue;
            }
            for (word, cost, lid) in &entries {
                if out.iter().any(|(w, _)| w == word) {
                    continue;
                }
                let times = surface.matches(word.as_str()).count();
                let repeated = times >= 2;
                let copied = times >= 1 && sentence_context.contains(word.as_str());
                if repeated || copied {
                    // 同じ品詞で、コストが近い語だけ(人の名前やまれな字は試さない)。
                    let mut alts: Vec<&(String, i16, u16)> = entries
                        .iter()
                        .filter(|(s, c, l)| {
                            s != word
                                && l == lid
                                && i32::from(*c) <= i32::from(*cost) + REPEAT_COST_RANGE
                        })
                        .collect();
                    alts.sort_by_key(|(_, c, _)| *c);
                    let alts = alts.into_iter().map(|(s, _, _)| s.clone()).collect();
                    out.push((word.clone(), alts));
                }
            }
        }
    }
    // 長い語を先に(「花器」の中の「花」より「花器」)。
    out.sort_by_key(|(w, _)| std::cmp::Reverse(w.chars().count()));
    out
}

fn is_kanji(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || c == '々'
}

fn is_all_kanji(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_kanji)
}

/// 同じ読みの語が何度も出る文、前の文の語をまねた文の見直しをするか。その形の文のときだけ動くので、
/// どの思考時間でもする(ASTERIA_ENGINE_REPEAT=1 / 0 で上書き)。
pub fn repeated_enabled() -> bool {
    crate::effort::switch("ASTERIA_ENGINE_REPEAT", crate::effort::FAST)
}

/// 文 `surface` の `repeated_words` の語を、出てくる場所ごとに 1 か所ずつ別の表記にした文と比べ、
/// はっきり自然なら入れ替えて繰り返す。入れ替えたら文を返す。
///
/// 前の文の語をまねた語があるときは、前の文なしで比べる(その部分だけを変換すると正しく選べる。前の文が
/// 決め手になる同音語を壊さないよう、差は普段の見直しと同じだけ要る)。
pub fn review_repeated(
    dict: &Dictionary,
    scorer: &mut dyn Scorer,
    reading: &str,
    surface: &str,
    left_context: &str,
    sentence_context: &str,
    cancel: &CancelToken,
) -> Option<String> {
    let words = repeated_words(dict, reading, surface, sentence_context);
    if words.is_empty() {
        return None;
    }
    // 「、」「。」で区切った部分ごとに、前の部分を見せずに比べる。文全体で比べると、変換用の AI は自分の作った
    // 「同じ表記を続ける文」を強く好み(別の表記にした文が 3〜17 低い。2026-12-22)、直せなかった。部分ごとに
    // 変換すると正しく選べる(「海で採れた新鮮なかきを焼き」→ 牡蠣)。
    let (surfaces, _) = clauses(surface, reading);
    let context = if surfaces.len() >= 2
        || words
            .iter()
            .any(|(w, _)| surface.matches(w.as_str()).count() < 2)
    {
        ""
    } else {
        left_context
    };
    let mut parts: Vec<Part> = surfaces.iter().map(|s| Part::new(s, &words)).collect();
    // 全部の部分の案を 1 回の採点にまとめる(待ち時間を増やさないため)。直した部分のうち、ほかにも
    // 直せる場所がある部分だけ、次の回でもう一度比べる。
    let mut active: Vec<usize> = (0..parts.len())
        .filter(|&i| !parts[i].places.is_empty())
        .collect();
    let mut changed = false;
    for _ in 0..REPEAT_MAX_ROUNDS {
        if active.is_empty() || cancel.is_cancelled() {
            break;
        }
        let mut texts: Vec<String> = Vec::new();
        let mut ranges: Vec<(usize, usize, Tries)> = Vec::new();
        // 採点する文字数に上限を置く(長い文で全部の案を比べると 0.5 秒かかった。2026-12-22)。
        let mut chars = 0usize;
        for &i in &active {
            let len = parts[i].surface.chars().count();
            let mut tries = parts[i].tries(&words);
            let room = REPEAT_MAX_CHARS.saturating_sub(chars + len) / len.max(1);
            tries.truncate(room);
            if tries.is_empty() {
                continue;
            }
            chars += len * (tries.len() + 1);
            let start = texts.len();
            texts.push(parts[i].text());
            for (k, alt) in &tries {
                texts.push(parts[i].text_with(*k, alt));
            }
            ranges.push((i, start, tries));
        }
        if ranges.is_empty() {
            break;
        }
        // 文の自然さ(LLM)で比べる。変換用の AI と LLM の和(score)では、変換用の AI の差が大きいと LLM の
        // 採点が省かれ、変換用の AI が自分で作った「同じ表記を続ける文」がそのまま勝っていた(2026-12-22)。
        // 読みは同じなので、LLM だけで比べてよい。
        let Some(lp) = scorer.lm_scores(context, &texts, cancel) else {
            break;
        };
        if lp.len() != texts.len() {
            break;
        }
        let margin = repeat_margin();
        let mut next = Vec::new();
        for (i, start, tries) in ranges {
            let base = f64::from(lp[start]);
            let mut best: Option<(f64, usize)> = None;
            for (j, &s) in lp[start + 1..start + 1 + tries.len()].iter().enumerate() {
                let s = f64::from(s);
                if s - base > margin && best.map_or(true, |(b, _)| s > b) {
                    best = Some((s, j));
                }
            }
            if std::env::var_os("ASTERIA_ENGINE_TYPO_DEBUG").is_some() {
                eprintln!(
                    "[repeat] base={base:.2} {} tries={} best={}",
                    texts[start],
                    tries.len(),
                    best.map_or(String::new(), |(s, j)| format!(
                        "{} (+{:.2})",
                        texts[start + 1 + j],
                        s - base
                    ))
                );
            }
            if let Some((_, j)) = best {
                let (k, alt) = &tries[j];
                parts[i].chosen[*k] = alt.clone();
                changed = true;
                if parts[i].places.len() >= 2 {
                    next.push(i);
                }
            }
        }
        active = next;
    }
    changed.then(|| parts.iter().map(Part::text).collect())
}

/// 1 か所だけ別の表記にする案(場所の番号, 表記)。
type Tries = Vec<(usize, String)>;

/// 見直す文(の部分)と、同じ読みの語の場所。
struct Part {
    surface: String,
    /// (開始, 終わり, words の番号)。重ならないよう、長い語から取る。
    places: Vec<(usize, usize, usize)>,
    /// 場所ごとに今選んでいる表記。
    chosen: Vec<String>,
}

impl Part {
    fn new(surface: &str, words: &[(String, Vec<String>)]) -> Self {
        let mut places: Vec<(usize, usize, usize)> = Vec::new();
        for (wi, (word, _)) in words.iter().enumerate() {
            for (at, _) in surface.match_indices(word.as_str()) {
                let end = at + word.len();
                if places.iter().all(|&(s, e, _)| end <= s || at >= e) {
                    places.push((at, end, wi));
                }
            }
        }
        places.sort_unstable();
        let chosen = places
            .iter()
            .map(|&(s, e, _)| surface[s..e].to_owned())
            .collect();
        Self {
            surface: surface.to_owned(),
            places,
            chosen,
        }
    }

    /// 1 か所だけ別の表記にする案。元の語に戻す案も入れる(別の場所を直した後で、この場所は元のほうが
    /// 合うことがある)。
    fn tries(&self, words: &[(String, Vec<String>)]) -> Tries {
        let mut tries = Vec::new();
        for (k, &(_, _, wi)) in self.places.iter().enumerate() {
            for alt in words[wi].1.iter().take(REPEAT_PER_PLACE) {
                if *alt != self.chosen[k] {
                    tries.push((k, alt.clone()));
                }
            }
            if words[wi].0 != self.chosen[k] {
                tries.push((k, words[wi].0.clone()));
            }
        }
        tries.truncate(REPEAT_MAX_TEXTS);
        tries
    }

    fn text(&self) -> String {
        self.build(None)
    }

    fn text_with(&self, k: usize, alt: &str) -> String {
        self.build(Some((k, alt)))
    }

    fn build(&self, swap: Option<(usize, &str)>) -> String {
        let mut text = String::new();
        let mut at = 0;
        for (k, &(s, e, _)) in self.places.iter().enumerate() {
            text.push_str(&self.surface[at..s]);
            match swap {
                Some((j, alt)) if j == k => text.push_str(alt),
                _ => text.push_str(&self.chosen[k]),
            }
            at = e;
        }
        text.push_str(&self.surface[at..]);
        text
    }
}

/// 文と読みを「、」「。」などの後ろで区切る。区切りの数が合わなければ区切らない。
fn clauses(surface: &str, reading: &str) -> (Vec<String>, Vec<String>) {
    let split = |s: &str| -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = String::new();
        for c in s.chars() {
            cur.push(c);
            if matches!(
                c,
                '、' | '。' | '，' | '．' | '！' | '？' | ',' | '.' | '!' | '?'
            ) {
                out.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    };
    let s = split(surface);
    let r = split(reading);
    if s.len() == r.len() {
        (s, r)
    } else {
        (vec![surface.to_owned()], vec![reading.to_owned()])
    }
}

/// 同じ読みの語の見直しで入れ替えるのに要る差(自然対数、LLM)。ASTERIA_ENGINE_REPEAT_MARGIN で変えられる。
fn repeat_margin() -> f64 {
    std::env::var("ASTERIA_ENGINE_REPEAT_MARGIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2.0)
}

/// 同じ読みの語の見直しで、場所ごとに試す別の表記の数、1 回に比べる文の数、繰り返す回数の上限。
/// かき は 柿・牡蠣・下記・夏季・火気・花器 … と多いので、普段の見直しより広く試す。
const REPEAT_PER_PLACE: usize = 12;
/// 試す別の表記のコストの幅(元の語のコスト + この値まで)。
const REPEAT_COST_RANGE: i32 = 1500;
const REPEAT_MAX_TEXTS: usize = 24;
const REPEAT_MAX_ROUNDS: usize = 4;
/// 1 回に採点する文の文字数の合計の上限。
const REPEAT_MAX_CHARS: usize = 480;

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

/// カタカナの見直しをするか。思考時間が「じっくり」のときにする(ASTERIA_ENGINE_KATAKANA=1 / 0 で上書き)。調整用のカタカナのセットは
/// 6 → 8/8 で外れなしだったが、判定用では差し引き 0(直った 1・外れた 1)で、Space の待ちが中央値 +16 ms。
/// 思考時間の「じっくり」の段で使う(2026-12-03)。
pub fn katakana_enabled() -> bool {
    crate::effort::switch("ASTERIA_ENGINE_KATAKANA", crate::effort::DEEP)
}

/// 英語にするのに要る差(自然対数)。英語の名前と同じ 2.0(ASTERIA_ENGINE_KATAKANA_MARGIN)。
fn katakana_margin() -> f64 {
    std::env::var("ASTERIA_ENGINE_KATAKANA_MARGIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2.0)
}

fn is_katakana(c: char) -> bool {
    ('\u{30a1}'..='\u{30fa}').contains(&c) || c == 'ー'
}

/// カタカナの語を、表の語に区切って英語をつなぐ(クラウドフレア → cloud + flare)。区切りは語の数が少ない順。
/// 返すのは書き方の候補: 表にそのままある英語、つないだ小文字、先頭だけ大文字、語ごとに大文字。
pub fn katakana_english_candidates(
    lexicon: &asteria_dict::EnglishLexicon,
    katakana: &str,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in lexicon.english_for_katakana(katakana).iter().take(2) {
        if e.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-')
        {
            out.push(e.clone());
        }
    }
    let chars: Vec<char> = katakana.chars().collect();
    let n = chars.len();
    // best[p] = chars[..p] を区切った英語の並び(語の数がいちばん少ないもの)。各語は 2 文字以上。
    let mut best: Vec<Option<Vec<String>>> = vec![None; n + 1];
    best[0] = Some(Vec::new());
    for p in 0..n {
        let Some(prefix) = best[p].clone() else {
            continue;
        };
        for q in (p + 2)..=n {
            let piece: String = chars[p..q].iter().collect();
            let Some(word) = lexicon
                .english_for_katakana(&piece)
                .iter()
                .find(|w| w.bytes().all(|b| b.is_ascii_alphabetic()))
            else {
                continue;
            };
            let mut next = prefix.clone();
            next.push(word.to_ascii_lowercase());
            if best[q].as_ref().map_or(true, |b| next.len() < b.len()) {
                best[q] = Some(next);
            }
        }
    }
    if let Some(words) = best[n].clone().filter(|w| w.len() >= 2) {
        let cap = |w: &str| -> String {
            let mut c = w.chars();
            c.next()
                .map(|h| h.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        };
        let joined = words.concat();
        out.push(joined.clone());
        out.push(cap(&joined));
        out.push(words.iter().map(|w| cap(w)).collect::<String>());
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|t| seen.insert(t.clone()));
    out
}

/// 1 番目の文 `surface` のカタカナの語(3 文字以上)を英語にした文が、はっきり自然ならその文を返す。
pub fn review_katakana(
    lexicon: &asteria_dict::EnglishLexicon,
    scorer: &mut dyn Scorer,
    surface: &str,
    left_context: &str,
    cancel: &CancelToken,
) -> Option<String> {
    let chars: Vec<char> = surface.chars().collect();
    let mut texts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !is_katakana(chars[i]) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < chars.len() && is_katakana(chars[j]) {
            j += 1;
        }
        if j - i >= 3 {
            let run: String = chars[i..j].iter().collect();
            let before: String = chars[..i].iter().collect();
            let after: String = chars[j..].iter().collect();
            for english in katakana_english_candidates(lexicon, &run) {
                texts.push(format!("{before}{english}{after}"));
            }
        }
        i = j;
    }
    texts.truncate(MAX_TEXTS);
    if texts.is_empty() || cancel.is_cancelled() {
        return None;
    }
    let mut all = vec![surface.to_owned()];
    all.extend(texts.iter().cloned());
    let lp = scorer.lm_scores(left_context, &all, cancel)?;
    if lp.len() != all.len() {
        return None;
    }
    let base = f64::from(lp[0]);
    let mut best: Option<(f64, usize)> = None;
    for (k, &s) in lp.iter().enumerate().skip(1) {
        let s = f64::from(s);
        if s - base > katakana_margin() && best.map_or(true, |(b, _)| s > b) {
            best = Some((s, k));
        }
    }
    if std::env::var_os("ASTERIA_ENGINE_TYPO_DEBUG").is_some() {
        eprintln!(
            "[katakana] base={base:.2} {surface} tries={} best={}",
            texts.len(),
            best.map_or(String::new(), |(s, k)| format!(
                "{} (+{:.2})",
                all[k],
                s - base
            ))
        );
    }
    best.map(|(_, k)| all[k].clone())
}

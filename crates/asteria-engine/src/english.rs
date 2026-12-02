//! ローマ字のまま打った英語の名前(docs/adr/0080 の C++ の `FindEnglishWord` と同じ考え)。
//!
//! 打ったキーの中から、英語の名前の一覧(製品名など)や英単語の一覧にある綴りを左から探し、そこだけ英語にした
//! 文を作る。日本語の部分はラティスの 1 位。前の文に続く文としての自然さ(LLM)で、今の 1 番目より
//! はっきり自然なときだけ選ぶ。英語にする所のかなが日本語の語として辞書にあるとき(sake → さけ)は、
//! 製品名などの一覧の語でなければ試さない。

use asteria_dict::{Dictionary, EnglishLexicon};
use asteria_lattice::{generate_multi_boundary_sentences, Config, Lattice, RomajiEnglishLookup};
use asteria_lm::rerank::{CancelToken, Scorer};

use crate::typo::TypoFixer;

const MIN_LETTERS: usize = 3;
const MAX_LETTERS: usize = 24;
const MAX_HITS: usize = 4;
/// 一覧にない英語(打ったキーをそのまま英字にした文)の減点(自然対数)。
const FREE_PENALTY: f64 = 1.0;

/// 英語の名前を見つける道具。
pub struct EnglishFixer {
    lookup: RomajiEnglishLookup,
    /// 選ぶのに要る差(自然対数)。C++ の既定と同じ 2.0。
    pub margin: f64,
}

impl Default for EnglishFixer {
    fn default() -> Self {
        Self {
            lookup: RomajiEnglishLookup::default(),
            margin: std::env::var("ASTERIA_ENGINE_ENGLISH_MARGIN")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(2.0),
        }
    }
}

struct Span {
    begin: usize,
    end: usize,
    word: String,
}

impl EnglishFixer {
    /// 英単語の一覧(KotoriEnglish.tsv の形)を足す。
    #[must_use]
    pub fn with_lexicon(mut self, lexicon: EnglishLexicon) -> Self {
        self.lookup = self.lookup.with_lexicon(lexicon);
        self
    }

    fn spans(&self, dict: &Dictionary, kana: &TypoFixer, keys: &str, reading: &str) -> Vec<Span> {
        let n = keys.len();
        let mut spans = Vec::new();
        let mut i = 0;
        while i + MIN_LETTERS <= n && spans.len() < MAX_HITS {
            let mut hit = None;
            for len in (MIN_LETTERS..=MAX_LETTERS.min(n - i)).rev() {
                let part = &keys[i..i + len];
                let Some((word, name)) = self.lookup.find(part) else {
                    continue;
                };
                // 前の部分は、打った読みの先頭とそのまま合うこと(日本語の語の途中から英語にしない)。
                let before = if i == 0 {
                    Some(String::new())
                } else {
                    kana.reading_of(&keys[..i])
                };
                let Some(before) = before else { continue };
                if !reading.starts_with(&before) {
                    continue;
                }
                if !name {
                    if let Some(r) = kana.reading_of(part) {
                        if dict.lookup(&r).is_some() {
                            continue;
                        }
                    }
                    // 一般の英単語は、かなの区切りで終わるときだけ(handout が「はんどうたい」の「た」の
                    // 途中で切れて「handoutクィ不足」になった)。製品名などの一覧の語は問わない。
                    match kana.reading_of(&keys[..i + len]) {
                        Some(r) if reading.starts_with(&r) => {}
                        _ => continue,
                    }
                }
                hit = Some(Span {
                    begin: i,
                    end: i + len,
                    word,
                });
                break;
            }
            match hit {
                Some(s) => {
                    i = s.end;
                    spans.push(s);
                }
                None => i += 1,
            }
        }
        spans
    }

    /// 今の 1 番目 `chosen` より、英語にした文がはっきり自然なら返す。
    #[allow(clippy::too_many_arguments)]
    pub fn fix(
        &self,
        dict: &Dictionary,
        kana: &TypoFixer,
        scorer: &mut dyn Scorer,
        keys: &str,
        reading: &str,
        chosen: &str,
        left_context: &str,
        cancel: &CancelToken,
    ) -> Option<String> {
        if !keys.is_ascii() || keys.len() < MIN_LETTERS {
            return None;
        }
        let spans = self.spans(dict, kana, keys, reading);
        // 一覧にない英語(stemstudio・iloveyou)。ローマ字として読めないキーが残るときだけ試す(2026-12-02)。
        let free = free_english(kana, keys, reading);
        if spans.is_empty() && free.is_empty() {
            return None;
        }
        let japanese = |part: &str| -> Option<String> {
            if part.is_empty() {
                return Some(String::new());
            }
            let r = kana.reading_of(part)?;
            let mut lattice = Lattice::new(Config::default());
            lattice.set_reading(dict, &r);
            generate_multi_boundary_sentences(&lattice, dict, 1)
                .into_iter()
                .next()
                .map(|h| h.surface())
        };
        // 1 語ずつと、すべての語(2 語以上のとき)。
        let mut hypotheses: Vec<Vec<&Span>> = spans.iter().map(|s| vec![s]).collect();
        if spans.len() > 1 {
            hypotheses.push(spans.iter().collect());
        }
        let mut texts: Vec<String> = Vec::new();
        for hyp in hypotheses {
            let mut text = String::new();
            let mut at = 0;
            let mut ok = true;
            for s in &hyp {
                match japanese(&keys[at..s.begin]) {
                    Some(p) => text.push_str(&p),
                    None => ok = false,
                }
                text.push_str(&s.word);
                at = s.end;
            }
            match japanese(&keys[at..]) {
                Some(p) => text.push_str(&p),
                None => ok = false,
            }
            if ok && text != chosen && !texts.contains(&text) {
                texts.push(text);
            }
        }
        // ここまでが一覧の語。ここから後ろは一覧にない英語(少し減点する)。
        let listed = texts.len();
        let japanese_all = |part: &str| japanese(part);
        for (before, word, after) in &free {
            let (Some(b), Some(a)) = (japanese_all(before), japanese_all(after)) else {
                continue;
            };
            let text = format!("{b}{word}{a}");
            if text != chosen && !texts.contains(&text) {
                texts.push(text);
            }
        }
        if texts.is_empty() || cancel.is_cancelled() {
            return None;
        }
        let mut all = texts.clone();
        all.push(chosen.to_owned());
        let lp = scorer.lm_scores(left_context, &all, cancel)?;
        if lp.len() != all.len() {
            return None;
        }
        let base = f64::from(*lp.last()?);
        // 一覧にない英語は FREE_PENALTY だけ減点し、同じくらいなら一覧の語(GitHub)を選ぶ。同点は先のもの。
        let mut best: Option<(&String, f64)> = None;
        for (i, (t, s)) in texts.iter().zip(&lp).enumerate() {
            let s = f64::from(*s) - if i >= listed { FREE_PENALTY } else { 0.0 };
            if best.map_or(true, |(_, b)| s > b) {
                best = Some((t, s));
            }
        }
        let (best, score) = best?;
        if std::env::var_os("ASTERIA_ENGINE_TYPO_DEBUG").is_some() {
            eprintln!(
                "[english] keys={keys} best={best} gain={:.2} chosen={chosen}",
                score - base
            );
        }
        // 英字の大文字と小文字だけが違う(chrome → Chrome)なら、点の差を問わず正しい表記にする。
        let case_only = best.eq_ignore_ascii_case(chosen);
        (score - base >= self.margin || case_only).then(|| best.clone())
    }
}

/// ローマ字として読めないキーが残る(sてmsつぢお)か、日本語ではまず打たないかな(いぉ)があるときに、打ったキーを
/// 英字のまま残す候補を作る。(前の日本語のキー, 英字, 後ろの日本語のキー) の組。英字は打ったまま(小文字)と、
/// 英単語に区切れるなら単語の間を空けたもの(I love you)。前後の日本語は、かなの区切りで分ける。
fn free_english(kana: &TypoFixer, keys: &str, reading: &str) -> Vec<(String, String, String)> {
    let n = keys.len();
    if n < MIN_LETTERS || !keys.bytes().all(|b| b.is_ascii_lowercase()) {
        return Vec::new();
    }
    let raw = kana.raw_reading_of(keys);
    let _ = reading;
    if !odd_reading(&raw) {
        return Vec::new();
    }
    // かなの区切り: そこまでのキーの読みが、全体の読みの先頭とそのまま合う所。
    let mut cuts = vec![0];
    for p in 1..n {
        let r = kana.raw_reading_of(&keys[..p]);
        if !r.is_empty() && raw.starts_with(&r) && raw[r.len()..].chars().next().is_some() {
            // 次のキーから読み直しても同じになる所だけ(子音の途中で切らない)。
            let rest = kana.raw_reading_of(&keys[p..]);
            if format!("{r}{rest}") == raw {
                cuts.push(p);
            }
        }
    }
    cuts.push(n);
    let mut out: Vec<(String, String, String)> = Vec::new();
    for (i, &a) in cuts.iter().enumerate() {
        for &b in &cuts[i + 1..] {
            if b - a < MIN_LETTERS || b - a > MAX_LETTERS {
                continue;
            }
            let word = &keys[a..b];
            // 英字にする所に、読めないキーか日本語では打たないかながあること。前後は日本語として読めること。
            let word_raw = kana.raw_reading_of(word);
            if !odd_reading(&word_raw) {
                continue;
            }
            // キーを 1 か所直せばかなになるなら、打ち間違い(mitsumroisho)。英字にせず、打ち間違いの直しに任せる
            // (これがないと調整用の打ち間違い 202 → 187 に外れた、2026-12-02)。
            if word_raw.chars().any(|c| c.is_ascii_alphabetic())
                && !kana.hypotheses(word, &word_raw).is_empty()
            {
                continue;
            }
            if (a > 0 && kana.reading_of(&keys[..a]).is_none())
                || (b < n && kana.reading_of(&keys[b..]).is_none())
            {
                continue;
            }
            let (before, after) = (keys[..a].to_owned(), keys[b..].to_owned());
            let spaced = split_english_words(word);
            // 読めないキーが残らず、日本語では打たないかなだけのときは、よく使う英単語に区切れるもの(iloveyou)だけ。
            // かなだけの打ち間違い(yegami → yえがみ、lansen → ぁんせん)を英字にしない(判定用で 2 問外れた)。
            let leftover = word_raw.chars().any(|c| c.is_ascii_alphabetic());
            if !leftover && spaced.is_none() {
                continue;
            }
            out.push((before.clone(), word.to_owned(), after.clone()));
            if let Some(spaced) = spaced {
                out.push((before, spaced, after));
            }
        }
    }
    out.truncate(8);
    out
}

/// 読みに、残った英字か、日本語ではまず打たないかな(母音のあとの小さい母音: いぉ・あぇ)があるか。
fn odd_reading(raw: &str) -> bool {
    let mut prev: Option<char> = None;
    for c in raw.chars() {
        if c.is_ascii_alphabetic() {
            return true;
        }
        let small_vowel = matches!(
            c,
            'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ'
        );
        if small_vowel {
            let after_vowel = prev.map_or(true, |p| {
                matches!(
                    p,
                    'あ' | 'い' | 'う' | 'え' | 'お' | 'ア' | 'イ' | 'ウ' | 'エ' | 'オ'
                )
            });
            if after_vowel {
                return true;
            }
        }
        prev = Some(c);
    }
    false
}

/// よく使う短い英単語(単語の間を空けた候補を作るため)。
const COMMON_WORDS: &[&str] = &[
    "a",
    "i",
    "me",
    "my",
    "you",
    "your",
    "we",
    "he",
    "she",
    "it",
    "they",
    "love",
    "like",
    "is",
    "am",
    "are",
    "the",
    "this",
    "that",
    "and",
    "or",
    "of",
    "to",
    "in",
    "on",
    "for",
    "with",
    "from",
    "good",
    "nice",
    "thank",
    "thanks",
    "sorry",
    "please",
    "hello",
    "hi",
    "hey",
    "bye",
    "yes",
    "no",
    "ok",
    "so",
    "do",
    "not",
    "all",
    "go",
    "see",
    "new",
    "big",
    "best",
    "happy",
    "birthday",
    "merry",
    "christmas",
    "good",
    "morning",
    "night",
    "time",
    "game",
    "over",
    "just",
    "now",
    "here",
    "there",
    "what",
    "why",
    "how",
    "who",
    "can",
    "will",
    "be",
    "have",
    "get",
    "make",
    "want",
    "need",
    "know",
    "think",
    "lol",
    "wow",
    "cool",
    "fun",
    "life",
    "world",
    "day",
    "home",
    "work",
    "team",
    "next",
];

/// 英字を、よく使う英単語だけに区切れるなら単語の間を空けて返す(iloveyou → I love you)。2 語以上のときだけ。
fn split_english_words(word: &str) -> Option<String> {
    let n = word.len();
    // best[p] = word[..p] を区切った単語の数がいちばん少ない区切り方
    let mut best: Vec<Option<Vec<&str>>> = vec![None; n + 1];
    best[0] = Some(Vec::new());
    for p in 0..n {
        let Some(prefix) = best[p].clone() else {
            continue;
        };
        for w in COMMON_WORDS {
            if word[p..].starts_with(w) {
                let q = p + w.len();
                let mut next = prefix.clone();
                next.push(w);
                if best[q].as_ref().map_or(true, |b| next.len() < b.len()) {
                    best[q] = Some(next);
                }
            }
        }
    }
    let words = best[n].clone()?;
    if words.len() < 2 {
        return None;
    }
    let mut text: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    for w in &mut text {
        if w == "i" {
            *w = "I".to_owned();
        }
    }
    if let Some(first) = text.first_mut() {
        let mut c = first.chars();
        if let Some(h) = c.next() {
            *first = h.to_ascii_uppercase().to_string() + c.as_str();
        }
    }
    Some(text.join(" "))
}

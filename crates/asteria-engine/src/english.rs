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
        if spans.is_empty() {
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
        let (best, score) = texts
            .iter()
            .zip(&lp)
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(t, s)| (t, f64::from(*s)))?;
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

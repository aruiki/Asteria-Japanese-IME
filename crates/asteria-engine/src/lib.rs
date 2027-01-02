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

mod alone;
mod choose;
mod closing;
pub mod effort;
mod kana_keys;
mod knobs;
pub mod mitsume;
mod mixed;
pub mod numerals;
mod phrases;
mod predict;
mod proofread;
mod rank;
mod repeat;
pub(crate) mod review;
mod rewrite;
mod same_run;
mod sayings;
mod scorer;
mod short;
mod spelling;
mod typo;
mod usual;
mod worker;

#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use asteria_dict::Dictionary;
use asteria_learn::{cues_of, ContextHistory, LearnSegmentRequest, LearnedSentence};
use asteria_lm::rerank::{CancelToken, Scorer};
use asteria_lm::ScoreWeights;
use asteria_proto::ipc::InputScope;

pub use asteria_common::kana::hira_to_kata;
pub use mixed::{EnglishWords, Word};
pub use predict::{Learned, Predicted};
pub use proofread::Trial;
pub use rank::{
    apply_homophone_bias, incumbent_second, keep_incumbent, notation_only, place_extras,
    rank_surfaces, rank_surfaces_scored, symbols_like_reading, HomophoneBias, KeepMargins,
    RankedSurfaces, DEFAULT_KEEP_MARGIN, DEFAULT_KEEP_NOTATION_MARGIN, HOMOPHONE_BIASES,
};
pub use scorer::{
    open_scorer, open_scorer_nonblocking, HistoryScorer, ScorerOptions, CONTEXT_HISTORY_MARGIN,
};
pub use typo::{Guess, Hypothesis, Kind, TypoFix, TypoFixer, TypoPlan};
pub use worker::{
    idle_unload_duration, parse_idle_unload_secs, reset_idle_unload_override, set_idle_unload_secs,
    ChooseError, EngineHandle, EngineStatus, ManagedScorer, ScorerLoadFn,
    DEFAULT_LOAD_RETRY_COOLDOWN, MIN_SYNC_LOAD_BUDGET,
};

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

/// 文を選ぶもの。採点器はスレッドをまたげないことがあるので、別のスレッドから使うときは
/// [`EngineHandle`] に入れる。
pub struct Engine {
    dict: Arc<Dictionary>,
    scorer: Option<Box<dyn Scorer>>,
    weights: ScoreWeights,
    k: usize,
    user_history: Option<Arc<ContextHistory>>,
    /// 打ち間違いと、日本語に混ぜて打った英単語の直し。
    typo: Option<TypoFixer>,
    /// カタカナ → 英語の表(カタカナの見直しに使う)。
    katakana_english: Option<Arc<asteria_dict::EnglishLexicon>>,
    /// mitsume の変換(GPU のない PC では、これが 1 番目を決める)。
    mitsume: Option<Box<dyn mitsume::Converter>>,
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
            typo: (!knobs::is_off("ASTERIA_ENGINE_TYPO")).then(TypoFixer::default),
            katakana_english: None,
            mitsume: mitsume::Mitsume::from_env().map(|m| Box::new(m) as _),
        }
    }

    /// mitsume の変換を使う(GPU のない PC では、採点器の代わりに mitsume の 1 番目を答えにする)。
    #[must_use]
    pub fn with_mitsume(mut self, mitsume: Option<mitsume::Mitsume>) -> Self {
        if let Some(m) = mitsume {
            self.mitsume = Some(Box::new(m));
        }
        self
    }

    /// mitsume を使っているか。
    pub fn has_mitsume(&self) -> bool {
        self.mitsume.is_some()
    }

    /// カタカナ英語辞書(KotoriEnglish.tsv)を使う。カタカナの見直しと、混ぜて打った英単語の表記に使う。
    #[must_use]
    pub fn with_english_lexicon(mut self, lexicon: asteria_dict::EnglishLexicon) -> Self {
        if let Some(words) = self.english_words() {
            words.add_lexicon(&lexicon);
        }
        self.katakana_english = Some(Arc::new(lexicon));
        self
    }

    /// 英単語の出やすさの表(mitsume の `english.dat`)を使う。混ぜて打った英単語を見つけるのに使う。
    #[must_use]
    pub fn with_english_counts(mut self, text: &str) -> Self {
        if let Some(words) = self.english_words() {
            words.add_counts(text);
        }
        self
    }

    /// 混ぜて打った英単語の一覧。`ASTERIA_ENGINE_ENGLISH=0` で使わない(比べるため)。
    fn english_words(&mut self) -> Option<&mut EnglishWords> {
        let on = !knobs::is_off("ASTERIA_ENGINE_ENGLISH");
        self.typo.as_mut().filter(|_| on).map(|t| &mut t.words)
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

    /// 採点器を差し替える(オンデマンド読み込み用)。
    pub fn set_scorer(&mut self, scorer: Box<dyn Scorer>, weights: ScoreWeights) {
        self.scorer = Some(scorer);
        self.weights = weights;
    }

    /// 採点器を外して解放する(アイドル時の VRAM 解放用)。外したら `true`。
    pub fn drop_scorer(&mut self) -> bool {
        self.scorer.take().is_some()
    }

    /// 書き終えた文 `surface`(読み `reading`)の、変換の間違いを前から順に返す(docs/adr/0111)。LLM のない PC と、
    /// 打ち切られたときは `None`。
    pub fn miswritten(
        &mut self,
        reading: &str,
        surface: &str,
        left_context: &str,
        cancel: &CancelToken,
    ) -> Option<Vec<Trial>> {
        let scorer = self.scorer.as_mut()?;
        proofread::mistakes(
            &self.dict,
            scorer.as_mut(),
            reading,
            surface,
            left_context,
            cancel,
        )
    }

    /// 打ち始めの読み `reading` から、前の文 `left_context` に続く言葉を、良い順に `limit` 件まで返す(docs/adr/0146)。
    /// LLM のない PC では `learned`(前に確定した言葉)だけから選ぶ。打ち切られたときは `None`。
    pub fn predict(
        &mut self,
        reading: &str,
        left_context: &str,
        learned: &[Learned],
        limit: usize,
        cancel: &CancelToken,
    ) -> Option<Vec<Predicted>> {
        predict::words(
            &self.dict,
            self.scorer.as_deref_mut(),
            reading,
            left_context,
            learned,
            limit,
            cancel,
        )
    }

    /// 文の自然さを比べる AI を、まだ裏で読み込んでいるか。
    pub fn lm_loading(&self) -> bool {
        self.scorer.as_ref().is_some_and(|s| s.lm_loading())
    }

    /// 書き終えた文の語を、1 つずつ同じ読みの別の表記に替えて比べた結果の全部(指摘する線を決めるため)。
    pub fn written_trials(
        &mut self,
        reading: &str,
        surface: &str,
        left_context: &str,
        cancel: &CancelToken,
    ) -> Option<Vec<Trial>> {
        let scorer = self.scorer.as_mut()?;
        proofread::trials(
            &self.dict,
            scorer.as_mut(),
            reading,
            surface,
            left_context,
            cancel,
        )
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

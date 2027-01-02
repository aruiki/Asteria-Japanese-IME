//! zenz / genmai による候補の採点・ビーム生成および汎用 LLM 判定採点。

use std::path::Path;
use std::rc::Rc;

use crate::rerank::{CancelToken, RerankRequest, Scorer};
use crate::{Context, LmError, Model};

/// training/zenz/convert.py が書き出す zenz-v2.5 の語彙の SHA-256。
pub const VOCAB_HASH: &str = "0338c82fbd5ffaa49603733f0b14500a572abb3881c8e19beeb327cae3124408";

/// 左文脈の最大文字数(v2 形式)。Zenzai(zenz-v2 の学習元)の既定値に合わせる。
pub const MAX_CONTEXT_CHARS: usize = 40;
/// genmai(v3 形式)へ渡す左文脈の最大文字数。Mozc の C++ の経路(`kZenzSentenceContextChars`、カード 94)と同じ。
/// 話題を決める語は 1〜2 文前にあることが多く、40 文字では届かない。160 文字では、話題に無関係な長い文を
/// 前に置いた日常の文で表記が崩れた(学習の形式から外れる)ので 120 文字にしている
/// (docs/verification/longcontext-phase1-20261123.md)。
pub const MAX_V3_CONTEXT_CHARS: usize = 120;
/// 汎用 LLM(TinySwallow・判定役)の左文脈最大バイト数(約 256 文字)。C++ の `kMaxLlmContextBytes` と同じ。
/// エンジンに移したときに Phase 1(カード 94)の長さが移っておらず、240 バイトのままだった(カード 99)。
const MAX_LLM_CONTEXT_BYTES: usize = 768;

/// コンテキスト長(トークン)。前置きと候補群を収める上限。
const N_CTX: u32 = 2048;
/// 1回に採点する候補の上限。
const MAX_BATCH: usize = 32;
/// zenz/genmai 系の語彙サイズ上限 (TinySwallow / Swallow 等の 15 万語彙と区別する)。
const MAX_ZENZ_VOCAB: usize = 16_000;

const INPUT_TAG: char = '\u{EE00}';
const OUTPUT_TAG: char = '\u{EE01}';
const CONTEXT_TAG: char = '\u{EE02}';

/// zenz のトークナイザに合わせる。空白は全角空白にし、改行は落とす(Zenzai と同じ)。
fn normalize(text: &str) -> String {
    text.chars()
        .filter(|&c| c != '\n' && c != '\r')
        .map(|c| if c == ' ' { '\u{3000}' } else { c })
        .collect()
}

fn to_katakana(reading: &str) -> String {
    reading
        .chars()
        .map(|c| match c {
            '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// 候補の直前までのプロンプト (`v3 = false`: v2 形式, `v3 = true`: genmai / v3 形式)。
pub fn prompt_with_style(left_context: &str, reading: &str, v3: bool) -> String {
    let context = normalize(left_context);
    let max = if v3 {
        MAX_V3_CONTEXT_CHARS
    } else {
        MAX_CONTEXT_CHARS
    };
    let skip = context.chars().count().saturating_sub(max);
    let context: String = context.chars().skip(skip).collect();
    let mut out = String::new();
    if v3 && !context.is_empty() {
        out.push(CONTEXT_TAG);
        out.push_str(&context);
    }
    out.push(INPUT_TAG);
    out.push_str(&normalize(&to_katakana(reading)));
    if !v3 && !context.is_empty() {
        out.push(CONTEXT_TAG);
        out.push_str(&context);
    }
    out.push(OUTPUT_TAG);
    out
}

/// 互換用の既定 (zenz-v2) プロンプト生成関数。
pub fn prompt(left_context: &str, reading: &str) -> String {
    prompt_with_style(left_context, reading, false)
}

fn has_stray_small_kana(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        let small = matches!(
            ch,
            'ぁ' | 'ぃ'
                | 'ぅ'
                | 'ぇ'
                | 'ぉ'
                | 'ゃ'
                | 'ゅ'
                | 'ょ'
                | 'ゎ'
                | 'ァ'
                | 'ィ'
                | 'ゥ'
                | 'ェ'
                | 'ォ'
                | 'ャ'
                | 'ュ'
                | 'ョ'
                | 'ヮ'
        );
        if small {
            let prev_kana = i
                .checked_sub(1)
                .and_then(|idx| chars.get(idx))
                .is_some_and(|&p| {
                    ('\u{3041}'..='\u{3096}').contains(&p) || ('\u{30A1}'..='\u{30FA}').contains(&p)
                });
            if !prev_kana {
                return true;
            }
        }
    }
    false
}

/// zenz / genmai による採点・候補生成器。
#[derive(Debug)]
pub struct ZenzScorer {
    model: Rc<Model>,
    ctx: Context<Rc<Model>>,
    v3_prompt: bool,
    bos_prompt: bool,
    last_generated: Vec<Vec<i32>>,
}

impl ZenzScorer {
    /// GGUF を読み込み、語彙メタデータ + 語彙ハッシュが zenz-v2.5 のものか確かめる(6.4)。
    pub fn open(path: &Path, threads: i32) -> Result<Self, LmError> {
        let model = Model::load(path)?;
        model.check_vocab(VOCAB_HASH)?;
        Self::with_path_hints(model, path, threads)
    }

    /// メタデータ有無を問わず、実トークン語彙列の SHA-256 が zenz-v2.5 と一致することを確認して開く。
    pub fn open_by_vocab_hash(path: &Path, threads: i32) -> Result<Self, LmError> {
        let model = Model::load(path)?;
        if model.vocab_hash().as_deref() != Some(VOCAB_HASH) {
            return Err(LmError::VocabMismatch);
        }
        Self::with_path_hints(model, path, threads)
    }

    /// zenz 系 / genmai 系 GGUF を互換モードで開く (`n_vocab <= 16000`)。
    pub fn open_compatible(path: &Path, threads: i32) -> Result<Self, LmError> {
        let model = Model::load(path)?;
        if model.n_vocab() > MAX_ZENZ_VOCAB {
            return Err(LmError::VocabMismatch);
        }
        Self::with_path_hints(model, path, threads)
    }

    fn with_path_hints(model: Model, path: &Path, threads: i32) -> Result<Self, LmError> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let v3_prompt = name.contains("genmai") || name.contains("zenz-v3");
        let bos_prompt = v3_prompt || std::env::var_os("ASTERIA_ZENZ_BOS").is_some();
        let model = Rc::new(model);
        let ctx = Context::new(Rc::clone(&model), N_CTX, MAX_BATCH as u32, threads)?;
        Ok(Self {
            model,
            ctx,
            v3_prompt,
            bos_prompt,
            last_generated: Vec::new(),
        })
    }

    /// 語彙を確かめずに作る(テスト用の小さなモデルで配線を確かめる)。
    #[cfg(test)]
    pub(crate) fn with_model(model: Model, threads: i32) -> Result<Self, LmError> {
        let model = Rc::new(model);
        let ctx = Context::new(Rc::clone(&model), N_CTX, MAX_BATCH as u32, threads)?;
        Ok(Self {
            model,
            ctx,
            v3_prompt: false,
            bos_prompt: false,
            last_generated: Vec::new(),
        })
    }

    /// 読み込んだモデル(メタデータの参照に使う)。
    pub fn model(&self) -> &Model {
        &self.model
    }

    fn build_prefix(&self, left_context: &str, reading: &str) -> Result<Vec<i32>, LmError> {
        let mut prefix = Vec::new();
        if self.bos_prompt {
            let bos = self.model.bos();
            if bos >= 0 {
                prefix.push(bos);
            }
        }
        let body = self.model.tokenize(
            &prompt_with_style(left_context, reading, self.v3_prompt),
            false,
        )?;
        prefix.extend(body);
        Ok(prefix)
    }

    /// 入力中に前置き KV を先読みして温める。
    pub fn prewarm(&mut self, left_context: &str, reading: &str) {
        if let Ok(prefix) = self.build_prefix(left_context, reading) {
            if prefix.len() >= 2 {
                let _ = self.ctx.prewarm_prefix(&prefix[..prefix.len() - 1]);
            }
        }
    }

    /// 下書きなしでの候補生成。
    pub fn generate(
        &mut self,
        left_context: &str,
        reading: &str,
        beams: usize,
        cancel: Option<&CancelToken>,
    ) -> Vec<String> {
        self.generate_with_drafts(left_context, reading, &[], beams, cancel)
    }

    /// ラティス候補・直前打鍵結果から下書きを供給する高速ビーム探索生成 (`DraftedBeamSearch`, ADR 0090)。
    pub fn generate_with_drafts(
        &mut self,
        left_context: &str,
        reading: &str,
        draft_surfaces: &[String],
        beams: usize,
        cancel: Option<&CancelToken>,
    ) -> Vec<String> {
        if beams == 0 || reading.is_empty() {
            return Vec::new();
        }
        let Ok(prefix) = self.build_prefix(left_context, reading) else {
            return Vec::new();
        };
        // Apple Silicon の短い変換では下書きの外れた部分まで計算するより、
        // 同じ幅のビームを 1 ステップずつ進める方が速い。
        let direct = cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && reading.chars().count() <= 80
            && crate::ffi::has_gpu();
        let draft_tokens = std::env::var("ASTERIA_LM_DRAFT")
            .ok()
            .or_else(|| std::env::var("KOTORI_LM_DRAFT").ok())
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(if direct { 0 } else { 10 });
        let mut drafts = Vec::new();
        if draft_tokens > 0 {
            drafts.clone_from(&self.last_generated);
            for s in draft_surfaces.iter().take(4) {
                if let Ok(toks) = self.model.tokenize(&normalize(s), false) {
                    if !toks.is_empty() && !drafts.contains(&toks) {
                        drafts.push(toks);
                    }
                }
            }
        }

        let eos = self.model.eos();
        let max_steps = reading.chars().count() + 8;
        let cancel_fn = || cancel.is_some_and(CancelToken::is_cancelled);
        let model_ref = Rc::clone(&self.model);
        let beams_res = match self.ctx.drafted_beam_generate(
            &prefix,
            &drafts,
            beams,
            max_steps,
            draft_tokens,
            |tok| tok == eos || model_ref.is_eog(tok),
            Some(&cancel_fn),
        ) {
            Ok(b) => b,
            Err(_) => return Vec::new(),
        };

        self.last_generated = beams_res.iter().take(4).map(|(t, _)| t.clone()).collect();

        let mut out = Vec::new();
        for (tokens, _) in beams_res {
            let Some(mut text) = self.model.detokenize(&tokens) else {
                continue;
            };
            if text.contains('\u{3000}') {
                text = text.replace('\u{3000}', " ");
            }
            let text = text.trim_matches(['\r', '\n']).to_owned();
            if text.is_empty() || has_stray_small_kana(&text) {
                continue;
            }
            if !out.contains(&text) {
                out.push(text);
            }
        }
        out
    }

    /// 候補ごとの log P(候補 `</s>` | プロンプト)。KV プレフィックスを共有・再利用する。
    pub fn score_all(
        &mut self,
        left_context: &str,
        reading: &str,
        candidates: &[String],
        cancel: Option<&CancelToken>,
    ) -> Result<Option<Vec<f32>>, LmError> {
        let prefix = self.build_prefix(left_context, reading)?;
        let eos = self.model.eos();
        let mut tokens = Vec::with_capacity(candidates.len());
        for c in candidates {
            let mut t = self.model.tokenize(&normalize(c), false)?;
            t.push(eos);
            tokens.push(t);
        }
        let mut scores = Vec::with_capacity(tokens.len());
        let mut start = 0;
        while start < tokens.len() {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Ok(None);
            }
            let mut end = start;
            let mut total = prefix.len();
            while end < tokens.len()
                && end - start < MAX_BATCH
                && (end == start || total + tokens[end].len() <= N_CTX as usize)
            {
                total += tokens[end].len();
                end += 1;
            }
            scores.extend(
                self.ctx
                    .score_candidates_cached(&prefix, &tokens[start..end])?,
            );
            start = end;
        }
        Ok(Some(scores))
    }
}

impl Scorer for ZenzScorer {
    fn score(&mut self, request: &RerankRequest, cancel: &CancelToken) -> Option<Vec<f32>> {
        self.score_all(
            &request.left_context,
            &request.reading,
            &request.candidates,
            Some(cancel),
        )
        .ok()
        .flatten()
    }

    fn prewarm(&mut self, left_context: &str, reading: &str) {
        ZenzScorer::prewarm(self, left_context, reading);
    }
}

/// `ASTERIA_ENGINE_JUDGE_LEAD=0` で、頭の印を置かない前の形に戻る(比べるため)。
fn judge_lead() -> bool {
    std::env::var("ASTERIA_ENGINE_JUDGE_LEAD").as_deref() != Ok("0")
}

/// 採点の列の頭に置くもの(文の始まりの印、文字)。
///
/// 量子化した TinySwallow は、列の先頭のトークンの計算が大きく崩れる。前の文がないときに改行 1 つだけを置いていた
/// 前の形では、候補どうしの点の差が元の重みと中央値で 1.7 もずれ、珍しい書き方が 1 番目に出ていた(前の文が
/// 1〜3 トークンのときも同じ)。印と改行を先に置いて、候補も前の文も先頭にしない
/// (docs/verification/judge-lead-20261223.md)。
fn judge_head(
    bos: Option<i32>,
    add_bos: bool,
    lead: bool,
    no_context: bool,
) -> (Option<i32>, &'static str) {
    match bos {
        // 印を付けて学習したモデル(Llama など)は、決まりどおり印だけを置く。
        Some(_) if add_bos => (bos, ""),
        Some(_) if lead => (bos, "\n"),
        _ => (None, if no_context { "\n" } else { "" }),
    }
}

/// 汎用 LLM (`TinySwallow-1.5B`, `Swallow-8B` 等) による文脈自然さ判定採点器 (`zenz_scorer.cc` 互換)。
#[derive(Debug)]
pub struct LlmScorer {
    model: Rc<Model>,
    ctx: Context<Rc<Model>>,
}

impl LlmScorer {
    /// 汎用 LLM (語彙 > 16000) を読み込む。
    pub fn open(path: &Path, threads: i32) -> Result<Self, LmError> {
        let model = Model::load(path)?;
        if model.n_vocab() <= MAX_ZENZ_VOCAB {
            return Err(LmError::VocabMismatch);
        }
        let model = Rc::new(model);
        let ctx = Context::new(Rc::clone(&model), N_CTX, MAX_BATCH as u32, threads)?;
        Ok(Self { model, ctx })
    }

    fn tail_context(left_context: &str) -> &str {
        if left_context.len() <= MAX_LLM_CONTEXT_BYTES {
            return left_context;
        }
        let mut idx = left_context.len() - MAX_LLM_CONTEXT_BYTES;
        while idx < left_context.len() && !left_context.is_char_boundary(idx) {
            idx += 1;
        }
        &left_context[idx..]
    }

    /// 採点の前に置くトークン。前の文は、[`judge_head`] の決めた頭の後ろに続ける。
    fn build_prefix(&self, left_context: &str) -> Result<Vec<i32>, LmError> {
        let ctx = Self::tail_context(left_context);
        let bos = Some(self.model.bos()).filter(|&t| t >= 0);
        let (mark, text) = judge_head(bos, self.model.add_bos(), judge_lead(), ctx.is_empty());
        let mut prefix: Vec<i32> = mark.into_iter().collect();
        for part in [text, ctx] {
            if !part.is_empty() {
                prefix.extend(self.model.tokenize(part, false)?);
            }
        }
        if prefix.is_empty() {
            return Err(LmError::EmptyPrefix);
        }
        Ok(prefix)
    }

    pub fn prewarm(&mut self, left_context: &str) {
        if let Ok(prefix) = self.build_prefix(left_context) {
            if prefix.len() >= 2 {
                let _ = self.ctx.prewarm_prefix(&prefix[..prefix.len() - 1]);
            }
        }
    }

    /// 候補文字列のトークン数を返す（先頭境界正規化用）。
    pub fn count_tokens(&self, text: &str) -> usize {
        self.model
            .tokenize(text, false)
            .map_or(1, |t| t.len().max(1))
    }

    /// 文脈なし (`""`) での候補対数尤度（文脈コピー反復 `[copy]` 再評価用）。
    pub fn score_isolated(
        &mut self,
        candidates: &[String],
        cancel: Option<&CancelToken>,
    ) -> Result<Option<Vec<f32>>, LmError> {
        self.score_all("", candidates, cancel)
    }

    /// 候補ごとの log P(候補 | 左文脈)。
    pub fn score_all(
        &mut self,
        left_context: &str,
        candidates: &[String],
        cancel: Option<&CancelToken>,
    ) -> Result<Option<Vec<f32>>, LmError> {
        let prefix = self.build_prefix(left_context)?;
        let mut tokens = Vec::with_capacity(candidates.len());
        for c in candidates {
            let t = self.model.tokenize(c, false)?;
            tokens.push(t);
        }
        let mut scores = Vec::with_capacity(tokens.len());
        let mut start = 0;
        while start < tokens.len() {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Ok(None);
            }
            let mut end = start;
            let mut total = prefix.len();
            while end < tokens.len()
                && end - start < MAX_BATCH
                && (end == start || total + tokens[end].len() <= N_CTX as usize)
            {
                total += tokens[end].len();
                end += 1;
            }
            scores.extend(
                self.ctx
                    .score_candidates_cached(&prefix, &tokens[start..end])?,
            );
            start = end;
        }
        Ok(Some(scores))
    }

    /// 前の文の次に来る言葉として、`words`(言葉, 足す点)に点を付ける。良い順に (番号, 点) を `keep` 件まで返す。
    ///
    /// 言葉は何千もあるので、1 つ目のトークンだけで全部をふるいにかけ、残った `keep` 件にだけ点を付ける。
    pub fn next_words(
        &mut self,
        left_context: &str,
        words: &[(String, f32)],
        keep: usize,
        cancel: Option<&CancelToken>,
    ) -> Result<Option<Vec<(usize, f32)>>, LmError> {
        let prefix = self.build_prefix(left_context)?;
        let mut tokens = Vec::with_capacity(words.len());
        for (at, (word, _)) in words.iter().enumerate() {
            let t = self.model.tokenize(word, false)?;
            if !t.is_empty() {
                tokens.push((at, t));
            }
        }
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Ok(None);
        }
        let first: Vec<i32> = tokens.iter().map(|(_, t)| t[0]).collect();
        let heads = self.ctx.next_token_logprobs(&prefix, &first)?;
        let mut order: Vec<(f32, usize)> = tokens
            .iter()
            .zip(&heads)
            .enumerate()
            .map(|(i, ((at, _), head))| (head + words[*at].1, i))
            .collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        order.truncate(keep);
        let mut out = Vec::with_capacity(order.len());
        for part in order.chunks(MAX_BATCH) {
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Ok(None);
            }
            let picked: Vec<Vec<i32>> = part.iter().map(|&(_, i)| tokens[i].1.clone()).collect();
            let scores = self.ctx.score_candidates_cached(&prefix, &picked)?;
            out.extend(part.iter().zip(scores).map(|(&(_, i), score)| {
                let at = tokens[i].0;
                (at, score + words[at].1)
            }));
        }
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(Some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context_part(prompt: &str) -> String {
        prompt
            .chars()
            .skip_while(|&c| c != CONTEXT_TAG)
            .skip(1)
            .take_while(|&c| c != INPUT_TAG && c != OUTPUT_TAG)
            .collect()
    }

    #[test]
    fn genmai_prompt_keeps_120_chars_of_left_context() {
        let left: String = "あ".repeat(200) + &"い".repeat(120);
        let v3 = prompt_with_style(&left, "かいぎ", true);
        assert_eq!(context_part(&v3), "い".repeat(MAX_V3_CONTEXT_CHARS));
        let v2 = prompt_with_style(&left, "かいぎ", false);
        assert_eq!(context_part(&v2), "い".repeat(MAX_CONTEXT_CHARS));
    }

    #[test]
    fn llm_tail_context_keeps_about_256_chars() {
        let left: String = "あ".repeat(100) + &"い".repeat(256);
        assert_eq!(LlmScorer::tail_context(&left), "い".repeat(256));
        assert_eq!(LlmScorer::tail_context("短い文"), "短い文");
    }

    #[test]
    fn llm_scoring_never_starts_with_the_context_or_the_candidate() {
        // TinySwallow(印を付けない決まりのモデル): 前の文があってもなくても、印と改行が先。
        assert_eq!(judge_head(Some(7), false, true, true), (Some(7), "\n"));
        assert_eq!(judge_head(Some(7), false, true, false), (Some(7), "\n"));
        // 印を付けるモデル(Llama): 印だけ。
        assert_eq!(judge_head(Some(7), true, true, true), (Some(7), ""));
        assert_eq!(judge_head(Some(7), true, true, false), (Some(7), ""));
        // 印のないモデルと、比べるための前の形: 前の文がないときだけ改行。
        assert_eq!(judge_head(None, false, true, true), (None, "\n"));
        assert_eq!(judge_head(Some(7), false, false, true), (None, "\n"));
        assert_eq!(judge_head(Some(7), false, false, false), (None, ""));
    }
}

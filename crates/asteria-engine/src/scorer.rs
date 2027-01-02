//! 採点器を開く手順と、文脈の学習を重ねる包み(もとは `asteria-ime-eval` の `open_eval_scorer`・
//! `EvalPipelineScorer`)。評価と製品で同じものを使う。

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use asteria_dict::Dictionary;
use asteria_learn::{rerank_with_histories, ContextHistory};
use asteria_lm::catalog::{LmQuality, ModelBundlePaths};
use asteria_lm::multi_model::{
    MultiModelScorer, ReadingValidator, RuntimeTelemetry, SharedTelemetry, VariantProvider,
};
use asteria_lm::rerank::{CancelToken, GenerationResult, RerankRequest, Scorer};
use asteria_lm::zenz::ZenzScorer;
use asteria_lm::ScoreWeights;

/// 文脈の学習が AI の 1 番目を覆せる点の差の上限。
pub const CONTEXT_HISTORY_MARGIN: f32 = 6.0;
/// 推論のスレッド数(6.4)。
const THREADS: i32 = 4;

/// 採点器を開くときの条件。
pub struct ScorerOptions<'a> {
    /// モデルの置き場(genmai・TinySwallow など)。
    pub bundle_dir: Option<&'a Path>,
    /// 1 つの GGUF だけで採点するとき。
    pub lm_file: Option<&'a Path>,
    /// llama.cpp の DLL の置き場。
    pub runtime_dir: &'a Path,
    pub tier: LmQuality,
    pub gpu: bool,
    /// 専用 GPU がないとき内蔵 GPU を使ってよいか(docs/adr/0078。Mozc 版で内蔵 GPU を選んだとき)。
    pub integrated: bool,
    /// 読みの確認に使う辞書。
    pub dict: Option<Arc<Dictionary>>,
    /// 文脈の学習(同梱の手がかり、利用者の学習)。並べ替えの後に [`HistoryScorer`] で重ねる。
    pub histories: Vec<Arc<ContextHistory>>,
}

/// 採点器を開く。戻り値は(採点器, 点の合わせ方, 説明)。
pub fn open_scorer(opts: ScorerOptions<'_>) -> Result<(Box<dyn Scorer>, ScoreWeights, String)> {
    open_scorer_inner(opts, true)
}

/// 採点器を開く。判定役(TinySwallow など)の読み込み完了は待たず、主モデルが読めた時点で返す。
/// アイドル解放からの復帰で初回の待ち時間を抑えるために使う。
pub fn open_scorer_nonblocking(
    opts: ScorerOptions<'_>,
) -> Result<(Box<dyn Scorer>, ScoreWeights, String)> {
    open_scorer_inner(opts, false)
}

fn open_scorer_inner(
    opts: ScorerOptions<'_>,
    wait_judge: bool,
) -> Result<(Box<dyn Scorer>, ScoreWeights, String)> {
    let tel: SharedTelemetry = Arc::new(Mutex::new(RuntimeTelemetry::default()));
    let dir = opts
        .bundle_dir
        .or_else(|| opts.lm_file.and_then(Path::parent))
        .unwrap_or_else(|| Path::new("."));
    let bundle = ModelBundlePaths::discover(dir, None, opts.tier);

    if opts.bundle_dir.is_some()
        || (opts.lm_file.is_some()
            && opts.tier >= LmQuality::Standard
            && bundle.genmai.is_some()
            && bundle.tinyswallow.is_some())
    {
        let override_p = if opts.bundle_dir.is_some() {
            None
        } else {
            opts.lm_file
        };
        let mut scorer = MultiModelScorer::open(
            override_p,
            &bundle,
            opts.runtime_dir,
            opts.tier,
            opts.gpu,
            opts.integrated,
            Arc::clone(&tel),
        )
        .context("MultiModelScorer 初期化失敗")?;
        if wait_judge {
            scorer.wait_judge_ready();
        }
        if let Some(d) = opts.dict {
            let validator: ReadingValidator =
                Arc::new(move |r, t| asteria_lattice::matches_reading(&d, r, t));
            scorer = scorer.with_reading_validator(validator);
        }
        let v_hist = opts.histories.clone();
        let vp: VariantProvider = Arc::new(move |r, ctx, t| {
            let mut out = Vec::new();
            for h in &v_hist {
                out.extend(h.variants(r, ctx, t));
            }
            out.extend(asteria_lattice::counter_arabic_variants(t));
            out
        });
        scorer = scorer.with_variant_provider(vp);
        let weights = ScoreWeights::from_model(scorer.model()).unwrap_or_default();
        let desc = tel
            .lock()
            .map(|t| format!("{} ({} {})", t.active_models, t.device, t.gpu_name))
            .unwrap_or_default();
        return Ok((
            Box::new(HistoryScorer::new(Box::new(scorer), opts.histories)),
            weights,
            desc,
        ));
    }

    let target = opts.lm_file.context("--lm または --bundle が必要です")?;
    let info = asteria_lm::init_runtime(Some(opts.runtime_dir), opts.gpu, opts.integrated);
    let scorer = ZenzScorer::open_compatible(target, THREADS)
        .with_context(|| format!("{} を LM として読めない", target.display()))?;
    let weights = ScoreWeights::from_model(scorer.model()).unwrap_or_default();
    let desc = format!(
        "{} (dyn={}, gpu={})",
        target.file_name().unwrap_or_default().to_string_lossy(),
        info.using_dynamic,
        info.gpu_name
    );
    Ok((
        Box::new(HistoryScorer::new(Box::new(scorer), opts.histories)),
        weights,
        desc,
    ))
}

/// 採点の後に文脈の学習を重ねる。学習が選んだ候補が AI の 1 番目と [`CONTEXT_HISTORY_MARGIN`] 以内なら、
/// その候補の点を 1 番目より少し上げる。学習がなければ何もしない。
pub struct HistoryScorer {
    inner: Box<dyn Scorer>,
    histories: Vec<Arc<ContextHistory>>,
}

impl HistoryScorer {
    pub fn new(inner: Box<dyn Scorer>, histories: Vec<Arc<ContextHistory>>) -> Self {
        Self { inner, histories }
    }
}

impl Scorer for HistoryScorer {
    fn prewarm(&mut self, left_context: &str, reading: &str) {
        self.inner.prewarm(left_context, reading);
    }

    fn score(&mut self, request: &RerankRequest, cancel: &CancelToken) -> Option<Vec<f32>> {
        self.inner.score(request, cancel)
    }

    fn scored_window(&self) -> Option<usize> {
        self.inner.scored_window()
    }

    fn lm_scores(
        &mut self,
        left_context: &str,
        candidates: &[String],
        cancel: &CancelToken,
    ) -> Option<Vec<f32>> {
        self.inner.lm_scores(left_context, candidates, cancel)
    }

    fn next_words(
        &mut self,
        left_context: &str,
        words: &[(String, f32)],
        keep: usize,
        cancel: &CancelToken,
    ) -> Option<Vec<(usize, f32)>> {
        self.inner.next_words(left_context, words, keep, cancel)
    }

    fn lm_loading(&self) -> bool {
        self.inner.lm_loading()
    }

    fn converter_scores(
        &mut self,
        request: &RerankRequest,
        cancel: &CancelToken,
    ) -> Option<Vec<f32>> {
        self.inner.converter_scores(request, cancel)
    }

    fn score_and_generate(
        &mut self,
        request: &RerankRequest,
        cancel: &CancelToken,
    ) -> Option<GenerationResult> {
        let mut res = self.inner.score_and_generate(request, cancel)?;
        if self.histories.is_empty() {
            return Some(res);
        }
        let refs: Vec<&ContextHistory> = self.histories.iter().map(AsRef::as_ref).collect();
        if let (Some(best), Some((cur_best, &cur_max))) = (
            rerank_with_histories(
                &refs,
                &request.reading,
                &request.left_context,
                &res.candidates,
                &res.scores,
                CONTEXT_HISTORY_MARGIN,
            ),
            res.scores
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1)),
        ) {
            if best != cur_best && cur_max.is_finite() && res.scores[best].is_finite() {
                let bump = (cur_max - res.scores[best]).max(0.0) + 0.05;
                res.scores[best] += bump;
            }
        }
        Some(res)
    }
}

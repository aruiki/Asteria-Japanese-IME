//! 変換の手順を変えないはずの書き直しで、結果が 1 つも変わっていないことを確かめる道具(GPU もモデルも使わない)。
//!
//! 本物の辞書と、文の文字だけから決まる偽の点数で、すべての段(並べ替え・打ち間違い・英語・見直し)を通し、
//! 候補を全部書き出す。書き直しの前と後で 2 回動かして、出力を比べる。
//!
//! 使い方: dump_choices <asteria_system.dict> <KotoriEnglish.tsv> <問題の JSON…> > 出力
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::Arc;

use asteria_dict::Dictionary;
use asteria_engine::{effort, ChooseRequest, Engine, KeyStroke, SentenceCandidate, DEFAULT_K};
use asteria_lattice::{generate_multi_boundary_sentences, Config, Lattice};
use asteria_lm::rerank::{CancelToken, Generation, GenerationResult, RerankRequest, Scorer};
use asteria_lm::ScoreWeights;

fn hash(parts: &[&str]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in parts.iter().flat_map(|p| p.bytes().chain([0xff])) {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h ^ (h >> 29)
}

/// 文と前の文から決まる偽の点数。
struct Fake;

fn fake(ctx: &str, text: &str) -> f32 {
    -((hash(&[ctx, text]) % 4000) as f32) / 100.0
}

impl Scorer for Fake {
    fn score(&mut self, r: &RerankRequest, _c: &CancelToken) -> Option<Vec<f32>> {
        // 並べ替えと見直しで同じ文が同じ点にならないように、件数も混ぜる(同じだと 1 番目がいつも勝つ)。
        let salt = format!("{}{}", r.left_context, r.candidates.len());
        Some(r.candidates.iter().map(|t| fake(&salt, t)).collect())
    }
    fn score_and_generate(
        &mut self,
        r: &RerankRequest,
        c: &CancelToken,
    ) -> Option<GenerationResult> {
        let mut candidates = r.candidates.clone();
        if let Some(first) = candidates.first() {
            let made: String = first.chars().rev().collect();
            candidates.push(made);
        }
        let request = RerankRequest {
            candidates: candidates.clone(),
            ..r.clone()
        };
        let scores = self.score(&request, c)?;
        // 3 回に 1 回は、ラティスのコストと混ぜる並べ方にする。
        let llm = hash(&[&r.reading]) % 3 != 0;
        Some(GenerationResult {
            is_generated: vec![false; candidates.len()],
            candidates,
            scores,
            includes_llm: llm,
            pure_lm_ranking: llm,
        })
    }
    fn lm_scores(&mut self, ctx: &str, t: &[String], _c: &CancelToken) -> Option<Vec<f32>> {
        let salt = format!("文{ctx}");
        Some(t.iter().map(|t| fake(&salt, t)).collect())
    }
    fn scored_window(&self) -> Option<usize> {
        Some(16)
    }
}

/// 読みを打つキー(一番短いローマ字)。打てない文字があれば `None`。
fn romaji(reading: &str) -> Option<String> {
    let mut table: HashMap<String, String> = HashMap::new();
    for line in asteria_composer::MS_IME_TABLE.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        if let [input, output] = c.as_slice() {
            let k = asteria_engine::hira_to_kata(output);
            let e = table.entry(k).or_insert_with(|| (*input).to_owned());
            if (input.len(), *input) < (e.len(), e.as_str()) {
                *e = (*input).to_owned();
            }
        }
    }
    let chars: Vec<char> = asteria_engine::hira_to_kata(reading).chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < chars.len() {
        if chars[i] == 'ッ' {
            let next: String = chars.get(i + 1).map(ToString::to_string)?;
            out.push(table.get(&next)?.chars().next()?);
            i += 1;
            continue;
        }
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        let (n, k) = match table.get(&two).filter(|_| i + 1 < chars.len()) {
            Some(k) => (2, k),
            None => (1, table.get(&chars[i].to_string())?),
        };
        out.push_str(k);
        i += n;
    }
    Some(out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dict = Arc::new(Dictionary::open(std::path::Path::new(&args[0])).unwrap());
    let english = std::fs::read_to_string(&args[1]).unwrap();
    let mut engine = Engine::new(
        dict.clone(),
        Some(Box::new(Fake)),
        ScoreWeights::default(),
        DEFAULT_K,
    )
    .with_english_lexicon(asteria_dict::EnglishLexicon::parse_tsv(&english));
    let kana = asteria_engine::TypoFixer::default();
    let gen = Generation::new();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut cases: Vec<(String, String, String)> = Vec::new(); // (前の文, 読み, キー)
    for path in &args[2..] {
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for r in rows {
            let ctx = r["context_text"].as_str().unwrap_or("").to_owned();
            let reading = r["input"].as_str().unwrap_or("").to_owned();
            let mut keys = romaji(&reading).unwrap_or_default();
            let mut reading = reading;
            let h = hash(&[&reading]) as usize;
            if keys.len() > 6 && h % 2 == 0 {
                // 1 か所打ち間違える。
                let at = h / 7 % keys.len();
                match h % 3 {
                    0 => drop(keys.remove(at)),
                    1 => keys.insert(at, (b'a' + (h / 11 % 26) as u8) as char),
                    _ => keys.replace_range(
                        at..=at,
                        &((b'a' + (h / 13 % 26) as u8) as char).to_string(),
                    ),
                }
                reading = kana.raw_reading_of(&keys);
            }
            cases.push((ctx, reading, keys));
        }
    }
    for keys in [
        "githubdekanrisuru",
        "iloveyou",
        "stemstudiowotukau",
        "chromewohiraku",
        "kyouhacloudflaregaotita",
    ] {
        cases.push((String::new(), kana.raw_reading_of(keys), keys.to_owned()));
    }
    for (ctx, reading, keys) in cases {
        let level = (hash(&[&reading, "段"]) % 3) as u8;
        effort::set(level);
        let kata = asteria_engine::hira_to_kata(&reading);
        let mut lattice = Lattice::new(Config::default());
        lattice.set_reading(&dict, &kata);
        let mut extra: Vec<SentenceCandidate> =
            generate_multi_boundary_sentences(&lattice, &dict, 30)
                .into_iter()
                .skip(1)
                .step_by(9)
                .map(|h| SentenceCandidate {
                    segments: h.segments,
                })
                .collect();
        extra.reverse();
        let request = ChooseRequest {
            keys: keys
                .chars()
                .map(|c| KeyStroke {
                    key: c.to_string(),
                    time_ms: 0,
                })
                .collect(),
            reading: reading.clone(),
            left_context: ctx.clone(),
            following: String::new(),
            extra,
        };
        let r = engine.choose(&request, &gen.token(gen.current()));
        writeln!(out, "# {level} {ctx}|{reading}|{keys} {:?}", r.ai).unwrap();
        for c in r.choices {
            writeln!(out, "{:?} {} {:?}", c.source, c.reading, c.segments).unwrap();
        }
    }
}

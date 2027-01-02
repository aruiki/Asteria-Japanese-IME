//! 打ったキーから打ち間違いを直す(docs/adr/0093 の段 2c)。
//!
//! 打ったキーを観測、読みを仮説とみなす(noisy channel)。打ったキーに 1 か所だけ手を入れたキーの並び
//! (隣のキー・抜け・余分・入れ替え)をかなにし、ラティスの言語モデルと打ち間違いの起こりやすさで
//! 上位数件に絞ってから、AI(前の文に続く文としての自然さ)と打ち間違いの起こりやすさの和で、
//! 打ったままの文と比べる。直した文がはっきり上回るときだけ直す。
//!
//! 日本語に混ぜて打った英単語([`crate::mixed`])も、読み方の仮説の 1 つとして同じ手順で選ぶ。

use std::collections::{HashMap, HashSet};

use asteria_composer::{KanaTrace, RomajiTable};
use asteria_dict::Dictionary;
use asteria_lattice::{kana_slip_hypotheses, BestCost, Config, TypoChannel, TypoScorer};
use asteria_lm::rerank::{CancelToken, Scorer};

use crate::kana_keys::{KanaTyped, ShiftFix, ShiftSlips};
use crate::knobs;
use crate::mixed::{EnglishWords, Word, MARK};
use crate::rewrite::{common_ends, convert, Base, Rewrite};

/// 直すのを試すキーの数の範囲(短すぎると仮説が多すぎ、長すぎると時間がかかる)。
pub(crate) const MIN_KEYS: usize = 4;
const MAX_KEYS: usize = 100;
/// かなの単位の打ち間違いを試す、読みの短い方の限り(文字数)。もっと短いと、入れ替えただけで別の言葉になる
/// (「寝よ」→「米」。よね)。
const MIN_SLIP_CHARS: usize = 4;
/// ラティスで調べる読みの仮説の上限。怪しい所([`Rater::doubt`])の直し方から順に取る。前は打ち間違いの起こりやすさだけの順で、
/// 70 キーほどの文では、キーを 1 つ足す直し方だけで上限に届き、残りを調べずに終わっていた(2026-12-24)。
const MAX_READINGS: usize = 2000;
/// 「ん」の後ろのな行を n 2 つで打つ癖(「konna」)の起こりやすさ(自然対数)。人によっては毎回なので、ふつうの打ち抜けより高い。
fn double_n_channel() -> f64 {
    knobs::number("ASTERIA_ENGINE_TYPO_DOUBLE_N", -2.0)
}
/// かな入力の Shift のずれ(「びょういん」→「びよういん」)の起こりやすさ。遅れは、人によってはよくある(#497)。0.1 なら、前の文が
/// 「熱が出たので」のとき、打ったとおりだと「美容院」になる読みを「病院」に直せる(docs/verification/kana-input-typos-20270101.md)。
fn shift_slips() -> ShiftSlips {
    ShiftSlips {
        late: knobs::number("ASTERIA_ENGINE_KANA_LATE", 0.1),
        held: knobs::number("ASTERIA_ENGINE_KANA_HELD", 0.01),
    }
}
/// その癖を、どこに当てはめるかを全部試す所の数。
const MAX_DOUBLE_N: usize = 4;
/// 直した所の前後に含めるかなの数(ラティスのコストを比べる範囲)。まず狭い範囲で粗く絞り、残ったものを広い範囲で
/// 比べ直す。狭い範囲だけで決めると、端で切れる長い語(「中性洗剤」「生クリーム」)の良さが見えない(2026-12-23)。
const NEAR: usize = 4;
const WIDE: usize = 16;
/// 上の範囲で、ラティスと打ち間違いの起こりやすさの和が、打ったままより悪くてもよい幅(自然対数)。
const NEAR_SLACK: f64 = 6.0;
const WIDE_SLACK: f64 = 2.0;
/// 文を作る読みの数と、読みごとの文の数。その中から良い順に [`crate::effort::typo_budget`] 件を AI に比べさせる。
/// 読みが合っていても、辞書の 1 位の文だけだと「早く走る」「にし九州新幹線」のように書き方で外れるので、何件か作る。
/// 前は読み 6 × 文 3 をそのまま比べていた。まとめて良い順に選ぶと、8 件でも前の 15 件ほどより多く正しい文が入る
/// (481 文のうち 421 → 433、2026-12-23)。
const READINGS: usize = 8;
const SENTENCES: usize = 6;
/// 同じ読みの 2 番目以降の文に付ける減点(順位 1 つにつき、自然対数)。AI がはっきり好むときだけ辞書の 1 位から外す
/// (付けないと「くすりを飲む」「郵貯銀行」のように、読みは合っていて書き方だけが外れた)。
fn rank_penalty() -> f64 {
    knobs::number("ASTERIA_ENGINE_TYPO_RANK_PENALTY", 1.0)
}
/// ラティスのコストを対数確率(自然対数)に直す係数(Mozc のコストは約 -500 × log)。
pub(crate) const COST_PER_NAT: f64 = 500.0;
/// 今の 1 番目に子音が残る(「休みまs」)ときに要る差。残った子音は打ち間違いでしかないので、
/// かなになる直し方が同じくらい自然なら直す(2026-12-02、調整用のセットで外れた 59 問のうち 9 問がこれだった)。
const LEFTOVER_MARGIN: f64 = 0.0;
/// GPU のない PC で変換し直す直し方に要る良さ(自然対数)。打ったままより 90 倍ほどもっともらしいものだけ。正しく打った文で
/// 変換し直すのは 200 文に 1 文ほどなので、ふだんの待ちは延びない。3(20 倍)では、変換し直しても見分けられない書き換え
/// (「粗相した」→「そうした」、「増枠」→「増額」)が 12,000 文に 16 あった。4.5 では 8(docs/verification/typo-fix-20261223.md)。
const CONVERT_RATING: f64 = 4.5;
/// 同じく、変換し直す読みの数。2 つ目は、良さが 1 つ目と近いとき([`CONVERT_GAP`]、7 倍以内)だけ。離れた 2 つ目を変換しても、
/// 待ちが延びるだけで、直る文は増えない。
const CONVERT_READINGS: usize = 2;
const CONVERT_GAP: f64 = 2.0;
/// 1 つ目と 2 つ目の種類が違う(打ち間違いと英単語)ときの幅。どちらなのかは、辞書だけでは見分けにくい(「datanituite」→
/// 「方について」「dataについて」)。
const CONVERT_OTHER_GAP: f64 = 4.0;
/// 良さが [`CONVERT_RATING`] に足りない打ち間違いのうち、いちばん良いものも、ほかに直す所がなければ 1 つだけ変換し直す。辞書だけでは
/// 打ったままと見分けにくくても、mitsume の点ははっきり違うことが多い(「せっめいする」は「説明する」より 30 以上低い)。その代わり、
/// 直すのは差がとても大きいときだけにする。1 か所打ち間違えた 637 文のうち直る文が 457 → 499、正しく打った 3,000 文のうち
/// 変わる文は 7 → 8、変換し直す文は 25 文に 1 つ(docs/verification/cpu-accuracy-20270101.md)。
const DOUBTFUL_RATING: f64 = 1.5;
const DOUBTFUL_MARGIN: f64 = 20.0;
/// 2〜3 か所の打ち間違いを直すとき: 同じ所とみなすキーの隔たり、調べる所の数、所ごとの直し方の数、一度に直す数の上限。
const SAME_PLACE: usize = 3;
const PLACES: usize = 4;
const FIXES_PER_PLACE: usize = 4;
const MOST_FIXES: usize = 3;
/// 変換し直す時間がないとき、辞書だけで直してよい良さ(自然対数。約 3,000 倍)。
const SURE_RATING: f64 = 8.0;
/// 同じく、いつもそう打つもの(英単語を混ぜる・「ん」の後ろを n 2 つで打つ)に要る良さ。1 度きりの打ち間違い(起こりやすさは約
/// -4.8)より起こりやすく([`USUAL_CHANNEL`])、当てはまる文も限られるので、低くてよい。[`CONVERT_RATING`] と比べて、
/// 正しく打った 1,886 文のうち変換し直すのは 13 → 15 文で、書き換える文は増えない(docs/verification/english-words-20261224.md)。
fn convert_usual_rating() -> f64 {
    knobs::number("ASTERIA_ENGINE_USUAL_RATING", 1.0)
}
/// Shift の遅れとして別の候補に並べるのに要る良さ(自然対数)。打ったとおりの読みより、もっともらしいもの。
const LATE_SHIFT_RATING: f64 = 0.0;
/// よくある打ち間違いとみなす起こりやすさ(自然対数)。「ん」の打ち方の癖と、かな入力の Shift の遅れ([`shift_slips`])。
fn usual_channel() -> f64 {
    knobs::number("ASTERIA_ENGINE_USUAL_CHANNEL", -3.0)
}
/// 残った子音が、打った綴りのままで英語と読める(「SPクレーン」)ときに、打ち間違いとして直すのに要る差。
fn explained_margin() -> f64 {
    knobs::number("ASTERIA_ENGINE_EXPLAINED_MARGIN", 8.0)
}
/// Mozc が、文の頭に打ち終えたらすぐ英字に替えて、続きをかなで読む語(`ModeSwitchingHandler`)。
const SWITCHED_NAMES: [&str; 3] = ["google", "chrome", "android"];
/// 英単語を混ぜた読みで、辞書だけで見て、打ったままより悪くてもよい幅(自然対数)。かなの読みが辞書の語と同じになる英単語
/// (「data」→「だた」)は悪く見えるので、打ち間違いより広く取る。
const MIXED_SLACK: f64 = 6.0;
/// 文を AI の点で比べるときに、英単語を混ぜた文に足す分(自然対数)。AI は、日本語の文の中の英単語に、ふだん出る割合より低い点を
/// 付ける。3 でも、正しく打った 3,174 文のうち英単語に変わるのは 2 文(docs/verification/english-words-20261224.md)。4 では
/// 「ラーメンを食べたい」が「ramenを食べたい」になる。
fn english_prior() -> f64 {
    knobs::number("ASTERIA_ENGINE_ENGLISH_PRIOR", 2.0)
}
/// 英単語を混ぜた読みから AI に比べさせる文の数。打ち間違いの直しの分に足す。
const MIXED_READINGS: usize = 3;

/// 打ったキーの読み方の仮説。打ち間違いを直したものと、英単語を混ぜたもの。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hypothesis {
    /// 読み(カタカナ)。英単語 1 つを 1 文字の印で表す([`Hypothesis::spell`] で戻す)。
    pub reading: String,
    /// 英単語。打ち間違いの直しでは空。
    pub words: Vec<Word>,
    /// この読みのつもりで、このキーを打つ起こりやすさ(自然対数。打ったままの読みとの比)。
    pub channel: f64,
    /// 辞書のコストのうち、印の分を英単語の出やすさに直すもの(自然対数)。
    pub credit: f64,
    /// 離れた 2〜3 か所を直したもの。
    pub several: bool,
}

/// 打ち間違いと、日本語に混ぜて打った英単語を直す道具。
pub struct TypoFixer {
    table: std::sync::Arc<RomajiTable>,
    channel: TypoChannel,
    /// 混ぜて打つ英単語。空なら探さない。
    pub words: EnglishWords,
    /// 直すのに要る差(自然対数)。打ち間違いの起こりやすさ(1 か所で約 -4.8)に加えて要る分([`default_margin`])。
    pub margin: f64,
}

impl Default for TypoFixer {
    fn default() -> Self {
        Self {
            table: std::sync::Arc::new(RomajiTable::mozc()),
            channel: TypoChannel::default(),
            words: EnglishWords::default(),
            margin: default_margin(),
        }
    }
}

/// 正しく打った文を書き換える損を、直し損ねる損の 9 倍と見る(9:1 = 確からしさ 0.9。辞書だけの補正と同じ。docs/adr/0089)。
/// 前は差 0 で直していて、人が書いた正しい文を 2,600 文に 6 件書き換えた(「知る旅に」→「するたびに」。差は最大 1.4)。
/// 9 倍にすると 6 件とも起きず、打ち間違い 241 文のうち直るのは 200 → 197(docs/verification/typo-fix-20261223.md)。
fn default_margin() -> f64 {
    knobs::number("ASTERIA_ENGINE_TYPO_MARGIN", 9f64.ln())
}

/// 直した結果。
#[derive(Debug, Clone, PartialEq)]
pub struct TypoFix {
    /// 直した読み(カタカナ)。
    pub reading: String,
    /// 直した文。
    pub surface: String,
    /// 文節に分けたもの(画面の読みの文字数と、表記)。
    pub segments: Vec<(usize, String)>,
    /// 打ち間違いの起こりやすさ(打ったままとの対数比)。
    pub channel: f64,
}

impl TypoFixer {
    /// キーの並びをかな(カタカナ)にする。かなにならないキーが残れば `None`。
    pub fn reading_of(&self, keys: &str) -> Option<String> {
        let r = self.raw_reading_of(keys);
        (!r.is_empty() && !r.contains(|c: char| c.is_ascii_alphabetic())).then_some(r)
    }

    /// キーの並びをかな(カタカナ)にする。かなにならないキーは英字のまま残す(「ヤスミマs」)。
    pub fn raw_reading_of(&self, keys: &str) -> String {
        crate::hira_to_kata(KanaTrace::new(&self.table, keys).kana())
    }

    /// `typed`(小文字)を打つと、画面の読みが `shown` になるか。`raw` は `typed` の読み。残った子音や句読点の全角・半角は
    /// そろえて比べる。
    fn reads_as(&self, typed: &str, raw: &str, shown: &str) -> bool {
        let shown = fold_letters(shown);
        let switched = || {
            SWITCHED_NAMES.iter().any(|name| {
                (typed.strip_prefix(name).zip(shown.strip_prefix(name)))
                    .is_some_and(|(keys, rest)| fold_letters(&self.raw_reading_of(keys)) == rest)
            })
        };
        fold_letters(raw) == shown || switched()
    }

    /// 1 か所だけ手を入れたキーの並び(と、かなの単位で 1 か所だけ手を入れたもの)の、読み → 打ち間違いの起こりやすさ
    /// (読みごとに最大)。起こりやすい順。キーで手を入れるのは英字と、伸ばす音の `-` だけ(足すのはどこにでも)。
    ///
    /// 40 キーで 2,000 通りほどになる。かなは手を入れた所の近くだけ読み直す([`KanaTrace`])。
    pub fn hypotheses(&self, typed: &str, typed_reading: &str) -> Vec<(String, f64)> {
        if !typed.is_ascii() {
            return Vec::new();
        }
        let trace = KanaTrace::new(&self.table, typed);
        let marks = style_marks(typed_reading);
        let mut scorer = TypoScorer::new(self.channel);
        let mut best: HashMap<String, f64> = HashMap::new();
        let mut keys = String::with_capacity(typed.len() + 1);
        // `from..to` 番目のキーを `with` に替えてみる。
        let mut attempt = |from: usize, to: usize, with: &[u8]| {
            let mut inserted = ['\0'; 2];
            for (slot, &k) in inserted.iter_mut().zip(with) {
                *slot = char::from(k);
            }
            let inserted = &inserted[..with.len()];
            let reading = trace.replaced(from, to, inserted);
            // かなにならないキーが残る並びは試さない。
            if reading.is_empty()
                || reading == typed_reading
                || reading.bytes().any(|b| b.is_ascii_alphabetic())
                || (with.iter().any(|k| b"xlz".contains(k)) && style_marks(&reading) > marks)
            {
                return;
            }
            keys.clear();
            keys.push_str(&typed[..from]);
            keys.extend(inserted);
            keys.push_str(&typed[to..]);
            let channel = scorer.log_ratio(typed, &keys);
            if channel.is_finite() {
                let e = best.entry(reading).or_insert(f64::NEG_INFINITY);
                *e = e.max(channel);
            }
        };
        // わざと伸ばした音を縮めた読み。かなの重ね打ちとしても試さない。
        let shortened: HashSet<String> = (0..typed.len())
            .filter(|i| is_stretched(typed.as_bytes(), *i))
            .map(|i| crate::hira_to_kata(&trace.replaced(i, i + 1, &[])))
            .collect();
        each_edit(typed.as_bytes(), &mut attempt);
        // 「ん」の後ろのな行を、いつも n 2 つで打つ癖(「minnagaannai」→「みんなが案内」)。何か所あっても 1 回と数える。
        for fixed in triple_n(typed) {
            let reading = crate::hira_to_kata(KanaTrace::new(&self.table, &fixed).kana());
            if !has_letters(&reading) {
                let e = best.entry(reading).or_insert(f64::NEG_INFINITY);
                *e = e.max(double_n_channel());
            }
        }
        self.add_kana_slips(typed_reading, &shortened, &mut best);
        in_order(best)
    }

    /// 離れた 2〜3 か所の打ち間違いを直した読み。1 か所ずつ直したもののうち、まわりだけを辞書で見てはっきり良くなるものを
    /// 所ごとに集め、組み合わせる。どの 2 か所かを全部試すと 400 万通りになる。
    fn several_fixes(
        &self,
        typed: &str,
        typed_reading: &str,
        rater: &mut Rater,
    ) -> Vec<Hypothesis> {
        let trace = KanaTrace::new(&self.table, typed);
        let mut scorer = TypoScorer::new(self.channel);
        let marks = style_marks(typed_reading);
        // 直した読みに残ってよい子音の数。もう 1 か所の打ち間違いの分は、残っていてよい。
        let letters = |reading: &str| reading.bytes().filter(u8::is_ascii_alphabetic).count();
        let left = letters(trace.kana());
        let with_edit = |keys: &str, edit: &Edit| {
            let mut out = keys[..edit.from].to_owned();
            out.extend(edit.with().iter().copied().map(char::from));
            out.push_str(&keys[edit.to..]);
            out
        };
        let mut good: Vec<(f64, Edit)> = Vec::new();
        let mut seen: HashMap<String, usize> = HashMap::new();
        each_edit(typed.as_bytes(), &mut |from, to, with| {
            let edit = Edit::new(from, to, with);
            let chars: Vec<char> = with.iter().copied().map(char::from).collect();
            let reading = trace.replaced(from, to, &chars);
            if reading.is_empty()
                || reading == typed_reading
                || letters(&reading) > left
                || style_marks(&reading) > marks
            {
                return;
            }
            let channel = scorer.log_ratio(typed, &with_edit(typed, &edit));
            let hypothesis = Hypothesis {
                reading,
                channel,
                ..Hypothesis::default()
            };
            let Some(rating) = (channel.is_finite().then(|| rater.beside(&hypothesis, NEAR)))
                .flatten()
                .filter(|rating| *rating > 0.0)
            else {
                return;
            };
            match seen.entry(hypothesis.reading) {
                std::collections::hash_map::Entry::Occupied(at) => {
                    let old = &mut good[*at.get()];
                    if old.0 < rating {
                        *old = (rating, edit);
                    }
                }
                std::collections::hash_map::Entry::Vacant(at) => {
                    at.insert(good.len());
                    good.push((rating, edit));
                }
            }
        });
        good.sort_by(|a, b| b.0.total_cmp(&a.0));
        // 所ごとにまとめる。
        let mut places: Vec<Vec<Edit>> = Vec::new();
        for (_, edit) in good {
            let same = |p: &Vec<Edit>| p[0].from.abs_diff(edit.from) <= SAME_PLACE;
            match places.iter().position(same) {
                Some(at) if places[at].len() < FIXES_PER_PLACE => places[at].push(edit),
                None if places.len() < PLACES => places.push(vec![edit]),
                _ => {}
            }
        }
        // 1 か所も直さないものから始めて、所ごとに、直さないか、どれかで直す。
        let mut sets: Vec<Vec<&Edit>> = vec![Vec::new()];
        for place in &places {
            let more: Vec<Vec<&Edit>> = (sets.iter().filter(|set| set.len() < MOST_FIXES))
                .flat_map(|set| place.iter().map(|edit| [&set[..], &[edit]].concat()))
                .collect();
            sets.extend(more);
        }
        (sets.into_iter().filter(|set| set.len() > 1))
            .filter_map(|mut set| {
                set.sort_by_key(|edit| std::cmp::Reverse(edit.from));
                if set.windows(2).any(|w| w[1].to > w[0].from) {
                    return None;
                }
                let keys = (set.iter()).fold(typed.to_owned(), |keys, e| with_edit(&keys, e));
                let reading = self.reading_of(&keys)?;
                let channel = scorer.log_ratio(typed, &keys);
                (reading != typed_reading && channel.is_finite()).then(|| Hypothesis {
                    reading,
                    channel,
                    several: true,
                    ..Hypothesis::default()
                })
            })
            .collect()
    }

    /// かなの単位の打ち間違い(同じかなを 2 度打つ・隣どうしのかなの入れ替え・濁点や「ゃゅょ」の抜け)を `best` に足す。ローマ字の
    /// キーで見ると 2 か所以上になるので、キーの側では試していない。
    fn add_kana_slips(
        &self,
        typed_reading: &str,
        shortened: &HashSet<String>,
        best: &mut HashMap<String, f64>,
    ) {
        if has_letters(typed_reading) || typed_reading.chars().count() < MIN_SLIP_CHARS {
            return;
        }
        let typed = asteria_common::kana::kata_to_hira(typed_reading);
        for (reading, channel) in kana_slip_hypotheses(&typed, self.channel) {
            let reading = crate::hira_to_kata(&reading);
            if !shortened.contains(&reading) {
                let e = best.entry(reading).or_insert(f64::NEG_INFINITY);
                *e = e.max(channel);
            }
        }
    }

    /// 決まり文句の 2〜3 か所の打ち間違いを直した読み([`crate::phrases`])。
    fn phrase_hypotheses(&self, typed: &str, typed_reading: &str) -> Vec<Hypothesis> {
        let mut scorer = TypoScorer::new(self.channel);
        (crate::phrases::repaired(typed).into_iter())
            .filter_map(|keys| {
                let reading = self.reading_of(&keys)?;
                let channel = scorer.log_ratio(typed, &keys);
                (reading != typed_reading && channel.is_finite()).then(|| Hypothesis {
                    reading,
                    channel,
                    ..Hypothesis::default()
                })
            })
            .collect()
    }

    /// [`Self::hypotheses`] の、かな入力のもの。
    fn kana_hypotheses(
        &self,
        typed: &KanaTyped,
        typed_reading: &str,
        rater: &mut Rater,
    ) -> Vec<(String, f64)> {
        // 「なあ」と「なぁ」は、書き方の好み。「きゅぅ」は、Shift を離すのが遅れただけ。
        let style = |reading: &str| style_marks(reading) - reading.matches("ュゥ").count();
        let marks = style(typed_reading);
        let mut shift = typed.shift_fixes(self.channel, shift_slips());
        shift.retain(|fix| style(&fix.reading) == marks);
        let many = many_shift_fixes(typed, &shift, rater);
        let mut best: HashMap<String, f64> = HashMap::new();
        let fixes = (shift.into_iter().chain(many)).map(|fix| (fix.reading, fix.channel));
        for (reading, channel) in fixes.chain(typed.key_fixes(self.channel)) {
            if reading != typed_reading && style(&reading) == marks {
                let e = best.entry(reading).or_insert(f64::NEG_INFINITY);
                *e = e.max(channel);
            }
        }
        self.add_kana_slips(typed_reading, &HashSet::new(), &mut best);
        in_order(best)
    }

    /// 打ったままの文 `typed_surface`(読み `typed_reading`)より、直した文がはっきり自然なら返す。
    #[allow(clippy::too_many_arguments)]
    pub fn fix(
        &self,
        dict: &Dictionary,
        scorer: &mut dyn Scorer,
        typed: &str,
        typed_reading: &str,
        typed_surface: &str,
        left_context: &str,
        cancel: &CancelToken,
    ) -> Option<TypoFix> {
        let plan = self.prepare(dict, typed, typed_reading, cancel)?;
        self.decide(dict, plan, scorer, typed_surface, left_context, cancel)
    }

    /// もっともらしい直し方(読み)を選ぶ(CPU だけ。AI で文を選び直している間に、別のスレッドで選べる。2026-12-02)。
    /// 今の 1 番目の文はまだ要らない。
    pub fn prepare(
        &self,
        dict: &Dictionary,
        typed: &str,
        typed_reading: &str,
        cancel: &CancelToken,
    ) -> Option<TypoPlan> {
        if typed.len() < MIN_KEYS || typed.len() > MAX_KEYS || !typed.is_ascii() {
            return None;
        }
        // 打ったままの読み。子音が残ること(「ヤスミマｓ」)もある。
        let raw = self.raw_reading_of(typed);
        if raw.is_empty() || !self.reads_as(typed, &raw, typed_reading) {
            return None;
        }
        let raw_has_letters = raw.chars().any(|c| c.is_ascii_alphabetic());
        let started = std::time::Instant::now();
        let mut rater = Rater::new(dict, typed_reading);
        let mixed = (self.words).mix(&self.table, typed, |base, h| match base {
            Some(base) => rater.gain(base, h),
            None if raw_has_letters => rater.whole(h),
            None => rater.beside(h, WIDE),
        });
        let t_mixed = started.elapsed();
        let slips = self.hypotheses(typed, typed_reading);
        let mut few = mixed;
        few.extend(self.phrase_hypotheses(typed, typed_reading));
        if !knobs::is_off("ASTERIA_ENGINE_SEVERAL_FIXES") {
            few.extend(self.several_fixes(typed, typed_reading, &mut rater));
        }
        self.plan(
            rater,
            (typed, typed_reading),
            raw_has_letters,
            few,
            slips,
            (started, t_mixed),
            cancel,
        )
    }

    /// [`Self::prepare`] の、かな入力のもの。英単語は混ぜて打てない。
    pub fn prepare_kana(
        &self,
        dict: &Dictionary,
        typed: &str,
        kana: &KanaTyped,
        typed_reading: &str,
        cancel: &CancelToken,
    ) -> Option<TypoPlan> {
        if kana.len() > MAX_KEYS {
            return None;
        }
        let started = std::time::Instant::now();
        let mut rater = Rater::new(dict, typed_reading);
        let slips = self.kana_hypotheses(kana, typed_reading, &mut rater);
        self.plan(
            rater,
            (typed, typed_reading),
            false,
            Vec::new(),
            slips,
            (started, std::time::Duration::ZERO),
            cancel,
        )
    }

    /// 直し方 `few`(英単語を混ぜたものと、決まり文句)と `slips` から、もっともらしいものを残す。`few` は数が少ないので、全部を調べる。
    #[allow(clippy::too_many_arguments)]
    fn plan(
        &self,
        mut rater: Rater,
        (typed, typed_reading): (&str, &str),
        raw_has_letters: bool,
        few: Vec<Hypothesis>,
        mut slips: Vec<(String, f64)>,
        (started, t_mixed): (std::time::Instant, std::time::Duration),
        cancel: &CancelToken,
    ) -> Option<TypoPlan> {
        if slips.len() > MAX_READINGS {
            let mut promising: Vec<_> = (slips.into_iter())
                .map(|(reading, channel)| (channel + rater.doubt(&reading), (reading, channel)))
                .collect();
            promising.sort_by(|a, b| b.0.total_cmp(&a.0));
            promising.truncate(MAX_READINGS);
            slips = promising.into_iter().map(|(_, slip)| slip).collect();
        }
        let t_slips = started.elapsed();
        let (n_few, n_slips) = (few.len(), slips.len());
        let slips = slips.into_iter().map(|(reading, channel)| Hypothesis {
            reading,
            channel,
            ..Hypothesis::default()
        });
        let mut likely = Likely::default();
        for hypothesis in few.into_iter().chain(slips) {
            if cancel.is_cancelled() {
                return None;
            }
            // 残った子音は、打ったままの読みと比べられない。直し方どうしを比べる。
            if raw_has_letters {
                if let Some(rating) = rater.whole(&hypothesis) {
                    likely.leftover.push(Guess {
                        rating,
                        hypothesis: hypothesis.clone(),
                    });
                }
            }
            let slack = match hypothesis.kind() {
                Kind::Typo
                    if !(rater.beside(&hypothesis, NEAR)).is_some_and(|r| r > -NEAR_SLACK) =>
                {
                    continue;
                }
                Kind::Typo => WIDE_SLACK,
                Kind::Mixed => MIXED_SLACK,
            };
            if let Some(rating) = rater.beside(&hypothesis, WIDE).filter(|r| *r > -slack) {
                likely.normal.push(Guess { rating, hypothesis });
            }
        }
        if knobs::timing() {
            eprintln!(
                "[prep-time] keys={} few={n_few} slips={n_slips} kept={} mixed_ms={:.1} slips_ms={:.1} lattice_ms={:.1}",
                typed.len(),
                likely.normal.len(),
                ms(t_mixed),
                ms(t_slips - t_mixed),
                ms(started.elapsed() - t_slips),
            );
        }
        Some(TypoPlan {
            typed: typed.to_owned(),
            typed_reading: typed_reading.to_owned(),
            raw_has_letters,
            likely,
            n_hyps: n_few + n_slips,
        })
    }

    /// `prepare` で選んだ読みから文を作り、今の 1 番目の文 `typed_surface` と AI で比べる。
    #[allow(clippy::too_many_arguments)]
    pub fn decide(
        &self,
        dict: &Dictionary,
        plan: TypoPlan,
        scorer: &mut dyn Scorer,
        typed_surface: &str,
        left_context: &str,
        cancel: &CancelToken,
    ) -> Option<TypoFix> {
        // 今の 1 番目に子音が残っているときだけ(Mozc の側の補正で「西九州新幹線」のように直っていれば、ふつうに比べる。
        // 直っている文まで差 0 で置き換えて 4 問外した、2026-12-02)。
        let leftover = plan.raw_has_letters && has_letters(typed_surface);
        if plan.best(leftover, None).is_empty() {
            return None;
        }
        let started = std::time::Instant::now();
        let margin = if leftover {
            LEFTOVER_MARGIN
        } else {
            self.margin
        };
        let plan = &plan;
        let base = Base::new(dict, &plan.typed_reading, typed_surface);
        let pick = |kind: Kind, readings: usize, sentences: usize| {
            let (several, single): (Vec<&Guess>, Vec<&Guess>) =
                (plan.best(leftover, Some(kind)).into_iter()).partition(|g| g.hypothesis.several);
            let guesses =
                (single.into_iter().take(readings)).chain(several.into_iter().take(readings));
            let mut pool = expand(dict, base.as_ref(), guesses, SENTENCES);
            pool.sort_by(|a, b| b.rating.total_cmp(&a.rating));
            // 2〜3 か所を直した文は、手を入れた分だけ辞書では良く見える。半分までにして、1 か所を直した文を押し出さない。
            let of_several = pool.iter().filter(|p| p.hypothesis.several).count();
            let mut room = room_for_several(sentences, pool.len() - of_several);
            pool.retain(|p| {
                !p.hypothesis.several || {
                    let fits = room > 0;
                    room = room.saturating_sub(1);
                    fits
                }
            });
            pool.truncate(sentences);
            pool
        };
        let mut pool = pick(Kind::Typo, READINGS, crate::effort::typo_budget());
        pool.extend(pick(Kind::Mixed, MIXED_READINGS, MIXED_READINGS));
        let label = format!(
            "typed={} hyps={} aligned={} expand={:.1}",
            plan.typed,
            plan.n_hyps,
            base.is_some(),
            ms(started.elapsed())
        );
        let best = compare(
            pool,
            margin,
            scorer,
            &label,
            typed_surface,
            left_context,
            cancel,
        )?;
        Some(self.fixed(dict, plan, best.hypothesis, best.surface))
    }

    /// かな入力で Shift を押すのが 1 か所だけ遅れたと読める文(「びよういん」の「病院」)と、その読み。打ったとおりの文を 1 番目に
    /// 残すときに、別の候補として並べる(#497)。打ったとおりより、辞書だけで見てもっともらしいものだけ。
    pub fn late_shift(
        &self,
        dict: &Dictionary,
        plan: &TypoPlan,
        typed_surface: &str,
    ) -> Option<(String, String)> {
        let guess = (plan.best(false, Some(Kind::Typo)).into_iter())
            .find(|g| g.hypothesis.channel > usual_channel() && g.rating > LATE_SHIFT_RATING)?;
        let base = Base::new(dict, &plan.typed_reading, typed_surface);
        let made = expand(dict, base.as_ref(), std::iter::once(guess), 1);
        Some((
            guess.hypothesis.reading.clone(),
            made.into_iter().next()?.surface,
        ))
    }

    /// 仮説 `hypothesis` で直した文 `surface`。英単語を混ぜた文の読みは、打ったまま(画面の読みと同じ)にする。
    fn fixed(
        &self,
        dict: &Dictionary,
        plan: &TypoPlan,
        hypothesis: &Hypothesis,
        surface: String,
    ) -> TypoFix {
        let (reading, segments) = match hypothesis.kind() {
            // 読みが画面と違うので、文節に分けても対応が付かない。
            Kind::Typo => (
                hypothesis.reading.clone(),
                vec![(plan.typed_reading.chars().count(), surface.clone())],
            ),
            Kind::Mixed => (
                plan.typed_reading.clone(),
                hypothesis.segments(&self.table, dict, &plan.typed, &surface),
            ),
        };
        TypoFix {
            reading,
            surface,
            segments,
            channel: hypothesis.channel,
        }
    }

    /// 文を見比べる AI がない PC(GPU なし)での決め方。直した読みを `convert` で変換し直し、その点数とキーを打つ起こりやすさの
    /// 和を、打ったままの読みの点数 `typed_score` と比べる。1 回の変換が重いので、辞書だけで見てもはっきりもっともらしい
    /// 直し方([`CONVERT_RATING`])だけを試す。
    ///
    /// `convert` は、読み(カタカナ。混ぜて打った英単語は、打った綴りのまま)の 1 番目の文と点数(自然対数)。時間が足りなければ
    /// `None` を返し、1 つも変換し直せなかったときは辞書だけで決める。
    pub fn decide_by_converting(
        &self,
        dict: &Dictionary,
        plan: TypoPlan,
        typed_surface: &str,
        typed_score: f64,
        mut convert: impl FnMut(&str, Kind) -> Option<(String, f64)>,
    ) -> Option<TypoFix> {
        let leftover = plan.raw_has_letters;
        let mut guesses = plan.best(leftover, None);
        let needed = |channel: f64| {
            if channel > usual_channel() {
                convert_usual_rating()
            } else {
                CONVERT_RATING
            }
        };
        let likely = |g: &Guess| leftover || g.rating >= needed(g.hypothesis.channel);
        let doubtful = (guesses.iter().copied()).find(|g| {
            !likely(g) && g.hypothesis.kind() == Kind::Typo && g.rating >= DOUBTFUL_RATING
        });
        guesses.retain(|g| likely(g));
        // 今の文に残った英字が、そのまま英単語として読めるもの(「spクレーン」)。同じ読みなので、変換し直さずに、書き方だけを
        // そろえる(「SPクレーン」)。「dxwosusumeru」は、打ったままだと「dxwおすすめる」、英単語なら「dxをすすめる」で、同じ
        // 読みではない。
        let typed_reading = fold_letters(&plan.typed_reading);
        let spell = |g: &&Guess| {
            let hypothesis = &g.hypothesis;
            let same = hypothesis.kind() == Kind::Mixed
                && fold_letters(&hypothesis.letters(&plan.typed)) == typed_reading;
            (same.then(|| hypothesis.respell(&plan.typed, typed_surface))).flatten()
        };
        let explained = (guesses.iter()).find_map(|g| Some((*g, spell(g)?)));
        let top = guesses.first().map_or(0.0, |g| g.rating);
        guesses.retain(|g| g.rating >= top - CONVERT_OTHER_GAP && spell(g).is_none());
        let near = |g: &Guess| g.rating >= top - CONVERT_GAP;
        if !guesses.first().is_some_and(|g| near(g)) {
            guesses.clear();
        }
        // 2 つ目は、違う種類のうちいちばん良いもの。なければ、1 つ目と近いもの。
        let first = guesses.first().map(|g| g.hypothesis.kind());
        match (guesses.iter()).position(|g| Some(g.hypothesis.kind()) != first) {
            Some(other) => guesses.swap(1, other),
            None => guesses.retain(|g| near(g)),
        }
        let margin = |kind| match kind {
            _ if !leftover => self.margin,
            Kind::Typo if explained.is_some() => explained_margin(),
            _ => LEFTOVER_MARGIN,
        };
        let mut best: Option<(f64, &Hypothesis, String)> = None;
        let mut converted = false;
        for Guess { rating, hypothesis } in guesses.iter().take(CONVERT_READINGS) {
            let kind = hypothesis.kind();
            let reading = hypothesis.letters(&plan.typed);
            let Some((surface, score)) = convert(&reading, kind) else {
                break;
            };
            converted = true;
            let Some(surface) = hypothesis.respell(&plan.typed, &surface) else {
                continue;
            };
            let gain = score + hypothesis.weight() - typed_score;
            if knobs::trace() {
                eprintln!(
                    "[typo] typed={} rate={rating:.2} ch={:.2} gain={gain:.2} {surface} ({reading})",
                    plan.typed, hypothesis.channel
                );
            }
            if gain > margin(kind)
                && surface != typed_surface
                && best.as_ref().map_or(true, |(b, ..)| gain > *b)
            {
                best = Some((gain, hypothesis, surface));
            }
        }
        let best = best.map(|(_, hypothesis, surface)| (hypothesis, surface));
        let best = best.or_else(|| explained.map(|(guess, surface)| (&guess.hypothesis, surface)));
        if let (None, Some(guess), true) = (&best, doubtful, converted || guesses.is_empty()) {
            let hypothesis = &guess.hypothesis;
            let (surface, score) = convert(&hypothesis.letters(&plan.typed), Kind::Typo)?;
            let gain = score + hypothesis.weight() - typed_score;
            if knobs::trace() {
                eprintln!(
                    "[typo] typed={} rate={:.2} gain={gain:.2} {surface} (doubtful)",
                    plan.typed, guess.rating
                );
            }
            let surface = hypothesis.respell(&plan.typed, &surface)?;
            return (gain > DOUBTFUL_MARGIN && surface != typed_surface)
                .then(|| self.fixed(dict, &plan, hypothesis, surface));
        }
        // 変換し直す時間がなかった。辞書だけで決める。
        let sure = || {
            let guess = (guesses.first()).filter(|g| leftover || g.rating >= SURE_RATING)?;
            let base = Base::new(dict, &plan.typed_reading, typed_surface);
            let made = expand(dict, base.as_ref(), std::iter::once(*guess), 1);
            Some((&guess.hypothesis, made.into_iter().next()?.surface))
        };
        let (hypothesis, surface) = best.or_else(|| if converted { None } else { sure() })?;
        (surface != typed_surface).then(|| self.fixed(dict, &plan, hypothesis, surface))
    }
}

/// キーの並びの、1 か所の直し方: `from..to` 番目のキーを、0〜2 個のキーに替える。
#[derive(Debug, Clone, Copy, PartialEq)]
struct Edit {
    from: usize,
    to: usize,
    keys: [u8; 2],
    len: usize,
}

impl Edit {
    fn new(from: usize, to: usize, with: &[u8]) -> Self {
        let mut keys = [0; 2];
        keys[..with.len()].copy_from_slice(with);
        Self {
            from,
            to,
            keys,
            len: with.len(),
        }
    }

    fn with(&self) -> &[u8] {
        &self.keys[..self.len]
    }
}

/// 1 か所だけ手を入れる直し方を、全部試す(`from..to` 番目のキーを、渡したキーに替える)。手を入れるのは英字と、伸ばす音の `-` だけ
/// (足すのはどこにでも)。
fn each_edit(typed: &[u8], attempt: &mut impl FnMut(usize, usize, &[u8])) {
    let editable = |key: u8| key.is_ascii_lowercase() || key == b'-';
    for (i, &key) in typed.iter().enumerate() {
        if !editable(key) {
            continue;
        }
        // 余分に打った(消す)。わざと伸ばした音は縮めない。
        if !is_stretched(typed, i) {
            attempt(i, i + 1, &[]);
        }
        // 隣どうしの入れ替え。
        if let Some(&next) = typed.get(i + 1) {
            if editable(next) && next != key {
                attempt(i, i + 2, &[next, key]);
            }
        }
        // 別のキーを打った(置き換え)。
        if key != b'-' {
            for c in (b'a'..=b'z').filter(|c| *c != key) {
                attempt(i, i + 1, &[c]);
            }
        }
    }
    // 打ち抜けた(足す)。
    for i in 0..=typed.len() {
        for c in (b'a'..=b'z').chain(*b"-") {
            attempt(i, i, &[c]);
        }
    }
}

/// 3 か所以上の Shift のずれ(「ちよつとまつて」)を直した読み。1〜2 か所を直したもの `fixes` のうち、辞書で見て良くなるものを、良い順に
/// 重ねていく。どの 3 か所かを全部試すと多すぎる。
fn many_shift_fixes(typed: &KanaTyped, fixes: &[ShiftFix], rater: &mut Rater) -> Vec<ShiftFix> {
    let mut better: Vec<(f64, &ShiftFix)> = (fixes.iter())
        .filter_map(|fix| {
            let hypothesis = Hypothesis {
                reading: fix.reading.clone(),
                channel: fix.channel,
                ..Hypothesis::default()
            };
            Some((rater.beside(&hypothesis, NEAR)?, fix))
        })
        .filter(|(rating, _)| *rating > 0.0)
        .collect();
    better.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut better = better.into_iter().map(|(_, fix)| fix);
    let Some(mut all) = better.next().cloned() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for fix in better {
        if let Some(more) = typed.both(&all, fix) {
            all = more;
            if all.count() > 2 {
                out.push(all.clone());
            }
        }
    }
    out
}

/// AI に比べさせる `all` 文のうち、2〜3 か所を直した文に使ってよい数。1 か所を直した文(`single` 文)が余した分も使う。
fn room_for_several(all: usize, single: usize) -> usize {
    (all / 2).max(all.saturating_sub(single))
}

/// 読みごとの起こりやすさを、起こりやすい順に並べる。
fn in_order(best: HashMap<String, f64>) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = best.into_iter().collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// 直した文の候補 `pool` のうち、打ち間違いの起こりやすさを足しても、今の 1 番目の文 `current` より `margin`(自然対数)を
/// 超えて自然なもの。なければ、大文字と小文字だけの違い(「pdfを開く」→「PDFを開く」)を、よく使う表記にそろえる。
/// 文を見比べる AI がないときと、打ち切られたときは直さない。
fn compare<'a>(
    mut pool: Vec<Proposal<'a>>,
    margin: f64,
    scorer: &mut dyn Scorer,
    label: &str,
    current: &str,
    left_context: &str,
    cancel: &CancelToken,
) -> Option<Proposal<'a>> {
    pool.retain(|p| p.surface != current);
    if cancel.is_cancelled() {
        return None;
    }
    // どの候補でも今の文と同じ終わりの所は、読ませない。
    let rest = pool.iter().map(|p| p.rest).min()?;
    let started = std::time::Instant::now();
    let texts: Vec<String> = std::iter::once(current)
        .chain(pool.iter().map(|p| p.surface.as_str()))
        .map(|s| {
            let s = &s[..s.len() - rest];
            // 文の終わりの「。」を「る」と打つと(かな入力)、付けた「。」(closing.rs)と重なる。
            s.strip_suffix("。。")
                .map_or_else(|| s.to_owned(), |s| format!("{s}。"))
        })
        .collect();
    let lm = scorer.lm_scores(left_context, &texts, cancel)?;
    if lm.len() != texts.len() {
        return None;
    }
    let base = f64::from(lm[0]);
    if knobs::timing() {
        eprintln!(
            "[typo-time] {label} texts={} llm={:.1}",
            texts.len(),
            ms(started.elapsed())
        );
    }
    if knobs::trace() {
        eprintln!("[typo] {label} rest={rest} base={base:.2} {current}");
        for (p, lm) in pool.iter().zip(&lm[1..]) {
            eprintln!(
                "[typo]   penalty={:.2} ch={:.2} lm={lm:.2} rate={:.2} {} ({})",
                p.penalty, p.hypothesis.channel, p.rating, p.surface, p.hypothesis.reading
            );
        }
    }
    let mut best: Option<(f64, usize)> = None;
    for (n, (p, &lm)) in pool.iter().zip(&lm[1..]).enumerate() {
        let total = f64::from(lm) + p.hypothesis.weight() + p.penalty;
        if total - base > margin && best.map_or(true, |(b, _)| total > b) {
            best = Some((total, n));
        }
    }
    let same = |p: &Proposal| fold_letters(&p.surface) == fold_letters(current);
    let best = best
        .map(|(_, n)| n)
        .or_else(|| pool.iter().position(same))?;
    Some(pool.swap_remove(best))
}

/// 良さを付けた仮説。
#[derive(Debug, Clone, PartialEq)]
pub struct Guess {
    /// 良さ(自然対数)。
    pub rating: f64,
    pub hypothesis: Hypothesis,
}

/// 仮説の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 打ち間違いを直したもの。
    Typo,
    /// 英単語を混ぜたもの。
    Mixed,
}

impl Hypothesis {
    /// 辞書のコストのほかの良さ。
    fn prior(&self) -> f64 {
        self.channel + self.credit
    }

    /// 文の AI の点に足す分。
    fn weight(&self) -> f64 {
        self.channel
            + match self.kind() {
                Kind::Typo => 0.0,
                Kind::Mixed => english_prior(),
            }
    }

    /// 辞書のコストを求める読み。英単語の印は、どれも同じ字にそろえる。
    fn chars(&self) -> Vec<char> {
        let same = |c| {
            if (MARK..='\u{F8FF}').contains(&c) {
                MARK
            } else {
                c
            }
        };
        self.reading.chars().map(same).collect()
    }

    pub fn kind(&self) -> Kind {
        if self.words.is_empty() {
            Kind::Typo
        } else {
            Kind::Mixed
        }
    }
}

/// AI に比べさせる文。
struct Proposal<'a> {
    /// 良さ(自然対数)。読みの良さと、その読みの中での文の良さ。
    rating: f64,
    /// 同じ読みの 2 番目以降の文に付ける減点。
    penalty: f64,
    /// 今の文と同じで、読ませなくてよい終わりの長さ([`Rewrite::rest`])。
    rest: usize,
    surface: String,
    hypothesis: &'a Hypothesis,
}

/// もっともらしい直し方。
#[derive(Default)]
struct Likely {
    /// ふだんの比べ方。打ったままの読みと比べて、大きくは悪くならないもの。
    normal: Vec<Guess>,
    /// 1 番目の文に子音が残るときの比べ方。打ったままの読みは文にならないので、直し方どうしを比べる。
    leftover: Vec<Guess>,
}

/// 仮説を、辞書のコストと、そのキーを打つ起こりやすさで評価する(自然対数)。
///
/// 前は 1 つの CPU で 46 ms ほどかかり、4 つに分けて動かしていた。コストだけを求めるようにして([`BestCost`])
/// 数 ms になったので、分けない(2026-12-22)。
struct Rater<'a> {
    costs: BestCost<'a>,
    /// 打ったままの読みと、その一部のコスト。
    typed: Vec<char>,
    typed_costs: HashMap<(usize, usize), Option<i64>>,
}

impl<'a> Rater<'a> {
    fn new(dict: &'a Dictionary, typed_reading: &str) -> Self {
        Self {
            costs: BestCost::new(dict, Config::default()),
            typed: typed_reading.chars().collect(),
            typed_costs: HashMap::new(),
        }
    }

    /// 読み全体の良さ。同じ文の仮説どうしでだけ比べられる。
    fn whole(&mut self, hypothesis: &Hypothesis) -> Option<f64> {
        let cost = self.costs.of(&hypothesis.chars())?;
        Some(hypothesis.prior() - cost as f64 / COST_PER_NAT)
    }

    /// 仮説 `base` に手を入れた仮説の、良くなった分の見積もり。手を入れた所の前後 [`NEAR`] 文字までのコストで比べる。
    fn gain(&mut self, base: &Hypothesis, hypothesis: &Hypothesis) -> Option<f64> {
        let (old, new) = (base.chars(), hypothesis.chars());
        let (prefix, suffix) = common_ends(&old, &new);
        let mut cost = |chars: &[char]| {
            let end = (chars.len() - suffix + NEAR).min(chars.len());
            self.costs.of(&chars[prefix.saturating_sub(NEAR)..end])
        };
        let gain = (cost(&old)? - cost(&new)?) as f64 / COST_PER_NAT;
        Some(gain + hypothesis.prior() - base.prior())
    }

    /// 読み `fixed` で直す所のまわりが、打ったままではどのくらい怪しいか(自然対数)。辞書のコストが高い所ほど、直して良くなる
    /// 見込みがある。
    fn doubt(&mut self, fixed: &str) -> f64 {
        let same = |(a, b): &(&char, char)| **a == *b;
        let at = self
            .typed
            .iter()
            .zip(fixed.chars())
            .take_while(same)
            .count();
        let (start, end) = (at.saturating_sub(NEAR), (at + NEAR).min(self.typed.len()));
        let (costs, typed) = (&mut self.costs, &self.typed);
        let cost =
            (self.typed_costs.entry((start, end))).or_insert_with(|| costs.of(&typed[start..end]));
        cost.map_or(f64::INFINITY, |cost| cost as f64 / COST_PER_NAT)
    }

    /// 打ったままの読みと比べた良さ。直した所と、その前後 `around` 文字までのコストで比べる。
    fn beside(&mut self, hypothesis: &Hypothesis, around: usize) -> Option<f64> {
        let chars = hypothesis.chars();
        let Self {
            costs,
            typed,
            typed_costs,
        } = self;
        let (prefix, suffix) = common_ends(typed, &chars);
        let start = prefix.saturating_sub(around);
        let typed_end = (typed.len() - suffix + around).min(typed.len());
        let end = (chars.len() - suffix + around).min(chars.len());
        let cost = costs.of(&chars[start..end])?;
        let typed_cost = (*typed_costs
            .entry((start, typed_end))
            .or_insert_with(|| costs.of(&typed[start..typed_end])))?;
        Some((typed_cost - cost) as f64 / COST_PER_NAT + hypothesis.prior())
    }
}

/// 仮説ごとに、`per_reading` 件までの文を作る。今の文を語に分けられれば(`base`)、直した所のまわりだけを
/// 変換し直す。分けられなければ全体を変換する。
fn expand<'a>(
    dict: &Dictionary,
    base: Option<&Base>,
    guesses: impl Iterator<Item = &'a Guess>,
    per_reading: usize,
) -> Vec<Proposal<'a>> {
    let penalty = rank_penalty();
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for Guess { rating, hypothesis } in guesses {
        let sentences = match base {
            Some(base) => base.rewrite(dict, &hypothesis.reading, per_reading),
            None => convert(dict, &hypothesis.reading, per_reading),
        };
        let best = sentences.first().map_or(0, |s| s.cost);
        for (rank, sentence) in sentences.into_iter().enumerate() {
            let Rewrite {
                surface,
                cost,
                rest,
            } = sentence;
            let surface = hypothesis.spell(&surface);
            if !surface.is_empty() && seen.insert(surface.clone()) {
                out.push(Proposal {
                    rating: rating - (cost - best) as f64 / COST_PER_NAT,
                    penalty: -penalty * rank as f64,
                    rest,
                    surface,
                    hypothesis,
                });
            }
        }
    }
    out
}

/// `TypoFixer::prepare` の結果。
pub struct TypoPlan {
    /// 打ったキー。
    typed: String,
    /// 打ったままの読み。
    typed_reading: String,
    raw_has_letters: bool,
    likely: Likely,
    n_hyps: usize,
}

impl TypoPlan {
    /// 良い順の仮説。`leftover` は、打ったままの読みに子音が残るとき(良さは、打ったままとの比ではない)。`kind` は種類(なければ
    /// すべて)。
    pub fn best(&self, leftover: bool, kind: Option<Kind>) -> Vec<&Guess> {
        let guesses = if leftover {
            &self.likely.leftover
        } else {
            &self.likely.normal
        };
        let mut out: Vec<&Guess> = (guesses.iter())
            .filter(|g| kind.map_or(true, |kind| g.hypothesis.kind() == kind))
            .collect();
        out.sort_by(|a, b| b.rating.total_cmp(&a.rating));
        out
    }
}

fn ms(d: std::time::Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// 英字(全角も)が残っているか。
fn has_letters(s: &str) -> bool {
    fold_letters(s).chars().any(|c| c.is_ascii_alphabetic())
}

/// `i` 番目のキーが、わざと伸ばした音か(「長ーい」の「ー」と、「よかったなああ」のように 3 つ以上つづく同じ母音)。
fn is_stretched(keys: &[u8], i: usize) -> bool {
    let key = keys[i];
    let same = |k: &&u8| **k == key;
    key == b'-'
        || b"aiueo".contains(&key)
            && keys[..i].iter().rev().take_while(same).count()
                + keys[i..].iter().take_while(same).count()
                >= 3
}

/// 書き方の好みで選ぶ字の数。前のかなの母音を小さく書いた字(「なぁ」「ねぇ」)と、`z.` などで打つ記号(「…」「→」)。
/// 「なあ」を「なぁ」にするのは、打ち間違いを直したことにならない。
fn style_marks(reading: &str) -> usize {
    const SAME_VOWEL: [(char, &str); 5] = [
        ('ァ', "アカガサザタダナハバパマヤラワァャヮ"),
        ('ィ', "イキギシジチヂニヒビピミリィ"),
        ('ゥ', "ウクグスズツヅヌフブプムユルヴゥュ"),
        ('ェ', "エケゲセゼテデネヘベペメレェ"),
        ('ォ', "オコゴソゾトドノホボポモヨロヲォョ"),
    ];
    let mut before = None;
    reading
        .chars()
        .filter(|&c| {
            let before = before.replace(c);
            "…‥〜・←↓↑→『』".contains(c)
                || SAME_VOWEL
                    .iter()
                    .any(|(small, kana)| *small == c && before.is_some_and(|b| kana.contains(b)))
        })
        .count()
}

/// 「ん」の後ろの母音を n 2 つで打った所(「minna」)のいくつかを、n 3 つにしたキー。そのままで正しい所(「店員」の「tenninn」)も
/// あるので、どこを直すかの組み合わせを、[`MAX_DOUBLE_N`] か所まですべて試す。もっと多ければ、全部を直したものだけ。
fn triple_n(keys: &str) -> Vec<String> {
    let bytes = keys.as_bytes();
    let places: Vec<usize> = (2..bytes.len())
        .filter(|&i| b"aiueoy".contains(&bytes[i]))
        .filter(|&i| &bytes[i - 2..i] == b"nn" && (i < 3 || bytes[i - 3] != b'n'))
        .collect();
    let with = |chosen: &dyn Fn(usize) -> bool| {
        let mut out = keys.to_owned();
        for (n, &at) in places.iter().enumerate().rev() {
            if chosen(n) {
                out.insert(at, 'n');
            }
        }
        out
    };
    match places.len() {
        0 => Vec::new(),
        n if n <= MAX_DOUBLE_N => (1..1usize << n)
            .map(|set| with(&|n| set >> n & 1 == 1))
            .collect(),
        _ => vec![with(&|_| true)],
    }
}

/// 読みの字の形をそろえる。Mozc は残った子音を全角で渡し、その後ろの「ー」を「−」、英字の間の「、」「。」を「,」「.」にする。
fn fold_letters(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'Ａ'..='Ｚ' | 'ａ'..='ｚ' => {
                char::from_u32(c as u32 - 0xFEE0).map_or(c, |a| a.to_ascii_lowercase())
            }
            'A'..='Z' => c.to_ascii_lowercase(),
            'ー' | '−' | '－' => '-',
            '、' | '，' => ',',
            '。' | '．' => '.',
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::room_for_several;

    #[test]
    fn one_place_fixes_keep_half_of_the_room() {
        assert_eq!(room_for_several(8, 20), 4);
        assert_eq!(room_for_several(8, 4), 4);
        assert_eq!(room_for_several(8, 1), 7);
        assert_eq!(room_for_several(8, 0), 8);
    }
}

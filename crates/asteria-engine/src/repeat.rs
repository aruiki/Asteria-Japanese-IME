//! 1 つの文に同じ読みの語が 2 回以上出るとき、前の語をまねた所を選び直す(#371・#372)。
//!
//! 文を作る AI も選ぶ AI も、同じ語をもう一度使う文を高く見る。そのため「天候が悪く、**転校**の日は雨だった」が
//! 「天候の日は」になる。人の書く文では、同じ読みの語が 2 回出れば、ほとんどが同じ語なので(名詞で約 180 対 1、動詞で
//! 約 150 対 1)、はっきり違うときだけ直す。
//!
//! 直すかどうかは、次の 3 つを足した点([`Weights`])で決める。
//!
//! 1. **切り出した所の自然さ**: ほかの同じ読みの語にかからない所だけを切り出して比べる(「□の日は雨だった。」)。
//!    まねの癖が入らない。変換用の AI と LLM の両方で比べる。
//! 2. **文全体の自然さ**: 切り出した所だけでは手がかりが足りず、「線材として使用した場合、」の頭を「洗剤」に変えることが
//!    ある。文全体では、まねた語の方が高く出るので、軽めに数える。
//! 3. **もう片方の場所での強さ**: 取り違えなら、もう片方の場所では元の語がはっきり合う(「天候が悪く、」)。どちらの場所でも
//!    別の語が合うなら、取り違えではなく書き方の好みなので(御飯と御飯、衣裳と衣裳)、変えない。
//!
//! もっとよく使う語に替えるときは、よく使う分を引く。切り出した所は手がかりが少ないので、AI はよく使う語に寄る(「異動の希望を
//! 出したが、異動できなかった」→「移動できなかった」)。
//!
//! 決め方と数字は docs/verification/same-reading-twice-20261226.md。

use asteria_dict::Dictionary;
use asteria_lattice::{align_reading, AlignedWord};
use asteria_lm::rerank::{CancelToken, RerankRequest, Scorer};

use crate::knobs;

/// 見直しをするか。その形の文のときだけ動くので、どの思考時間でもする(ASTERIA_ENGINE_REPEAT=1 / 0 で上書き)。
pub fn enabled() -> bool {
    crate::effort::switch("ASTERIA_ENGINE_REPEAT", crate::effort::FAST)
}

/// 入れ替えの点の数え方(自然対数)。人が書いた文と、同じ読みの別の語を入れた文で決めた。
struct Weights {
    /// 文全体の差にかける重み。
    whole: f64,
    /// もう片方の場所で元の語が勝つ分にかける重み。
    other: f64,
    /// 今の語よりよく使う分にかける重み。
    common: f64,
    /// これ以上なら入れ替える。
    accept: f64,
}

impl Weights {
    fn new() -> Self {
        Self {
            whole: knobs::number("ASTERIA_ENGINE_REPEAT_WHOLE", 0.7),
            other: knobs::number("ASTERIA_ENGINE_REPEAT_OTHER", 0.7),
            common: knobs::number("ASTERIA_ENGINE_REPEAT_COMMON", 1.0),
            accept: knobs::number("ASTERIA_ENGINE_REPEAT_ACCEPT", 9.0),
        }
    }
}

/// 切り出した所で、LLM が今の語より低いなら試さない。
const MIN_LLM: f64 = 0.0;
/// 切り出した所で、変換用の AI がこれより低いなら試さない。
const MIN_CONVERTER: f64 = -2.0;
/// もう片方の場所での差を数える幅。
const OTHER_RANGE: f64 = 10.0;
/// 場所ごとに試す別の表記の数。かき は 柿・牡蠣・下記・夏季・火気・花器 … と多い。
const PER_PLACE: usize = 12;
/// 変換用の AI に見せる別の表記の数(LLM の上位)。
const PER_PLACE_CONVERTER: usize = 4;
/// 文全体で比べる案の数。
const WHOLE_TEXTS: usize = 4;
/// 1 回に採点する文字数の合計の上限(長い文で全部の案を比べると 0.5 秒かかった。2026-12-22)。場所の数で等しく分ける。
const MAX_CHARS: usize = 480;
/// 繰り返す回数の上限(1 回で 1 か所)。
const MAX_ROUNDS: usize = 4;
/// 辞書のコストは、よく使う度合いの自然対数の −500 倍。
const COST_UNIT: f64 = 500.0;
/// 辞書のコストで、10 倍よく使うことに当たる差(500 × ln 10)。
const TEN_TIMES: i32 = 1151;
/// 固有名詞の品詞(Mozc の id.def)。人や土地の名前は試さない。
const PROPER_NOUNS: std::ops::RangeInclusive<u16> = 1920..=1929;

pub(crate) fn is_kanji(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || c == '々'
}

/// 表記の漢字の部分(語幹)と、後ろのかな(送りがな)。
fn split_tail(surface: &str) -> (&str, &str) {
    let at = surface
        .char_indices()
        .rev()
        .take_while(|(_, c)| !is_kanji(*c))
        .last()
        .map_or(surface.len(), |(i, _)| i);
    surface.split_at(at)
}

/// 文を区切る記号。切り出すときは、ここで止める。
fn ends_clause(text: &str) -> bool {
    matches!(
        text,
        "、" | "。" | "，" | "．" | "！" | "？" | "," | "." | "!" | "?"
    )
}

/// 同じ漢字が、文の中か、文の前の部分 `before` にもう一度出るか。出ないなら、同じ語が 2 回出ることもない
/// (ほとんどの文はここで終わる)。
fn has_repeated_kanji(surface: &str, before: &str) -> bool {
    let mut seen: Vec<char> = surface.chars().filter(|c| is_kanji(*c)).collect();
    if seen.iter().any(|c| before.contains(*c)) {
        return true;
    }
    seen.sort_unstable();
    seen.windows(2).any(|w| w[0] == w[1])
}

/// 文の前の部分 `before` に、語 `word` と同じ語があるか(後ろに別の漢字が続く「席」→「席順」は数えない)。
fn mentioned(before: &str, word: &Word) -> bool {
    let (stem, tail) = split_tail(&word.text);
    before.match_indices(stem).any(|(at, _)| {
        let next = before[at + stem.len()..].chars().next();
        match next {
            Some(c) if is_kanji(c) => false,
            Some(c) => tail.is_empty() || ('\u{3041}'..='\u{3096}').contains(&c),
            None => tail.is_empty(),
        }
    })
}

/// 文の中の 1 語。
#[derive(Debug, Clone)]
pub(crate) struct Word {
    /// 読み(カタカナ)と、文の読みの中の場所。
    reading: String,
    at: std::ops::Range<usize>,
    pub(crate) text: String,
    /// 同じ読みの語の組。語幹の読みと、送りがながあるか(納めた・治める は同じ組)。
    pub(crate) group: Option<(String, bool)>,
}

impl Word {
    fn new(reading: &[char], text: &[char], word: &AlignedWord) -> Self {
        let r: String = reading[word.reading.clone()].iter().collect();
        let text: String = text[word.text.clone()].iter().collect();
        let (stem, tail) = split_tail(&text);
        // 読みが 1 文字の語は、動詞の頭(採った・取った の「と」)や接尾辞が多いので、見ない。
        let stem_chars = word.reading.len().saturating_sub(tail.chars().count());
        let group =
            (word.entry.is_some() && !stem.is_empty() && word.reading.len() >= 2 && stem_chars > 0)
                .then(|| (r.chars().take(stem_chars).collect(), !tail.is_empty()));
        Self {
            at: word.reading.clone(),
            reading: r,
            group,
            text,
        }
    }

    fn stem(&self) -> &str {
        split_tail(&self.text).0
    }
}

/// 語の並び。
pub(crate) struct Sentence(pub(crate) Vec<Word>);

impl Sentence {
    pub(crate) fn new(dict: &Dictionary, reading: &str, surface: &str) -> Option<Self> {
        let r: Vec<char> = reading.chars().collect();
        let s: Vec<char> = surface.chars().collect();
        let words = align_reading(dict, reading, surface)?;
        Some(Self(words.iter().map(|w| Word::new(&r, &s, w)).collect()))
    }

    /// `range` の語をつなぐ。`swap` があれば、その場所だけ別の表記にする。
    fn text(&self, range: std::ops::Range<usize>, swap: Option<(usize, &str)>) -> String {
        range
            .map(|i| match swap {
                Some((k, text)) if k == i => text,
                _ => self.0[i].text.as_str(),
            })
            .collect()
    }

    pub(crate) fn whole(&self, swap: Option<(usize, &str)>) -> String {
        self.text(0..self.0.len(), swap)
    }

    /// 語 `k` の一部が語 `i` と同じ語なら(「驚異的」の中の「驚異」)、その前と後ろの字。1 字の語は、熟語の字であることが
    /// 多いので(「出席」の「席」)、数えない。
    fn part(&self, k: usize, i: usize) -> Option<(&str, &str)> {
        let (whole, word) = (&self.0[k], &self.0[i]);
        let (reading, inflected) = word.group.as_ref()?;
        let stem = word.stem();
        if *inflected
            || stem.chars().count() < 2
            || whole.group == word.group
            || !whole.reading.contains(reading.as_str())
        {
            return None;
        }
        whole.text.split_once(stem)
    }

    /// ほかの場所の同じ語をまねたかもしれない語の番号。ほかの場所は、この文の中と、同じ文の先に決めた部分 `before`
    /// (「、」の前で確定した所など。前の「柿」をまねて「新鮮な柿」にする)。
    fn copied(&self, before: &str) -> Vec<usize> {
        (0..self.0.len())
            .filter(|&i| {
                let w = &self.0[i];
                let same = |k: usize| {
                    let o = &self.0[k];
                    k != i && o.group == w.group && o.stem() == w.stem()
                        || self.part(k, i).is_some()
                };
                w.group.is_some() && (mentioned(before, w) || (0..self.0.len()).any(same))
            })
            .collect()
    }

    /// 語 `at` のまわりの、比べるために切り出す所。「、」「。」と、語 `i` と同じ読みの語で止める。
    /// 止めないと、AI は後ろの「橋を渡った」に引かれて「昨日買った橋でお弁当を食べながら橋を渡った」を選ぶ(#371)。
    fn window(&self, at: usize, i: usize) -> std::ops::Range<usize> {
        let same = |k: usize| self.0[k].group == self.0[i].group || self.part(k, i).is_some();
        let stop = |k: &usize| same(*k) || ends_clause(&self.0[*k].text);
        let from = (0..at).rev().find(stop).map_or(0, |k| k + 1);
        // 区切りの記号は入れ、次の同じ読みの語は入れない。
        let to = (at + 1..self.0.len())
            .find(stop)
            .map_or(self.0.len(), |k| k + usize::from(!same(k)));
        from..to
    }

    /// 語 `i` と同じ語が、ほかの語の一部にある所。その語の前後の「、」で切り出す。
    fn part_window(&self, i: usize) -> Option<(String, String)> {
        (0..self.0.len()).find_map(|k| {
            let (head, rest) = self.part(k, i)?;
            let range = self.window(k, i);
            Some((
                self.text(range.start..k, None) + head,
                rest.to_owned() + &self.text(k + 1..range.end, None),
            ))
        })
    }

    /// `range` の読み。
    fn reading(&self, range: std::ops::Range<usize>) -> String {
        self.0[range].iter().map(|w| w.reading.as_str()).collect()
    }
}

/// 同じ読みの別の表記。
pub(crate) struct Alternative {
    pub(crate) text: String,
    /// 今の表記より、どれだけよく使うか(自然対数)。今の表記の方がよく使えば 0。
    pub(crate) common: f64,
}

/// 語 `word` の、同じ読み・同じ送りがなの別の表記(よく使う順)。「締めて」のように後ろの仮名まで 1 語になっていて、別の表記が
/// ないときは、「締め」まで縮めて探す(閉めて)。
pub(crate) fn alternatives(dict: &Dictionary, word: &Word) -> Vec<Alternative> {
    let (mut reading, mut text) = (word.reading.as_str(), word.text.as_str());
    let mut rest = String::new();
    loop {
        let mut found = same_reading(dict, reading, text);
        if !found.is_empty() {
            found.iter_mut().for_each(|alt| alt.text.push_str(&rest));
            return found;
        }
        if split_tail(text).1.chars().count() < 2 {
            return Vec::new();
        }
        let shorter = |s: &str| s.char_indices().next_back().map_or(0, |(at, _)| at);
        let last = shorter(text);
        rest.insert_str(0, &text[last..]);
        text = &text[..last];
        reading = &reading[..shorter(reading)];
    }
}

/// 辞書が、人や土地や会社の名前としてだけ知っている語か(早紀・東急)。
pub(crate) fn is_name(dict: &Dictionary, word: &Word) -> bool {
    let Some(found) = dict.lookup(&word.reading) else {
        return false;
    };
    let mut known = found
        .entries()
        .filter(|e| e.surface == word.text.as_str())
        .peekable();
    known.peek().is_some() && known.all(|e| PROPER_NOUNS.contains(&e.lid))
}

/// 読み `reading` の語のうち、送りがなが `text` と同じ別の表記。
fn same_reading(dict: &Dictionary, reading: &str, text: &str) -> Vec<Alternative> {
    let Some(found) = dict.lookup(reading) else {
        return Vec::new();
    };
    let entries: Vec<(String, i16, u16)> = found
        .entries()
        .map(|e| (e.surface.into_owned(), e.cost, e.lid))
        .collect();
    let tail = split_tail(text).1;
    // 「書き」「欠き」のように仮名が続く語の頭の字(書・欠)は、名詞としてはまれなので外す(「作ったばかりの書に花を
    // 生けた」になった。2026-12-22)。「咳き込む」の「咳き」より「咳」の方がよく使うように、名詞でもよく使うものは残す。
    let bare = |s: &str, cost: i16| {
        entries.iter().any(|(other, with_kana, _)| {
            let (stem, tail) = split_tail(other);
            !tail.is_empty() && stem == s && i32::from(cost) - i32::from(*with_kana) > TEN_TIMES
        })
    };
    let mut found: Vec<(i16, &String)> = Vec::new();
    for (surface, cost, lid) in &entries {
        let (stem, other_tail) = split_tail(surface);
        if surface == text
            || stem.is_empty()
            || other_tail != tail
            || PROPER_NOUNS.contains(lid)
            || (tail.is_empty() && bare(surface, *cost))
        {
            continue;
        }
        match found.iter_mut().find(|(_, s)| *s == surface) {
            Some((c, _)) => *c = (*c).min(*cost),
            None => found.push((*cost, surface)),
        }
    }
    found.sort_by_key(|&(cost, _)| cost);
    let now = entries
        .iter()
        .filter(|(surface, _, lid)| surface == text && !PROPER_NOUNS.contains(lid))
        .map(|&(_, cost, _)| cost)
        .min();
    found
        .into_iter()
        .take(PER_PLACE)
        .map(|(cost, surface)| Alternative {
            text: surface.clone(),
            common: now.map_or(0.0, |now| {
                (f64::from(now) - f64::from(cost)).max(0.0) / COST_UNIT
            }),
        })
        .collect()
}

/// 比べる場所。
struct Place {
    word: usize,
    window: std::ops::Range<usize>,
    alts: Vec<Alternative>,
    /// 切り出した所を `alts[k]` にしたとき、LLM の点が今の語よりどれだけ上がるか。
    llm: Vec<f64>,
    /// 同じく、変換用の AI の点(比べたものだけ)。
    converter: Vec<Option<f64>>,
    /// 同じ文の先に決めた部分か、ほかの語の一部にある同じ語を `alts[k]` にしたとき、LLM の点がどれだけ上がるか(なければ空)。
    earlier: Vec<f64>,
}

impl Place {
    /// 語幹が `stem` の案の番号。
    fn find(&self, stem: &str) -> Option<usize> {
        self.alts.iter().position(|a| split_tail(&a.text).0 == stem)
    }

    /// 切り出した所での点の差。変換用の AI で比べていなければ、LLM だけ。
    fn gain(&self, k: usize) -> f64 {
        self.llm[k] + self.converter[k].unwrap_or(0.0)
    }
}

/// 1 か所の入れ替えの案。
struct Swap {
    word: usize,
    text: String,
    score: f64,
}

/// 文 `surface` の中で、ほかの場所の同じ読みの語をまねた所を選び直す。入れ替えたら文を返す。
///
/// `left_context` はカーソルの前の文、`before` はそのうち、同じ文の先に決めた部分。
pub fn review(
    dict: &Dictionary,
    scorer: &mut dyn Scorer,
    reading: &str,
    surface: &str,
    left_context: &str,
    before: &str,
    cancel: &CancelToken,
) -> Option<String> {
    if !has_repeated_kanji(surface, before) {
        return None;
    }
    let mut sentence = Sentence::new(dict, reading, surface)?;
    let weights = Weights::new();
    let mut changed = false;
    for _ in 0..MAX_ROUNDS {
        if cancel.is_cancelled() {
            break;
        }
        let Some(best) = best_swap(
            dict,
            scorer,
            &sentence,
            (left_context, before),
            &weights,
            cancel,
        ) else {
            break;
        };
        sentence.0[best.word].text = best.text;
        changed = true;
    }
    changed.then(|| sentence.whole(None))
}

/// 同じ文の先に決めた部分 `before` のうち、語 `stem` を最後に使った所。語の前後の「、」で切り出す。
fn earlier_window<'a>(before: &'a str, stem: &str) -> Option<(&'a str, &'a str)> {
    let at = before.rfind(stem)?;
    let end = at + stem.len();
    let mark = |c: char| ends_clause(c.encode_utf8(&mut [0; 4]));
    let from = before[..at]
        .char_indices()
        .rev()
        .find(|(_, c)| mark(*c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    let to = before[end..]
        .char_indices()
        .find(|(_, c)| mark(*c))
        .map_or(before.len(), |(i, c)| end + i + c.len_utf8());
    Some((&before[from..at], &before[end..to]))
}

/// 比べる場所を集めて、切り出した所を LLM で比べる(全部の場所の分をまとめて 1 回)。
fn compare_places(
    dict: &Dictionary,
    scorer: &mut dyn Scorer,
    sentence: &Sentence,
    before: &str,
    cancel: &CancelToken,
) -> Option<Vec<Place>> {
    let words = &sentence.0;
    let copied = sentence.copied(before);
    let share = MAX_CHARS / copied.len().max(1);
    let mut texts: Vec<String> = Vec::new();
    let mut places: Vec<(Place, bool)> = Vec::new();
    for i in copied {
        let window = sentence.window(i, i);
        // 先に決めた部分か、ほかの語の一部にも同じ語があれば、そこも切り出して比べる。
        let stem = words[i].stem();
        let earlier = mentioned(before, &words[i])
            .then(|| earlier_window(before, stem))
            .flatten()
            .map(|(head, rest)| (head.to_owned(), rest.to_owned()))
            .or_else(|| sentence.part_window(i));
        let mut chars = sentence.text(window.clone(), None).chars().count();
        if let Some((head, rest)) = &earlier {
            chars += head.chars().count() + stem.chars().count() + rest.chars().count();
        }
        let mut alts = alternatives(dict, &words[i]);
        alts.truncate((share / chars.max(1)).saturating_sub(1));
        if alts.is_empty() {
            continue;
        }
        texts.push(sentence.text(window.clone(), None));
        texts.extend(
            alts.iter()
                .map(|alt| sentence.text(window.clone(), Some((i, &alt.text)))),
        );
        if let Some((head, rest)) = &earlier {
            texts.push(format!("{head}{stem}{rest}"));
            texts.extend(
                alts.iter()
                    .map(|alt| format!("{head}{}{rest}", split_tail(&alt.text).0)),
            );
        }
        let place = Place {
            word: i,
            window,
            converter: vec![None; alts.len()],
            alts,
            llm: Vec::new(),
            earlier: Vec::new(),
        };
        places.push((place, earlier.is_some()));
    }
    if places.is_empty() {
        return None;
    }
    let scores = scorer.lm_scores("", &texts, cancel)?;
    if scores.len() != texts.len() {
        return None;
    }
    let mut rest = scores.as_slice();
    // 頭の 1 つ(今の語)との差。
    let mut take = |n: usize| -> Vec<f64> {
        let (now, tail) = rest.split_at(n + 1);
        rest = tail;
        now[1..]
            .iter()
            .map(|s| f64::from(*s) - f64::from(now[0]))
            .collect()
    };
    for (place, earlier) in &mut places {
        place.llm = take(place.alts.len());
        if *earlier {
            place.earlier = take(place.alts.len());
        }
    }
    Some(places.into_iter().map(|(place, _)| place).collect())
}

/// もう片方の場所で、元の語が語幹 `stem` の案にどれだけ勝つか(いちばんはっきり勝つ所)。
fn win_elsewhere(words: &[Word], places: &[Place], p: usize, k: usize) -> f64 {
    let here = &words[places[p].word];
    let stem = split_tail(&places[p].alts[k].text).0;
    places
        .iter()
        .enumerate()
        .filter(|&(q, o)| {
            let there = &words[o.word];
            q != p && there.group == here.group && there.stem() == here.stem()
        })
        .filter_map(|(_, o)| Some(-o.gain(o.find(stem)?)))
        .chain(places[p].earlier.get(k).map(|gain| -gain))
        .reduce(f64::max)
        .map_or(0.0, |win| win.clamp(-OTHER_RANGE, OTHER_RANGE))
}

/// いちばん点の高い入れ替え。`accept` に届くものがなければ `None`。
fn best_swap(
    dict: &Dictionary,
    scorer: &mut dyn Scorer,
    sentence: &Sentence,
    (left_context, before): (&str, &str),
    weights: &Weights,
    cancel: &CancelToken,
) -> Option<Swap> {
    let words = &sentence.0;
    let mut places = compare_places(dict, scorer, sentence, before, cancel)?;
    let score = |places: &[Place], p: usize, k: usize| -> f64 {
        places[p].gain(k) + weights.other * win_elsewhere(words, places, p, k)
            - weights.common * places[p].alts[k].common
    };
    // 場所ごとに、LLM で上位の案だけを残す。
    let kept: Vec<Vec<usize>> = (0..places.len())
        .map(|p| {
            let mut kept: Vec<(usize, f64)> = (0..places[p].alts.len())
                .filter(|&k| places[p].llm[k] >= MIN_LLM)
                .map(|k| (k, score(&places, p, k)))
                .collect();
            kept.sort_by(|a, b| b.1.total_cmp(&a.1));
            kept.truncate(PER_PLACE_CONVERTER);
            kept.into_iter().map(|(k, _)| k).collect()
        })
        .collect();
    // 残した案を、変換用の AI でも比べる。LLM だけでは、短い所で「配線の画像」→「敗戦の画像」のように外す。
    // もう片方の場所でも、同じ案を比べる。
    for p in 0..places.len() {
        let group = &words[places[p].word].group;
        let mut asked: Vec<usize> = Vec::new();
        for (q, picks) in kept.iter().enumerate() {
            if words[places[q].word].group != *group {
                continue;
            }
            for &k in picks {
                let stem = split_tail(&places[q].alts[k].text).0;
                if let Some(same) = places[p].find(stem) {
                    if !asked.contains(&same) {
                        asked.push(same);
                    }
                }
            }
        }
        if asked.is_empty() {
            continue;
        }
        let place = &mut places[p];
        let with = |swap| sentence.text(place.window.clone(), swap);
        let request = RerankRequest {
            left_context: String::new(),
            reading: sentence.reading(place.window.clone()),
            candidates: std::iter::once(with(None))
                .chain(
                    asked
                        .iter()
                        .map(|&k| with(Some((place.word, place.alts[k].text.as_str())))),
                )
                .collect(),
        };
        let scores = scorer.converter_scores(&request, cancel)?;
        if scores.len() != request.candidates.len() {
            return None;
        }
        for (&k, &s) in asked.iter().zip(&scores[1..]) {
            place.converter[k] = Some(f64::from(s) - f64::from(scores[0]));
        }
    }
    let mut swaps: Vec<Swap> = Vec::new();
    for (p, picks) in kept.iter().enumerate() {
        for &k in picks {
            if places[p].converter[k].is_some_and(|c| c >= MIN_CONVERTER) {
                swaps.push(Swap {
                    word: places[p].word,
                    text: places[p].alts[k].text.clone(),
                    score: score(&places, p, k),
                });
            }
        }
    }
    swaps.sort_by(|a, b| b.score.total_cmp(&a.score));
    swaps.truncate(WHOLE_TEXTS);
    if swaps.is_empty() {
        return None;
    }
    // 文全体で比べる。
    let texts: Vec<String> = std::iter::once(sentence.whole(None))
        .chain(
            swaps
                .iter()
                .map(|s| sentence.whole(Some((s.word, &s.text)))),
        )
        .collect();
    let whole = scorer.lm_scores(left_context, &texts, cancel)?;
    if whole.len() != texts.len() {
        return None;
    }
    let mut best: Option<Swap> = None;
    for (mut swap, &s) in swaps.into_iter().zip(&whole[1..]) {
        let gain = f64::from(s) - f64::from(whole[0]);
        if knobs::trace() {
            let from = &words[swap.word];
            eprintln!(
                "[repeat] {}({}) {} -> {} 切り出した所={:.2} 文全体={gain:.2} 点={:.2}",
                from.reading,
                from.at.start,
                from.text,
                swap.text,
                swap.score,
                swap.score + weights.whole * gain
            );
        }
        swap.score += weights.whole * gain;
        if swap.score >= weights.accept && best.as_ref().map_or(true, |b| swap.score > b.score) {
            best = Some(swap);
        }
    }
    best
}

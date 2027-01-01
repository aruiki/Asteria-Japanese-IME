//! 英単語の表。綴りの順に並べ、語そのものと「その綴りで始まる語の全部」の出やすさを引く。

/// 出た回数をコスト(500 で自然対数の 1。Mozc の辞書と同じ)に直すときの、文章全体の語の数。
const TOTAL: f64 = 1e9;
const COST_PER_NAT: f64 = 500.0;
/// 回数の分からない語(カタカナ英語辞書だけにある語)の、仮の回数。
const UNCOUNTED: u64 = 110;
const LETTERS: std::ops::RangeInclusive<usize> = 1..=24;

/// 英文でよく使う短い語。英単語の表は日本語の文章で数えたので、英文の中でのこれらの出やすさは分からない。
/// ここに書いた語は、どれも同じ出やすさとみなす(自分たちで書き出したもの)。
const COMMON: &str = "\
    about after again all also always am an and any are as ask at away back be because been before being \
    best better both bring but by call came can change check come could day did do does done down each end \
    even ever every few find first for free from get give go good got great had has have he help her here \
    high him his home hope how i if in into is it its job just keep know last late later let life like line \
    list little live long look made main make man many may me mean might more most move much must my name \
    need never new next nice no not note now of off old on once one only open or other our out over own part \
    place play please put read ready right run said same save say see send set she should show side so some \
    soon still stop such sure take talk team tell test than thank thanks that the their them then there \
    these they thing think this those time to today together too try turn two under until up us use used \
    using very wait want was way we week well were what when where which while who why will with without \
    work would write year yes yet you your \
    ";

/// 英文でよく使う語か(小文字の綴り)。
pub fn is_common(word: &str) -> bool {
    COMMON.split(' ').any(|w| w == word)
}

/// 小文字で打っても、英文の始まりとみなす語。日本語の文で名詞のように使う語(「line」「test」「fix」)は入れない
/// (自分たちで書き出したもの)。
const OPENERS: &str = "\
    a add all also an and any are as at because but by can could did do does for from get give go good had has have \
    he hello her here hi his how i if in is it its just keep let like make many maybe may my need never no not now of oh \
    on one or our please put remove see she should so some sorry sure take thank thanks that the their then there these \
    they this those to try use very was we were what when where which while who why will with would yes yet you your \
    ";

/// `typed`(打ったまま)を行の始めに打ったら、英文の始まりか。大文字を入れて打った語(MultiType がオフでも、Space は空白になる)、
/// 縮めた語(「let's」)、英文を始める語。
pub fn opens_sentence(typed: &str) -> bool {
    let word = typed.trim_end_matches(|c: char| c.is_ascii_punctuation());
    word.contains(|c: char| c.is_ascii_uppercase() || c == '\'')
        || OPENERS.split(' ').any(|w| w == word)
}

/// 英文を始める語のうち、ローマ字としても読めるが、その読みだけを打って変換することがほとんどない語(「i」い、「no」の、「see」せえ)。
/// 行の始めで Space を押したら、英文の始まりとみなす。「you」(用・要)、「me」(目)、「hi」(日)、「are」(あれ)、「to」(戸)、
/// 「take」(竹)、「make」(負け)、「in」(印)は、その読みを変換する人がいるので入れない。
const OPENERS_LIKE_KANA: &str = "i see no he do here sure some one on so use";

/// `typed` を行の始めに打って Space を押したら、ローマ字として読めても英文の始まりか。
pub fn opens_sentence_like_kana(typed: &str) -> bool {
    OPENERS_LIKE_KANA.split(' ').any(|w| w == typed)
}

/// 英単語(小文字の綴り)と、日本語の文章に出た回数。
#[derive(Debug, Default)]
pub struct EnglishTable {
    text: Box<str>,
    /// 綴りの順に、`text` の中の終わりの位置と、そこまでの回数の合計。
    ends: Vec<(u32, u64)>,
}

fn cost(count: u64) -> i32 {
    (COST_PER_NAT * (TOTAL / count.max(1) as f64).ln()) as i32
}

impl EnglishTable {
    /// `english.dat` の `#words` の行(綴り・回数・表記)と、カタカナ英語辞書(カタカナ・英語)から作る。
    pub fn parse(counts: &str, katakana: &str) -> Self {
        let body = counts.split_once("#words\n").map_or("", |(_, body)| body);
        let counted = body
            .lines()
            .take_while(|line| !line.starts_with('#'))
            .filter_map(|line| {
                let mut fields = line.split('\t');
                Some((fields.next()?.to_owned(), fields.next()?.parse().ok()?))
            });
        let others = katakana
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split('\t').nth(1))
            .map(|word| (word.trim().to_ascii_lowercase(), UNCOUNTED));
        Self::from_words(counted.chain(others))
    }

    pub fn from_words(words: impl IntoIterator<Item = (String, u64)>) -> Self {
        let mut words: Vec<(String, u64)> = words
            .into_iter()
            .filter(|(word, _)| {
                LETTERS.contains(&word.len()) && word.bytes().all(|b| b.is_ascii_lowercase())
            })
            .collect();
        // 同じ綴りは、回数の多い方を残す。
        words.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        words.dedup_by(|later, first| later.0 == first.0);
        let (mut text, mut ends, mut sum) = (String::new(), Vec::with_capacity(words.len()), 0);
        for (word, count) in words {
            text.push_str(&word);
            sum += count;
            ends.push((text.len() as u32, sum));
        }
        Self {
            text: text.into(),
            ends,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    fn word(&self, at: usize) -> &str {
        let start = at.checked_sub(1).map_or(0, |before| self.ends[before].0);
        &self.text[start as usize..self.ends[at].0 as usize]
    }

    fn sum_before(&self, at: usize) -> u64 {
        at.checked_sub(1).map_or(0, |before| self.ends[before].1)
    }

    /// 条件に合わない最初の位置。条件は、綴りの順に「合う」が続いた後は「合わない」だけになること。
    fn partition(&self, mut holds: impl FnMut(&str) -> bool) -> usize {
        let (mut low, mut high) = (0, self.ends.len());
        while low < high {
            let middle = (low + high) / 2;
            if holds(self.word(middle)) {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low
    }

    /// 綴り(小文字)のコスト。表になければ `None`。
    pub fn cost(&self, word: &str) -> Option<i32> {
        let at = self.partition(|w| w < word);
        (at < self.ends.len() && self.word(at) == word)
            .then(|| cost(self.ends[at].1 - self.sum_before(at)))
    }

    /// `prefix` で始まる語のどれかを打っているときのコスト。そういう語がなければ `None`。
    pub fn cost_of_prefix(&self, prefix: &str) -> Option<i32> {
        let from = self.partition(|w| w < prefix);
        let to = self.partition(|w| w < prefix || w.starts_with(prefix));
        (from < to).then(|| cost(self.sum_before(to) - self.sum_before(from)))
    }
}

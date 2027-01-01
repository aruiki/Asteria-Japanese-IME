//! かな入力(JIS 配列)で打ったキーと、その打ち間違い(docs/adr/0126)。
//!
//! かな入力では 1 つのキーが 1 つのかなになり、小さい字(ゃゅょっぁぃぅぇぉ)・「を」・「、。」は Shift と一緒に打つ。
//! Shift を押す・離すのが少しずれると、「びょういん」が「びよういん」、「です。」が「でする」になる。
//!
//! 打ったキーは、画面の読みから組み立て直す(読みが決まれば、キーと Shift も 1 通りに決まる)。届いたキーの並びとは、
//! かな入力で打った文かを確かめるためだけに比べる。

use asteria_lattice::TypoChannel;

/// 段ごとの(キー, そのままのかな, Shift と打ったかな)。並びは、キーボードの左から。
const ROWS: [&[(u8, char, char)]; 4] = [
    &[
        (b'1', 'ヌ', 'ヌ'),
        (b'2', 'フ', 'フ'),
        (b'3', 'ア', 'ァ'),
        (b'4', 'ウ', 'ゥ'),
        (b'5', 'エ', 'ェ'),
        (b'6', 'オ', 'ォ'),
        (b'7', 'ヤ', 'ャ'),
        (b'8', 'ユ', 'ュ'),
        (b'9', 'ヨ', 'ョ'),
        (b'0', 'ワ', 'ヲ'),
        (b'-', 'ホ', 'ホ'),
        (b'^', 'ヘ', 'ヘ'),
        (b'|', 'ー', 'ー'),
    ],
    &[
        (b'q', 'タ', 'タ'),
        (b'w', 'テ', 'テ'),
        (b'e', 'イ', 'ィ'),
        (b'r', 'ス', 'ス'),
        (b't', 'カ', 'カ'),
        (b'y', 'ン', 'ン'),
        (b'u', 'ナ', 'ナ'),
        (b'i', 'ニ', 'ニ'),
        (b'o', 'ラ', 'ラ'),
        (b'p', 'セ', 'セ'),
        (b'@', VOICED, VOICED),
        (b'[', HALF_VOICED, '「'),
    ],
    &[
        (b'a', 'チ', 'チ'),
        (b's', 'ト', 'ト'),
        (b'd', 'シ', 'シ'),
        (b'f', 'ハ', 'ハ'),
        (b'g', 'キ', 'キ'),
        (b'h', 'ク', 'ク'),
        (b'j', 'マ', 'マ'),
        (b'k', 'ノ', 'ノ'),
        (b'l', 'リ', 'リ'),
        (b';', 'レ', 'レ'),
        (b':', 'ケ', 'ケ'),
        (b']', 'ム', '」'),
    ],
    &[
        (b'z', 'ツ', 'ッ'),
        (b'x', 'サ', 'サ'),
        (b'c', 'ソ', 'ソ'),
        (b'v', 'ヒ', 'ヒ'),
        (b'b', 'コ', 'コ'),
        (b'n', 'ミ', 'ミ'),
        (b'm', 'モ', 'モ'),
        (b',', 'ネ', '、'),
        (b'.', 'ル', '。'),
        (b'/', 'メ', '・'),
        (b'_', 'ロ', 'ロ'),
    ],
];
const KEYS: f64 = 48.0;

/// 濁点と半濁点のキー。前のかなと 1 つになる。
const VOICED: char = '゛';
const HALF_VOICED: char = '゜';
const PLAIN: &str = "ウカキクケコサシスセソタチツテトハヒフヘホ";
const WITH_VOICED: &str = "ヴガギグゲゴザジズゼゾダヂヅデドバビブベボ";
const HA_ROW: &str = "ハヒフヘホ";
const WITH_HALF_VOICED: &str = "パピプペポ";

/// 打った 1 キー。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stroke {
    key: u8,
    shift: bool,
}

/// かな入力で打った文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanaTyped {
    strokes: Vec<Stroke>,
}

fn pair(from: &str, to: &str, c: char) -> Option<char> {
    from.chars()
        .zip(to.chars())
        .find_map(|(a, b)| (a == c).then_some(b))
}

fn place(key: u8) -> Option<(usize, usize)> {
    (ROWS.iter().enumerate())
        .find_map(|(row, keys)| Some((row, keys.iter().position(|(k, ..)| *k == key)?)))
}

fn key_at(row: isize, col: isize) -> Option<u8> {
    let row = ROWS.get(usize::try_from(row).ok()?)?;
    Some(row.get(usize::try_from(col).ok()?)?.0)
}

/// 左右の隣のキーと、上下の段の隣のキー。上の段ほど、半キーずつ左へずれて並ぶ。
fn neighbors(key: u8) -> (Vec<u8>, Vec<u8>) {
    let Some((row, col)) = place(key) else {
        return (Vec::new(), Vec::new());
    };
    let (row, col) = (row as isize, col as isize);
    let keys = |at: &[(isize, isize)]| at.iter().filter_map(|(r, c)| key_at(*r, *c)).collect();
    (
        keys(&[(row, col - 1), (row, col + 1)]),
        keys(&[
            (row - 1, col),
            (row - 1, col + 1),
            (row + 1, col - 1),
            (row + 1, col),
        ]),
    )
}

impl Stroke {
    fn of(kana: char) -> Option<Self> {
        ROWS.iter()
            .copied()
            .flatten()
            .find_map(|&(key, plain, shifted)| {
                (plain == kana || shifted == kana).then_some(Self {
                    key,
                    shift: plain != kana,
                })
            })
    }

    fn kana(self) -> char {
        let found = ROWS
            .iter()
            .copied()
            .flatten()
            .find(|(k, ..)| *k == self.key);
        found.map_or(
            '\0',
            |&(_, plain, shifted)| {
                if self.shift {
                    shifted
                } else {
                    plain
                }
            },
        )
    }

    /// Shift の有無で、違う字になるか。
    fn shiftable(self) -> bool {
        self.toggled().kana() != self.kana()
    }

    fn toggled(self) -> Self {
        Self {
            shift: !self.shift,
            ..self
        }
    }
}

/// 届いたキーの字を、Shift なしのキーにそろえる(JIS 配列)。「ー」と「ろ」のキーは、どちらも `\` と届く。
fn bare(key: char) -> char {
    match key {
        '!'..=')' => char::from(key as u8 + 0x10),
        '=' => '-',
        '~' => '^',
        '`' => '@',
        '{' => '[',
        '+' => ';',
        '*' => ':',
        '}' => ']',
        '<' => ',',
        '>' => '.',
        '?' => '/',
        '|' | '_' | '¥' => '\\',
        _ => key.to_ascii_lowercase(),
    }
}

impl KanaTyped {
    /// `keys` が、かな入力で `reading`(カタカナ)を打ったものなら、その打ち方。
    pub fn of(keys: &str, reading: &str) -> Option<Self> {
        let mut strokes = Vec::new();
        for c in reading.chars() {
            let (base, mark) = match pair(WITH_VOICED, PLAIN, c) {
                Some(base) => (base, Some(VOICED)),
                None => match pair(WITH_HALF_VOICED, HA_ROW, c) {
                    Some(base) => (base, Some(HALF_VOICED)),
                    None => (c, None),
                },
            };
            strokes.push(Stroke::of(base)?);
            strokes.extend(mark.and_then(Stroke::of));
        }
        let same = strokes.len() == keys.chars().count()
            && (strokes.iter())
                .zip(keys.chars())
                .all(|(stroke, key)| bare(char::from(stroke.key)) == bare(key));
        (same && !strokes.is_empty()).then_some(Self { strokes })
    }

    pub fn len(&self) -> usize {
        self.strokes.len()
    }

    /// Shift のずれを 1 か所か 2 か所直した読み。
    pub fn shift_fixes(&self, channel: TypoChannel, shift: ShiftSlips) -> Vec<ShiftFix> {
        let keep = keep(channel);
        let places: Vec<(usize, f64)> = (self.strokes.iter().enumerate())
            .filter(|(_, s)| s.shiftable())
            .map(|(i, s)| (i, if s.shift { shift.held } else { shift.late }.ln() - keep))
            .collect();
        let mut out = Vec::new();
        for (n, &(i, p)) in places.iter().enumerate() {
            out.extend(self.shift_fix(&[i], p));
            for &(j, q) in &places[n + 1..] {
                out.extend(self.shift_fix(&[i, j], p + q));
            }
        }
        out
    }

    /// 2 つの直し方を合わせたもの。同じ所を直していれば `None`。
    pub fn both(&self, a: &ShiftFix, b: &ShiftFix) -> Option<ShiftFix> {
        if a.places.iter().any(|i| b.places.contains(i)) {
            return None;
        }
        let places: Vec<usize> = a.places.iter().chain(&b.places).copied().collect();
        self.shift_fix(&places, a.channel + b.channel)
    }

    fn shift_fix(&self, places: &[usize], channel: f64) -> Option<ShiftFix> {
        let mut strokes = self.strokes.clone();
        for &i in places {
            strokes[i] = strokes[i].toggled();
        }
        Some(ShiftFix {
            reading: reading_of(&strokes)?,
            channel,
            places: places.to_vec(),
        })
    }

    /// Shift のずれのほかの打ち間違いを 1 か所だけ直した読み(カタカナ)と、その起こりやすさ(打ったとおりとの比、自然対数)。濁点が
    /// 前のかなに付かない読みは出さない。
    pub fn key_fixes(&self, channel: TypoChannel) -> Vec<(String, f64)> {
        let keep = keep(channel);
        let mut out = Vec::new();
        let strokes = &self.strokes;
        let mut add = |strokes: &[Stroke], p: f64| {
            if let Some(reading) = reading_of(strokes) {
                out.push((reading, p - keep));
            }
        };
        let with = |at: std::ops::Range<usize>, new: &[Stroke]| {
            let mut next = strokes.clone();
            next.splice(at, new.iter().copied());
            next
        };
        // 下の直し方は、打つ字が増えるほど別の言葉に読めてしまうので、短い読みでは試さない。
        if strokes.len() < super::typo::MIN_KEYS {
            return out;
        }
        let same = |i: usize, k: usize| strokes.get(k).is_some_and(|s| s.key == strokes[i].key);
        let near = |i: usize| {
            let mut keys = Vec::new();
            for k in [i.checked_sub(1), Some(i + 1)].into_iter().flatten() {
                if let Some(s) = strokes.get(k) {
                    let (row, column) = neighbors(s.key);
                    keys.push(s.key);
                    keys.extend(row);
                    keys.extend(column);
                }
            }
            keys.sort_unstable();
            keys.dedup();
            keys
        };
        for i in 0..strokes.len() {
            // 余分に打った。3 つ以上つづく同じ字と「ー」は、わざと伸ばしたもの。
            let run = (0..i).rev().take_while(|&k| same(i, k)).count()
                + (i..strokes.len()).take_while(|&k| same(i, k)).count();
            if run < 3 && strokes[i].kana() != 'ー' {
                let near = near(i);
                let p = if near.contains(&strokes[i].key) {
                    channel.insertion_adjacent / near.len() as f64
                } else {
                    (1.0 - channel.insertion_adjacent) / (KEYS - near.len() as f64)
                };
                add(&with(i..i + 1, &[]), (channel.insertion * p).ln());
            }
            // 隣どうしの入れ替え。
            if let Some(&next) = strokes.get(i + 1).filter(|next| **next != strokes[i]) {
                add(
                    &with(i..i + 2, &[next, strokes[i]]),
                    channel.transposition.ln(),
                );
            }
            // 隣のキーを打った。
            let (row, column) = neighbors(strokes[i].key);
            for (keys, share) in [
                (row, channel.substitution_row),
                (column, channel.substitution_column),
            ] {
                let p = (channel.substitution * share / keys.len() as f64).ln();
                for key in keys {
                    let other = Stroke { key, ..strokes[i] };
                    add(&with(i..i + 1, &[other]), p);
                }
            }
        }
        // 打ち抜けた。
        for i in 0..=strokes.len() {
            for &(key, plain, shifted) in ROWS.iter().copied().flatten() {
                for shift in [false, true] {
                    let small = shifted != plain && !"「」・".contains(shifted);
                    if !shift || small {
                        add(&with(i..i, &[Stroke { key, shift }]), channel.omission.ln());
                    }
                }
            }
        }
        out
    }
}

/// Shift のずれの起こりやすさ(Shift の要る字・要らない字 1 つごと)。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShiftSlips {
    /// 押すのが遅れた、または早く離した(「ょ」が「よ」になる)。
    pub late: f64,
    /// 離すのが遅れた、または早く押した(「よ」が「ょ」になる)。
    pub held: f64,
}

/// Shift のずれを直した読み。
#[derive(Debug, Clone, PartialEq)]
pub struct ShiftFix {
    /// 直した読み(カタカナ)。
    pub reading: String,
    /// そのずれの起こりやすさ(打ったとおりとの比、自然対数)。
    pub channel: f64,
    /// 直したキーの場所。
    places: Vec<usize>,
}

impl ShiftFix {
    pub fn count(&self) -> usize {
        self.places.len()
    }
}

/// 1 つのキーを正しく打つ起こりやすさ(自然対数)。
fn keep(channel: TypoChannel) -> f64 {
    (1.0 - channel.substitution - channel.omission - channel.insertion - channel.transposition).ln()
}

/// キーの並びの読み(カタカナ)。濁点が前のかなに付かなければ `None`。
fn reading_of(strokes: &[Stroke]) -> Option<String> {
    let mut out: Vec<char> = Vec::with_capacity(strokes.len());
    for stroke in strokes {
        let c = match stroke.kana() {
            VOICED => pair(PLAIN, WITH_VOICED, out.pop()?)?,
            HALF_VOICED => pair(HA_ROW, WITH_HALF_VOICED, out.pop()?)?,
            c => c,
        };
        out.push(c);
    }
    Some(out.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: ShiftSlips = ShiftSlips {
        late: 0.1,
        held: 0.01,
    };

    fn typed(keys: &str, reading: &str) -> KanaTyped {
        KanaTyped::of(keys, reading).expect("かな入力で打った文")
    }

    fn fixes(typed: &KanaTyped) -> Vec<(String, f64)> {
        let shift = typed.shift_fixes(TypoChannel::default(), SHIFT);
        let mut out: Vec<_> = (shift.into_iter())
            .map(|f| (f.reading, f.channel))
            .collect();
        out.extend(typed.key_fixes(TypoChannel::default()));
        out
    }

    fn has(typed: &KanaTyped, reading: &str) -> bool {
        fixes(typed).iter().any(|(r, _)| r == reading)
    }

    #[test]
    fn keys_are_matched_with_the_reading() {
        // びょういん。「ょ」は Shift+9(JIS 配列では ")")。
        assert_eq!(typed("v@)4ey", "ビョウイン").len(), 6);
        assert_eq!(typed("v@94ey", "ビヨウイン").len(), 6);
        // 「っ」は Shift+z で "Z" と届く。「ー」は「\」。「を」は Shift+0 が字にならないので "0"。
        assert!(KanaTyped::of("Z", "ッ").is_some());
        assert!(KanaTyped::of("b@\\b@\\0", "ゴーゴーヲ").is_some());
        assert!(KanaTyped::of("f[\\_", "パーロ").is_some());
        assert!(KanaTyped::of("wr>", "テス。").is_some());
        // ローマ字で打った文、途中を直して合わなくなった文、英字の残る文は、かな入力とみなさない。
        assert_eq!(KanaTyped::of("byouinn", "ビョウイン"), None);
        assert_eq!(KanaTyped::of("v@94e", "ビヨウイン"), None);
        assert_eq!(KanaTyped::of("t", "ｔ"), None);
        assert_eq!(KanaTyped::of("", ""), None);
    }

    #[test]
    fn every_kana_key_can_be_read_back() {
        for (key, plain, shifted) in ROWS.iter().copied().flatten().copied() {
            assert_eq!(Stroke { key, shift: false }.kana(), plain);
            assert_eq!(Stroke { key, shift: true }.kana(), shifted);
            assert_eq!(Stroke::of(plain), Some(Stroke { key, shift: false }));
        }
        assert_eq!(ROWS.iter().map(|r| r.len()).sum::<usize>(), KEYS as usize);
    }

    #[test]
    fn shift_slips_are_undone() {
        assert!(has(&typed("v@94ey", "ビヨウイン"), "ビョウイン"));
        assert!(has(&typed("ezq", "イツタ"), "イッタ"));
        assert!(has(&typed("w@r.", "デスル"), "デス。"));
        // 離すのが遅れた。
        assert!(has(&typed("g)$", "キョゥ"), "キョウ"));
        // 2 か所。
        assert!(has(
            &typed("g94v@94ey", "キヨウビヨウイン"),
            "キョウビョウイン"
        ));
        // 1 か所のずれは、ほかの打ち間違いより起こりやすい。
        let all = fixes(&typed("v@94ey", "ビヨウイン"));
        let best = all.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        assert!(best.1 > (0.1f64).ln(), "{best:?}");
    }

    #[test]
    fn shift_fixes_are_joined() {
        // ちよつとまつて → ちょっとまって。
        let typed = typed("a9zsjzw", "チヨツトマツテ");
        let fixes = typed.shift_fixes(TypoChannel::default(), SHIFT);
        let find = |reading: &str| fixes.iter().find(|f| f.reading == reading).unwrap();
        let (two, one) = (find("チョットマツテ"), find("チヨツトマッテ"));
        let all = typed.both(two, one).unwrap();
        assert_eq!((all.reading.as_str(), all.count()), ("チョットマッテ", 3));
        assert!((all.channel - two.channel - one.channel).abs() < 1e-9);
        assert_eq!(typed.both(two, find("チョツトマツテ")), None);
    }

    #[test]
    fn other_slips_are_undone() {
        // 隣のキー(き→く)、濁点の抜け、余分、入れ替え。
        assert!(has(&typed("gjf@w", "キマバテ"), "クマバテ"));
        assert!(has(&typed("tzb4", "カツコウ"), "ガツコウ"));
        assert!(has(&typed("ttzb4", "カカツコウ"), "カツコウ"));
        assert!(has(&typed("tbz4", "カコツウ"), "カツコウ"));
        // 3 つ以上つづく字は、わざと伸ばしたもの。
        assert!(!has(&typed("zqu333", "ツタナアアア"), "ツタナアア"));
        // 短い読みでは、Shift のずれだけを試す。
        assert!(!has(&typed("uf", "ナハ"), "ハナ"));
    }
}

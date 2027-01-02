//! かな入力(JIS 配列)で打ったキーと、画面のかなを対応させる(docs/adr/0141)。
//!
//! かな入力では 1 つのキーが 1 つのかなになり、濁点と半濁点だけが別のキーになる。同じキーでも Shift で字が変わり(「わ」と
//! 「を」)、「ー」と「ろ」は同じ字で届くので、キーだけからはかなが決まらない。画面のかなを一緒に受け取る。

/// 濁点・半濁点のキーを足して打つかな。
const MARKED: &str = "ガギグゲゴザジズゼゾダヂヅデドバビブベボパピプペポヴ";
const SMALL: &str = "ァィゥェォャュョッヮヵヶ";

/// かな 1 つと、それを打ったキーの終わり。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KanaUnit {
    pub end: usize,
    pub kana: char,
    /// かな入力では使わない、Shift と一緒に打った英字(「Google」の「G」)。
    pub shifted: bool,
}

/// かな入力で打った文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanaTyped {
    units: Vec<KanaUnit>,
}

impl KanaTyped {
    /// `keys` を打って `reading`(ひらがなかカタカナ)になったとみなせなければ `None`。
    pub fn new(keys: &str, reading: &str) -> Option<Self> {
        if !keys.is_ascii() {
            return None;
        }
        let mut units = Vec::new();
        let mut end = 0;
        for kana in reading.chars().map(katakana) {
            let start = end;
            end += if MARKED.contains(kana) { 2 } else { 1 };
            let typed = keys.get(start..end)?;
            units.push(KanaUnit {
                end,
                kana,
                shifted: typed.bytes().any(|b| b.is_ascii_uppercase()) && !SMALL.contains(kana),
            });
        }
        (end == keys.len()).then_some(Self { units })
    }

    /// `at` 番目のキーから始まるかな。かなの途中(濁点だけ)からなら `None`。
    pub(crate) fn from(&self, at: usize) -> Option<&[KanaUnit]> {
        let first = match at {
            0 => 0,
            _ => self.units.iter().position(|u| u.end == at)? + 1,
        };
        Some(&self.units[first..])
    }
}

fn katakana(c: char) -> char {
    match c {
        'ぁ'..='ゖ' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_keys_with_kana() {
        let typed = KanaTyped::new("t@h", "がく").unwrap();
        let ends = |at| typed.from(at).map(|u| u.iter().map(|u| u.end).collect());
        assert_eq!(ends(0), Some(vec![2, 3]));
        assert_eq!(ends(1), None);
        assert_eq!(ends(2), Some(vec![3]));
        assert_eq!(KanaTyped::new("th", "がく"), None);
        assert_eq!(KanaTyped::new("t@h", "が"), None);
    }

    #[test]
    fn shifted_letters_are_english_except_small_kana() {
        let shifted = |keys, reading| KanaTyped::new(keys, reading).unwrap().units[0].shifted;
        assert!(shifted("G", "き"));
        assert!(!shifted("Z", "っ") && !shifted("E", "ぃ"));
    }
}

//! 同じ言葉のかなと漢字の書き分けを、人がふだん書く形にそろえる(凄い → すごい、絵を書く → 絵を描く、わからない → 分からない、
//! 完成しだい → 完成次第)。
//!
//! 変えるのは、人が書いた文章で数えて片方が多いものと、片方が誤用のものだけ。「分かる」は半々に近いので、公用文の書き方に合わせた。
//! 「為」「事が出来る」「物」「うえで」のように、人があまり書かない形へは変えない。数は docs/verification/ajimee-v2-20270101.md。
//!
//! 前の文が元の書き方なら、合わせて変えない。元の文は 2 番目に残る。

/// 「様子が伺える」の「が」の前。「私が伺えます」(行ける)と分ける。
const SEEN_IN: &[&str] = &[
    "こと",
    "様子",
    "さ",
    "み",
    "性",
    "姿",
    "姿勢",
    "跡",
    "気持ち",
    "思い",
    "傾向",
    "影響",
    "人柄",
    "意図",
    "努力",
    "工夫",
];
/// 「描く」もの。
const DRAWN: &[&str] = &["絵", "図", "イラスト", "漫画", "マンガ"];
/// 「図」で終わっても、描かないもの。
const NOT_DRAWN: &[&str] = &["意図", "合図", "企図", "指図"];

/// `text` の中の、直す所(文字の場所)と書き方。
struct Change {
    at: usize,
    from: &'static str,
    to: &'static str,
}

fn is_kanji(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// 前の文(すぐ前の `before`)に続く `rest` の先頭が、直す所か。
fn change(before: &str, rest: &str) -> Option<(&'static str, &'static str)> {
    let starts = |words: &[&str]| words.iter().any(|w| rest.starts_with(w));
    if starts(&["わから", "わかり", "わかる", "わかっ", "わかれば"]) {
        return Some(("わか", "分か"));
    }
    if starts(&["凄い", "凄く", "凄か", "凄け"]) && !before.ends_with(['物', 'の']) {
        return Some(("凄", "すご"));
    }
    if starts(&["書か", "書き", "書く", "書け", "書こ", "書い"])
        && !starts(&["書き込", "書き写", "書き留", "書き置"])
    {
        let thing = before.strip_suffix(['を', 'も'])?;
        let drawn = DRAWN.iter().any(|w| thing.ends_with(w))
            && !NOT_DRAWN.iter().any(|w| thing.ends_with(w));
        return drawn.then_some(("書", "描"));
    }
    if let Some(after) = rest.strip_prefix("しだい") {
        // 「完成しだい」「決まりしだい」「使い方しだいで」。「少しだいぶ」「しだいに」は別の言葉。
        let noun = before.ends_with(|c: char| is_kanji(c) || "りい".contains(c));
        let ends =
            after.is_empty() || after.starts_with(|c: char| is_kanji(c) || "、。で".contains(c));
        return (noun && ends).then_some(("しだい", "次第"));
    }
    if rest.starts_with("伺え") {
        let seen = before.strip_suffix('が')?;
        let seen = SEEN_IN.iter().any(|w| seen.ends_with(w));
        return seen.then_some(("伺", "うかが"));
    }
    None
}

/// 1 番目の文 `segments`(読みの文字数と表記)を、ふだんの書き方にした文節。直す所がなければ `None`。`left` は前の文。
pub(crate) fn fix(segments: &[(usize, String)], left: &str) -> Option<Vec<(usize, String)>> {
    let text: String = segments.iter().map(|(_, s)| s.as_str()).collect();
    let whole = format!("{left}{text}");
    let changes: Vec<Change> = whole[left.len()..]
        .char_indices()
        .enumerate()
        .filter_map(|(at, (byte, _))| {
            let (before, rest) = whole.split_at(left.len() + byte);
            let (from, to) = change(before, rest)?;
            (!left.contains(from) || left.contains(to)).then_some(Change { at, from, to })
        })
        .collect();
    if changes.is_empty() {
        return None;
    }
    let mut at = 0;
    let fixed = segments.iter().map(|(len, surface)| {
        let mut made = String::with_capacity(surface.len());
        for c in surface.chars() {
            let here = (changes.iter())
                .find(|change| (change.at..change.at + change.from.chars().count()).contains(&at));
            match here {
                // 直す所が文節をまたいでも、文字は失わない(始まった文節に入る)。
                Some(change) if change.at == at => made.push_str(change.to),
                Some(_) => {}
                None => made.push(c),
            }
            at += 1;
        }
        (*len, made)
    });
    Some(fixed.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str, left: &str) -> String {
        fix(&[(1, text.to_owned())], left).map_or_else(|| text.to_owned(), |mut s| s.remove(0).1)
    }

    #[test]
    fn usual_spellings() {
        for (left, text, want) in [
            ("", "凄い混雑なんですよ", "すごい混雑なんですよ"),
            ("", "凄く良い", "すごく良い"),
            ("", "構成図を書くための道具", "構成図を描くための道具"),
            ("絵を", "書いた", "描いた"),
            ("", "よくわからない", "よく分からない"),
            ("", "わかりました", "分かりました"),
            ("人物であることが", "伺える", "うかがえる"),
            ("", "作成しだい共有します", "作成次第共有します"),
            ("", "決まりしだい、連絡します", "決まり次第、連絡します"),
        ] {
            assert_eq!(one(text, left), want);
        }
    }

    #[test]
    fn other_meanings_and_earlier_spellings_stay() {
        for (left, text) in [
            ("", "物凄い音"),
            ("", "意図を書く"),
            ("", "手紙を書く"),
            ("", "絵を書き込む"),
            ("", "私が伺えます"),
            ("", "明日は伺えません"),
            ("", "違いわかめ"),
            ("", "少しだいぶ良い"),
            ("", "変化ししだいに慣れた"),
            ("まだわからない。", "わかったら言う"),
            ("凄い人だ。", "凄く速い"),
        ] {
            assert_eq!(one(text, left), text);
        }
    }

    #[test]
    fn keeps_the_segments() {
        let segments = [(2, "絵を".to_owned()), (2, "書く".to_owned())];
        assert_eq!(
            fix(&segments, ""),
            Some(vec![(2, "絵を".to_owned()), (2, "描く".to_owned())])
        );
    }
}

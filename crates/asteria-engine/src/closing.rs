//! 文の終わりの「。」。打っても打たなくても、同じ文なら同じ答えにする。
//!
//! AI の答えは、同じ文でも「。」まで打ってから変換するかどうかで変わる(2,067 文のうち 54 文)。「。」があると、AI は
//! そこで文が終わると分かり、言葉も書き方も良い方へ寄る(「機械の使用を確かめる」→「機械の仕様を確かめる。」)。
//! 打つ人には、「。」を付けただけで違う字になるのは偶然に見える。そこで、文の終わりの形で終わる読みは「。」を付けた文として
//! 選び、出す前に「。」を取る(docs/verification/same-answer-20261226.md)。
//!
//! 助詞や名詞で終わる途中までの入力、短い入力、後ろに文が続く所では付けない。
//!
//! GPU のない PC の AI(mitsume)は、「。」があっても良くならない。そちらでは逆に、「。」を外して変換する
//! ([`crate::mitsume::Converter::convert_sentence`])。

use asteria_common::kana::kata_to_hira;

use crate::{knobs, ChooseRequest, ChooseResult, KeyStroke};

/// 付ける印。
const MARK: char = '。';

/// 文の終わりの印。字数で変わる決まりでは数えない。
const END_MARKS: &str = "。．！？!?";

/// 読みがこの文字数より短いときは付けない。単語だけの入力は、文かどうか分からない。
const MIN_READING: usize = 10;

/// 文の終わりに来る字(動詞・形容詞・助動詞の終わりの形と、文末の助詞)。名詞や副詞にもよくある「な・さ・く」は入れない。
const FINAL_KANA: &str = "ただるいうすむぶぐぬつんねよかぞぜわ";

/// カーソルの後ろがこれで始まるなら、文はここで終わっている。
const AFTER_SENTENCE: &str = "\r\n。．！？!?」』）)";

/// 読みの文字数。文の終わりの印は数えない。
pub(crate) fn sentence_len(reading: &str) -> usize {
    reading
        .trim_end_matches(|c| END_MARKS.contains(c))
        .chars()
        .count()
}

/// 「。」を付けて選ぶ要求。付けない入力なら `None`。
///
/// 文の終わりの形かは、外から渡された文(Mozc の 1 番目)で見る。読みだけでは「教会(きょうかい)」と「高い(たかい)」の「い」を
/// 分けられないが、表記の最後も「い」のままなら、送り仮名か助動詞だと分かる。
pub(crate) fn close(req: &ChooseRequest) -> Option<ChooseRequest> {
    if knobs::is_off("ASTERIA_ENGINE_CLOSING") || req.reading.chars().count() < MIN_READING {
        return None;
    }
    let next = req.following.chars().next();
    if next.is_some_and(|c| !AFTER_SENTENCE.contains(c)) {
        return None;
    }
    let last = req.extra.first()?.surface().chars().next_back()?;
    if !FINAL_KANA.contains(last) || !kata_to_hira(&req.reading).ends_with(last) {
        return None;
    }
    let mut closed = req.clone();
    closed.reading.push(MARK);
    if !closed.keys.is_empty() {
        closed.keys.push(KeyStroke {
            key: ".".to_owned(),
            time_ms: 0,
        });
    }
    for sentence in &mut closed.extra {
        sentence.segments.push((1, MARK.to_string()));
    }
    Some(closed)
}

/// [`close`] で付けた「。」を、答えから取る。「。」で終わらない答え(「．」など)は、同じ文が別にあるので捨てる。
pub(crate) fn open(result: &mut ChooseResult) {
    result.choices.retain_mut(|choice| {
        let Some((chars, surface)) = choice.segments.last_mut() else {
            return false;
        };
        if surface.pop() != Some(MARK) || *chars == 0 {
            return false;
        }
        *chars -= 1;
        // 「。」だけの文節は取り除く。読みと表記の片方だけが残った文節は、読みの長さが合わないので使わない。
        match (*chars, surface.is_empty()) {
            (0, true) => {
                choice.segments.pop();
            }
            (0, false) | (_, true) => return false,
            _ => {}
        }
        if choice.reading.ends_with(MARK) {
            choice.reading.pop();
        }
        !choice.segments.is_empty()
    });
}

use super::*;

#[test]
fn table_counts_words_and_prefixes() {
    let words = [
        ("go", 100),
        ("google", 300),
        ("good", 50),
        ("park", 10),
        ("go", 5),
    ];
    let table = EnglishTable::from_words(words.map(|(w, n)| (w.to_owned(), n)));
    let one = EnglishTable::from_words([("x".to_owned(), 100), ("y".to_owned(), 350)]);
    assert_eq!(table.cost("go"), one.cost("x"));
    assert_eq!(table.cost_of_prefix("goo"), one.cost("y"));
    assert_eq!(table.cost("goo"), None);
    assert_eq!(table.cost_of_prefix("q"), None);
    assert!(table.cost("google") < table.cost("park"));
}

#[test]
fn table_reads_both_lists() {
    let table = EnglishTable::parse(
        "mitsume-english 1\n#words\npdf\t500\tPDF\npic.twitter.com\t9\n#en grams 1\nzzz\t5\n",
        "# 説明\nクラブ\tClub\nピーディーエフ\tPDF\n",
    );
    assert!(table.cost("pdf") < table.cost("club"));
    assert_eq!(table.cost("zzz"), None);
}

#[test]
fn before_tells_the_language_being_written() {
    for (left, expected) in [
        ("", Before::Nothing),
        ("前の行\n", Before::Nothing),
        ("今日は", Before::Japanese),
        ("今日は ", Before::Japanese),
        ("Google", Before::Japanese),
        ("I ", Before::English(1)),
        ("I want ", Before::English(2)),
        ("I want to go ", Before::English(3)),
        ("明日 Google ", Before::English(1)),
        ("今日はGitHub ", Before::English(1)),
        ("12 ", Before::Nothing),
        ("We meet at 3 ", Before::English(3)),
        ("1. ", Before::Nothing),
    ] {
        assert_eq!(Before::of(left), expected, "{left}");
    }
}

#[test]
fn counts_kana_spelled_with_c() {
    assert_eq!(crate::split::spelled_with_c("canocuco"), 3);
    assert_eq!(crate::split::spelled_with_c("chikaku"), 0);
}

#[test]
fn finds_addresses_and_shortened_words() {
    use crate::split::{is_address, shortened};
    assert!(is_address("https://example.com/a.html"));
    assert!(!is_address("httpwotukau"));
    assert!(shortened("don't", 4, "t"));
    assert!(shortened("we'll", 3, "ll"));
    assert!(!shortened("'t", 1, "t"));
    assert!(!shortened("don't", 0, "don"));
}

#[test]
fn space_after_the_first_word_depends_on_the_word() {
    use crate::{
        english::opens_sentence,
        split::{ends_in_english, is_number},
    };
    for word in ["She", "Fix", "GitHub", "I", "i", "thanks", "let's", "Yes,"] {
        assert!(opens_sentence(word), "{word}");
    }
    for word in ["github", "line", "test"] {
        assert!(!opens_sentence(word), "{word}");
    }
    assert!(ends_in_english("I have a pen.\n"));
    assert!(!ends_in_english("今日は晴れ。\n"));
    assert!(!ends_in_english(""));
    assert!(is_number("3") && is_number("10:30") && is_number("$5"));
    assert!(!is_number("3ji") && !is_number("-"));
}

/// かな入力(docs/adr/0141)。「Google」の後の「0」は「を」のキー。
#[test]
fn separates_english_typed_with_kana_keys() {
    use asteria_composer::RomajiTable;
    use asteria_dict::{DictBuilder, Dictionary};
    use std::sync::Arc;

    let mut builder = DictBuilder::new();
    for (reading, surface, cost) in [("ヲ", "を", 500), ("ツカウ", "使う", 3000)] {
        builder.add(reading, surface, 0, 0, cost, 0).unwrap();
    }
    builder.set_connection(1, 1, vec![0]).unwrap();
    let dict = Dictionary::from_bytes(builder.build().unwrap()).unwrap();
    let table = Arc::new(RomajiTable::mozc());
    let english = EnglishTable::from_words([("google".to_owned(), 100)]);
    let split = |keys: &str, kana: &str, left: &str| {
        let splitter = Splitter {
            dict: &dict,
            table: &table,
            english: &english,
            weights: Weights::for_kana(),
            kana: KanaTyped::new(keys, kana),
        };
        let pieces = splitter.split(keys, left, false).pieces;
        pieces
            .into_iter()
            .map(|p| (keys[p.keys].to_owned(), p.lang == Lang::English))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        split("google0zt4", "きららきりいをつかう", ""),
        [("google".to_owned(), true), ("0zt4".to_owned(), false)]
    );
    assert_eq!(split("zt4", "つかう", ""), [("zt4".to_owned(), false)]);
    // 英文の途中では、数字のキーは数字。
    assert_eq!(split("3", "あ", "I have "), [("3".to_owned(), true)]);
    assert_eq!(split("3", "あ", "今日は"), [("3".to_owned(), false)]);
}

/// 英字のまま打ち始めたとき、いつ日本語と決めるか(docs/adr/0120)。
#[test]
fn japanese_is_decided_later_at_the_start_of_a_line() {
    use asteria_composer::RomajiTable;
    use asteria_dict::{DictBuilder, Dictionary};
    use std::sync::Arc;

    let mut builder = DictBuilder::new();
    for (reading, surface, cost) in [
        ("ソ", "素", 5000),
        ("ソラ", "空", 3000),
        ("ソラハ", "空は", 3500),
        ("ソラハアオイ", "空は青い", 4000),
    ] {
        builder.add(reading, surface, 0, 0, cost, 0).unwrap();
    }
    builder.set_connection(1, 1, vec![0]).unwrap();
    let dict = Dictionary::from_bytes(builder.build().unwrap()).unwrap();
    let table = Arc::new(RomajiTable::mozc());
    let english = EnglishTable::from_words([("sorry".to_owned(), 100), ("so".to_owned(), 500)]);
    let splitter = Splitter {
        dict: &dict,
        table: &table,
        english: &english,
        weights: Weights::default(),
        kana: None,
    };
    let decided = |left: &str| {
        let keys = "sorahaaoi";
        (1..=keys.len()).find(|end| splitter.is_japanese(&keys[..*end], left))
    };
    let start = decided("").unwrap();
    let after_japanese = decided("今日の").unwrap();
    assert!(after_japanese < start, "{after_japanese} {start}");
    assert!(start < "sorahaaoi".len());
    // まだかなにならない子音は、どこでも英字のまま。記号は、いつも今までどおり。
    assert!(!splitter.is_japanese("s", "今日の"));
    assert!(splitter.is_japanese("-", ""));

    // 「so」は「そ」とも読めるが、行の始めで Space を押したら英文の始まり。日本語の続きでは、今までどおり変換する。
    for left in ["", "終わり。\n"] {
        assert!(splitter.space_ends_word("so", left));
    }
    for left in ["今日の", "今日の "] {
        assert!(!splitter.space_ends_word("so", left));
    }
    // 「よう」と読んで変換する人がいる。
    assert!(!splitter.space_ends_word("you", ""));
}

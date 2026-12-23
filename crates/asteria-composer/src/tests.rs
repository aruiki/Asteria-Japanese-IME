#![allow(clippy::unwrap_used)]

use proptest::prelude::*;

use super::*;

fn compose(keys: &str) -> Composer {
    let mut c = Composer::default();
    keys.chars().for_each(|k| c.push(k));
    c
}

fn read(keys: &str) -> String {
    let mut c = compose(keys);
    c.flush();
    c.reading()
}

/// Mozc の表と当て方で読む。
fn read_mozc(keys: &str) -> String {
    let mut c = Composer::new(Arc::new(RomajiTable::mozc()));
    keys.chars().for_each(|k| c.push(k));
    c.flush();
    c.reading()
}

#[test]
fn bundled_table_parses() {
    RomajiTable::parse_tsv(MS_IME_TABLE).unwrap();
    RomajiTable::parse_tsv(&format!("{MS_IME_TABLE}\n{MOZC_EXTRA_TABLE}")).unwrap();
}

/// 打ち間違いでできた並びも、Mozc と同じ読みになる(右は Mozc の画面に出た読み)。
#[test]
fn mozc_table_reads_odd_keys_like_mozc() {
    for (keys, shown) in [
        ("swiseie-ai", "スィセイエーアイ"),
        ("kikaigakoshouzhita", "キカイガコショウ←イタ"),
        ("nituitssitumon", "ニツイtsシツモン"),
        ("switch", "スィッch"),
        ("nisikyyusyuu", "ニシkyユシュウ"),
        ("tayioukouhatudenn", "タyイオウコウハツデン"),
        ("kabunushyiuutai", "カブヌshyイウウタイ"),
        ("zkianwohakaru", "↑イアンヲハカル"),
        ("kouz.kaisetu", "コウ…カイセツ"),
        ("kusurizwonomu", "クスリズォノム"),
        ("yuuxtyoginkou", "ユウxtヨギンコウ"),
        ("nytyori", "nyチョリ"),
        ("twanywotukau", "トァnyヲツカウ"),
        ("company", "コmパny"),
        ("yi", "yイ"),
        ("kakkoii", "カッコイイ"),
        ("konnnitiha", "コンニチハ"),
    ] {
        assert_eq!(read_mozc(keys), shown, "{keys}");
    }
    // MS-IME 互換表の当て方は変えない。
    assert_eq!(read("tssi"), "tッシ");
}

#[test]
fn basic_syllables_are_katakana() {
    assert_eq!(read("asuteria"), "アステリア");
    assert_eq!(read("shinbun"), "シンブン");
    assert_eq!(read("kyouha"), "キョウハ");
    assert_eq!(read("vu"), "ヴ");
}

#[test]
fn n_rules() {
    assert_eq!(read("konnnichiha"), "コンニチハ");
    assert_eq!(read("kan'i"), "カンイ");
    assert_eq!(read("kani"), "カニ");
    assert_eq!(read("nna"), "ンア");
    assert_eq!(read("hon"), "ホン", "末尾の n は確定時にンになる");
    // 確定前は n を保留する。
    assert_eq!(compose("hon").reading(), "ホn");
}

#[test]
fn doubled_consonants_and_small_tsu() {
    assert_eq!(read("kitte"), "キッテ");
    assert_eq!(read("zasshi"), "ザッシ");
    assert_eq!(read("xtu"), "ッ");
    assert_eq!(read("ltu"), "ッ");
    assert_eq!(read("ltsu"), "ッ");
}

#[test]
fn wi_we_and_symbols() {
    assert_eq!(read("wi"), "ウィ");
    assert_eq!(read("we"), "ウェ");
    assert_eq!(read("ra-men"), "ラーメン");
    assert_eq!(read("[a]"), "「ア」");
    assert_eq!(read("a,i."), "ア、イ。");
}

#[test]
fn unknown_keys_pass_through() {
    assert_eq!(read("q1"), "q1");
    assert_eq!(read("ky"), "ky");
}

#[test]
fn units_keep_raw_keys() {
    let mut c = compose("kitte");
    c.flush();
    let pairs: Vec<(&str, &str)> = c
        .units()
        .iter()
        .map(|u| (u.kana.as_str(), u.keys.as_str()))
        .collect();
    assert_eq!(pairs, [("キ", "ki"), ("ッ", "t"), ("テ", "te")]);
    assert_eq!(c.raw_keys(), "kitte");

    let mut c = compose("kann");
    c.flush();
    let keys: Vec<&str> = c.units().iter().map(|u| u.keys.as_str()).collect();
    assert_eq!(keys, ["ka", "nn"]);
}

#[test]
fn backspace_removes_pending_then_units() {
    let mut c = compose("kak");
    c.backspace();
    assert_eq!(c.reading(), "カ");
    c.backspace();
    assert!(c.is_empty());
}

#[test]
fn table_can_be_replaced_at_runtime() {
    let table = RomajiTable::parse_tsv("ka\tが\nq\tを\n").unwrap();
    let mut c = compose("ka");
    c.set_table(Arc::new(table));
    c.push('q');
    c.push('k');
    c.push('a');
    assert_eq!(c.reading(), "カヲガ");
}

#[test]
fn table_errors() {
    assert_eq!(
        RomajiTable::parse_tsv("a\n").unwrap_err(),
        TableError::Columns { line: 1 }
    );
    assert_eq!(
        RomajiTable::parse_tsv("\n\tあ\n").unwrap_err(),
        TableError::EmptyInput { line: 2 }
    );
    assert_eq!(
        RomajiTable::parse_tsv("k\tっ\tk\n").unwrap_err(),
        TableError::PendingTooLong { line: 1 }
    );
    assert!(matches!(
        RomajiTable::parse_tsv("a\tあ\na\tア\n").unwrap_err(),
        TableError::Duplicate { line: 2, .. }
    ));
}

proptest! {
    /// 生キー列はどう入力しても失われず、順序も保たれる(REQ-5-3)。
    #[test]
    fn raw_keys_are_preserved(keys in "[a-z',.\\-\\[\\]]{0,24}") {
        let mut c = compose(&keys);
        prop_assert_eq!(c.raw_keys(), keys.clone());
        c.flush();
        prop_assert_eq!(c.raw_keys(), keys.clone());
        let joined: String = c.units().iter().map(|u| u.keys.as_str()).collect();
        prop_assert_eq!(joined, keys);
    }

    /// 確定後の読みに ASCII の英小文字が残るのは、規則に当たらなかったキーだけ。
    #[test]
    fn flushed_units_have_kana_or_raw(keys in "[a-z]{0,24}") {
        let mut c = compose(&keys);
        c.flush();
        for u in c.units() {
            if u.kana.is_ascii() {
                prop_assert_eq!(&u.kana, &u.keys);
            }
        }
    }
}

#[test]
fn cursor_moves_between_kana_for_insert_and_delete() {
    let mut c = compose("kaki");
    assert_eq!(c.cursor(), 2);
    c.move_left();
    assert_eq!(c.cursor(), 1);
    // カーソルの位置に入れる。保留中のキーもその位置に出る。
    c.push('k');
    assert_eq!((c.reading().as_str(), c.cursor()), ("カkキ", 2));
    c.push('u');
    assert_eq!((c.reading().as_str(), c.cursor()), ("カクキ", 2));
    assert_eq!(c.raw_keys(), "kakuki");
    // カーソルの前を消す。
    c.backspace();
    assert_eq!((c.reading().as_str(), c.cursor()), ("カキ", 1));
    // 端より先へは動かない。
    c.move_left();
    c.move_left();
    c.backspace();
    assert_eq!((c.reading().as_str(), c.cursor()), ("カキ", 0));
    c.move_right();
    c.move_right();
    c.move_right();
    assert_eq!(c.cursor(), 2);
    // 動かすと保留中のキーは確定する。
    c.move_left();
    c.push('n');
    c.move_right();
    assert_eq!((c.reading().as_str(), c.cursor()), ("カンキ", 3));
    c.clear();
    assert_eq!(c.cursor(), 0);
}

proptest! {
    /// 途中から読み直したかなは、頭から読んだかなと同じ。
    #[test]
    fn replaced_kana_equals_composing_from_the_start(
        keys in "[aiueokstnhmyrwgzdbpcjlxvqf',.-]{0,24}",
        with in "[aiueokstnhmyrwgzdbpcjlxvqf',.-]{0,3}",
        a in 0usize..25,
        b in 0usize..25,
    ) {
        let chars: Vec<char> = keys.chars().collect();
        let (from, to) = (a.min(b).min(chars.len()), a.max(b).min(chars.len()));
        let with: Vec<char> = with.chars().collect();
        let edited: String = chars[..from].iter().chain(&with).chain(&chars[to..]).collect();
        type Read = fn(&str) -> String;
        for (table, read) in [
            (RomajiTable::ms_ime(), read as Read),
            (RomajiTable::mozc(), read_mozc as Read),
        ] {
            let trace = KanaTrace::new(&table, &keys);
            prop_assert_eq!(trace.kana(), read(&keys));
            prop_assert_eq!(trace.replaced(from, to, &with), read(&edited));
        }
    }
}

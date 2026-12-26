use headwater_formats::keyvalues::{
    Document, Pair, Value, find_block, find_text, is_true, parse, parse_words, parse_words_of_pads,
    write,
};

fn text(pair: &Pair) -> (&str, &str) {
    match &pair.value {
        Value::Text(text) => (&pair.key, text),
        Value::Block(_) => panic!("{} is a block", pair.key),
    }
}

fn texts(document: &Document) -> Vec<(&str, &str)> {
    document.pairs.iter().map(text).collect()
}

#[test]
fn keeps_order_repeats_and_nesting() {
    let document = parse(b"Outer{ game one \"game\"\t\"two words\"\r\n GAME{a b}}last x").unwrap();
    let outer = find_block(&document.pairs, "outer").unwrap();
    assert_eq!(
        (text(&outer[0]), text(&outer[1])),
        (("game", "one"), ("game", "two words"))
    );
    assert_eq!(
        find_text(find_block(outer, "game").unwrap(), "A"),
        Some("b")
    );
    assert_eq!(outer[2].line, 2);
    assert_eq!(find_text(&document.pairs, "LAST"), Some("x"));
}

#[test]
fn comments_end_with_the_line_and_a_wildcard_starts_none() {
    let data = b"// first\na |gameinfo_path|custom/* // note { \"\nb c/d //\n//e f";
    let document = parse(data).unwrap();
    assert_eq!(
        texts(&document),
        [("a", "|gameinfo_path|custom/*"), ("b", "c/d")]
    );
}

#[test]
fn quotes_protect_everything_and_backslashes_stay() {
    let document = parse(br#"a "C:\new\{t}//x" b """#).unwrap();
    assert_eq!(texts(&document), [("a", r"C:\new\{t}//x"), ("b", "")]);
}

/// `docs/formats/game-content.md`, 1.4.
#[test]
fn conditions_choose_pairs_and_blocks() {
    let text = br#"a 1 [$DECK] a 2 [$win32] a 3
        "b" { c d } b [$X360] { c e }  // [$DECK]
        [!$X360] e "[$X360]" f [1 [$X {g h}"#;
    let document = parse(text).unwrap();
    let keys: Vec<_> = document.pairs.iter().map(|pair| &pair.key[..]).collect();
    // Without a closing bracket or a `$` it is ordinary text.
    assert_eq!(keys, ["a", "a", "b", "e", "f", "[$X"]);
    // The first one that is there counts.
    assert_eq!(find_text(&document.pairs, "A"), Some("2"));
    assert_eq!(find_text(&document.pairs, "e"), Some("[$X360]"));
    assert_eq!(find_text(&document.pairs, "f"), Some("[1"));
    let warning = "line 3: a condition before a name is ignored";
    assert_eq!(document.warnings, [warning]);
}

#[test]
fn conditions_ask_for_the_machine() {
    for (name, is_so) in [
        ("$WIN32", true),
        ("$X360", false),
        ("$DECK", false),
        ("$WINDOWS", cfg!(windows)),
        ("$LINUX", cfg!(target_os = "linux")),
        ("$OSX", cfg!(target_os = "macos")),
        ("$posix", !cfg!(windows)),
        ("$PS3", false),
    ] {
        assert_eq!(is_true(&format!("[{name}]")), is_so, "{name}");
        assert_eq!(is_true(&format!("[!{name}]")), !is_so, "!{name}");
        let document = parse(format!("a b [!{name}] c d [!{name}]").as_bytes()).unwrap();
        assert_eq!(document.pairs.len(), if is_so { 0 } else { 2 }, "{name}");
        // An unknown name is told once.
        let count = usize::from(name == "$PS3");
        assert_eq!(document.warnings.len(), count, "{:?}", document.warnings);
    }
    // No file of the game has these. They never count.
    for text in [
        "a b [$WIN32 && !$X360]",
        "a b [!$X360||$DECK]",
        "a b [$WIN32] [$WIN32]",
        "a [$WIN32][!$DECK] { b c }",
    ] {
        let document = parse(text.as_bytes()).unwrap();
        assert!(document.pairs.is_empty(), "{text}");
        assert_eq!(document.warnings.len(), 1, "{text}");
    }
}

#[test]
fn files_named_by_others_do_not_shift_pairs() {
    let data = b"a b\n#Base \"x.res\" #base y [$X360]\n#INCLUDE z\nc { #base w d e }";
    let document = parse(data).unwrap();
    assert_eq!(document.bases, ["x.res"]);
    assert_eq!(text(&document.pairs[0]), ("a", "b"));
    let block = find_block(&document.pairs, "c").unwrap();
    assert_eq!((document.pairs.len(), block.len()), (2, 1));
    assert_eq!(document.warnings.len(), 2, "{:?}", document.warnings);
    assert!(document.warnings[0].contains("line 3") && document.warnings[0].contains("#INCLUDE"));
}

/// `docs/formats/game-content.md`, 1.3.
#[test]
fn whoever_has_a_gamepad_reads_the_words_of_consoles() {
    let text = br#"t { a "1" [$WIN32] a "2" [$X360] b "3\n" c "4" [!$X360] d "5" [$DECK] }"#;
    let read = |parse: fn(&[u8]) -> Result<Document, String>| {
        let document = parse(text).unwrap();
        let block = find_block(&document.pairs, "t").unwrap().to_vec();
        ["a", "b", "c", "d"].map(|key| find_text(&block, key).map(str::to_owned))
    };
    let own = |text: &str| Some(text.to_owned());
    assert_eq!(read(parse_words), [own("1"), own("3\n"), own("4"), None]);
    assert_eq!(
        read(parse_words_of_pads),
        [own("2"), own("3\n"), None, None]
    );
}

#[test]
fn only_values_of_words_for_the_user_have_escapes() {
    let text =
        "\"a\\new\" \"\\\"one\\\"\\ntwo \\\\ C:\\x\\\\\" [$WIN32]\n\"b\" \"three\nП\"\"c\"\"\"";
    let units = [0xfeff].into_iter().chain(text.encode_utf16());
    let data: Vec<_> = units.flat_map(u16::to_le_bytes).collect();
    let expected = [
        ("a\\new", "\"one\"\ntwo \\ C:\\x\\"),
        ("b", "three\nП"),
        ("c", ""),
    ];
    for data in [data, text.into()] {
        let document = parse_words(&data).unwrap();
        assert_eq!(texts(&document), expected);
        assert_eq!(document.warnings, [""; 0]);
    }
    // In every other file `\"` ends the word.
    assert_eq!(
        texts(&parse(br#"a "b\" c d"#).unwrap()),
        [("a", r"b\"), ("c", "d")]
    );
}

#[test]
fn errors_name_the_line() {
    for (data, line, reason) in [
        ("a b\n\"c", 2, "quote"),
        ("a\n{\nb c", 1, "not closed"),
        ("a b\n}", 2, "extra"),
        ("a b\n\nc", 3, "without a value"),
        ("a {\nb }", 2, "without a value"),
        ("\n{", 2, "without a name"),
    ] {
        let error = parse(data.as_bytes()).unwrap_err();
        assert!(error.starts_with(&format!("line {line}: ")), "{error}");
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn nesting_has_a_limit() {
    let nested = |depth: usize| "a{".repeat(depth) + &"}".repeat(depth);
    assert!(parse(nested(64).as_bytes()).is_ok());
    assert!(parse(nested(65).as_bytes()).unwrap_err().contains("deeper"));
    assert!(parse("a{".repeat(500_000).as_bytes()).is_err());
}

#[test]
fn odd_bytes_are_accepted() {
    assert_eq!(
        texts(&parse(b"\xef\xbb\xbfa b").unwrap()),
        [("a", "b")],
        "byte order mark"
    );
    let document = parse(b"a \xff").unwrap();
    assert_eq!(texts(&document), [("a", "\u{fffd}")]);
    assert_eq!(document.warnings.len(), 1);
    assert!(parse(b"").unwrap().pairs.is_empty());
    assert_eq!(
        texts(&parse(b"a b\0\nc\0d\0").unwrap()),
        [("a", "b"), ("c", "d")]
    );
}

#[test]
fn what_is_written_is_read_again() {
    let pairs = vec![
        Pair::text("folder", r"C:\Games\Half-Life 2 // {x}"),
        Pair::text("", ""),
        Pair::block(
            "keys",
            vec![Pair::text("+forward", "W"), Pair::block("[$X]", vec![])],
        ),
        Pair::text("+forward", "Up"),
    ];
    let same = |a: &[Pair], b: &[Pair]| write(a) == write(b) && a.len() == b.len();
    let read = parse(write(&pairs).as_bytes()).unwrap();
    assert!(read.warnings.is_empty() && same(&read.pairs, &pairs));
    assert_eq!(
        find_text(&read.pairs, "folder"),
        find_text(&pairs, "folder")
    );
    let quoted = write(&[Pair::text("a", "say \"no\"")]);
    assert_eq!(
        texts(&parse(quoted.as_bytes()).unwrap()),
        [("a", "say 'no'")]
    );
}

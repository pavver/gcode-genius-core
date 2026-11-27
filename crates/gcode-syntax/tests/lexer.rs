use gcode_db::Database;
use gcode_syntax::{
    Flags, Options, Rules, TokenChunk, TokenKind, lex_line, line_ranges, split_chunks,
};

fn rules(id: &str, options: &[&str]) -> Rules {
    let db = Database::embedded().unwrap();
    Rules::new(
        &db.resolve(id).unwrap(),
        &Options::new(options.iter().copied()),
    )
}

/// Tokens as short strings: `G1`, `X=10.5`, `;comment`, `?é`.
fn lex(rules: &Rules, line: &str) -> Vec<String> {
    let (mut tokens, mut values) = (Vec::new(), Vec::new());
    lex_line(rules, line, &mut tokens, &mut values);
    let mut values = values.into_iter();
    tokens
        .iter()
        .map(|t| {
            let text = t.text(line);
            let value = t.has_value().then(|| values.next()).flatten();
            match (t.kind, value) {
                (TokenKind::Word | TokenKind::LineNumber, Some(v)) => {
                    let prefix = if t.kind == TokenKind::LineNumber {
                        "N#"
                    } else {
                        ""
                    };
                    format!("{prefix}{}={v}", char::from(t.letter))
                }
                (TokenKind::Word, None) => format!("{}:{text}", char::from(t.letter)),
                (TokenKind::Number, Some(v)) => format!("num={v}"),
                (TokenKind::Comment, _) => format!("comment:{text}"),
                (TokenKind::Unknown, _) => format!("?{text}"),
                (kind, _) => format!("{kind:?}:{text}"),
            }
        })
        .collect()
}

#[test]
fn marlin_words_comments_and_checksum() {
    let r = rules("marlin", &["GCODE_CASE_INSENSITIVE"]);
    assert_eq!(
        lex(&r, "N10 G1 X10.5 Y-.25 E0.0234 F1800 ; perimeter"),
        [
            "N#N=10",
            "G=1",
            "X=10.5",
            "Y=-0.25",
            "E=0.0234",
            "F=1800",
            "comment:; perimeter"
        ]
    );
    assert_eq!(
        lex(&r, "N3 g1 x 10*57"),
        ["N#N=3", "G=1", "X=10", "Checksum:*57"]
    );
    // A comma ends a Marlin number; 'E' never forms an exponent.
    assert_eq!(
        lex(&r, "G1 X10,5 X1E5"),
        ["G=1", "X=10", "?,", "num=5", "X=1", "E=5"]
    );
    // Parentheses are comments only with PAREN_COMMENTS.
    assert_eq!(lex(&r, "G28 (home)")[1], "?(");
    let paren = rules("marlin", &["PAREN_COMMENTS"]);
    assert_eq!(
        lex(&paren, "G28 (home) X"),
        ["G=28", "comment:(home)", "X:X"]
    );
}

#[test]
fn marlin_case_and_text_arguments() {
    let strict = rules("marlin", &[]);
    let tokens = lex(&strict, "g1 X1");
    assert_eq!(tokens, ["?g", "num=1", "X=1"]);
    let r = rules("marlin", &["GCODE_CASE_INSENSITIVE"]);
    assert_eq!(
        lex(&r, "M117 Layer 2 of 10 ; c"),
        ["M=117", "Text:Layer 2 of 10", "comment:; c"]
    );
    assert_eq!(
        lex(&r, "N5 M117 Hi*33"),
        ["N#N=5", "M=117", "Text:Hi", "Checksum:*33"]
    );
    assert_eq!(lex(&r, "M23 file.gco"), ["M=23", "Text:file.gco"]);
}

#[test]
fn reprapfirmware_strings_expressions_meta() {
    let r = rules("reprapfirmware", &[]);
    assert_eq!(lex(&r, "M98 P\"homeall.g\""), ["M=98", "P:P\"homeall.g\""]);
    assert_eq!(
        lex(&r, "G1 X{move.axes[0].max - 5} F3000"),
        ["G=1", "X:X{move.axes[0].max - 5}", "F=3000"]
    );
    // E directly after a digit is an exponent.
    assert_eq!(lex(&r, "G1 X10E2"), ["G=1", "X=1000"]);
    assert_eq!(
        lex(&r, "while iterations < 3 ; loop"),
        [
            "Keyword:while",
            "Expression:iterations < 3",
            "comment:; loop"
        ]
    );
    // 'a is a lowercase axis letter.
    assert_eq!(lex(&r, "M584 'a1.2"), ["M=584", "a=1.2"]);
    // Whitespace inside a word is forbidden.
    assert_eq!(lex(&r, "G1 X 10"), ["G=1", "X:X", "num=10"]);
}

#[test]
fn klipper_extended_commands() {
    let r = rules("klipper", &[]);
    assert_eq!(
        lex(&r, "SET_FAN_SPEED FAN=part SPEED=0.5 # note"),
        [
            "ExtendedCommand:SET_FAN_SPEED",
            "ExtendedArgument:FAN=part",
            "ExtendedArgument:SPEED=0.5",
            "comment:# note"
        ]
    );
    assert_eq!(
        lex(&r, "RESPOND MSG=\"a b\""),
        ["ExtendedCommand:RESPOND", "Text:MSG=\"a b\""]
    );
    assert_eq!(
        lex(&r, "G1 X1e2 ; # is no comment here"),
        ["G=1", "X=100", "comment:; # is no comment here"]
    );
}

#[test]
fn linuxcnc_whitespace_variables_and_ocodes() {
    let r = rules("linuxcnc", &[]);
    // Whitespace inside numbers is removed.
    assert_eq!(
        lex(&r, "G0 X1 0 (msg) Y#1"),
        ["G=0", "X=10", "comment:(msg)", "Y:Y#1"]
    );
    assert_eq!(
        lex(&r, "o100 while [#1 LT 3]"),
        ["O=100", "Keyword:while", "Expression:[#1 LT 3]"]
    );
    assert_eq!(lex(&r, "o<probe> sub"), ["O:o<probe>", "Keyword:sub"]);
    assert_eq!(
        lex(&r, "#<depth> = 2.5"),
        ["Variable:#<depth>", "Operator:=", "num=2.5"]
    );
    assert_eq!(lex(&r, "/G1 X1"), ["BlockDelete:/", "G=1", "X=1"]);
}

#[test]
fn grbl_rejects_percent_and_keeps_system_lines() {
    let r = rules("grbl", &[]);
    assert_eq!(lex(&r, "%"), ["?%"]);
    assert_eq!(lex(&r, "$J=G91 X10 F100"), ["System:$J=G91 X10 F100"]);
    // Line numbers anywhere in the line.
    assert_eq!(lex(&r, "G1 N5 X1"), ["G=1", "N#N=5", "X=1"]);
}

#[test]
fn numbers() {
    let r = rules("marlin", &[]);
    let values = |line: &str| {
        let (mut t, mut v) = (Vec::new(), Vec::new());
        lex_line(&r, line, &mut t, &mut v);
        (t, v)
    };
    let (_, v) = values("X0.1 X123456789.123456789 X-0 X.5 X5.");
    assert_eq!(v, [0.1, 123_456_789.123_456_79, -0.0, 0.5, 5.0]);
    let (t, v) = values("X. X");
    assert!(t[0].flags.contains(Flags::NO_DIGITS));
    assert_eq!(v, [0.0]);
    assert!(!t[1].has_value());
}

#[test]
fn chunks_keep_lines_and_tokens() {
    let r = rules("marlin", &[]);
    let text = "G1 X1\r\n; c\n\nG1 X2\n";
    let ranges: Vec<_> = line_ranges(text, true).map(|l| &text[l]).collect();
    assert_eq!(ranges, ["G1 X1", "; c", "", "G1 X2", ""]);
    assert_eq!(line_ranges(text, false).count(), 4);

    let chunk = TokenChunk::lex(&r, text, true);
    assert_eq!(chunk.line_count(), 5);
    assert_eq!(chunk.line(3).values, [1.0, 2.0]);
    assert_eq!(&text[chunk.line_range(text, 0)], "G1 X1");
    assert_eq!(&text[chunk.line_range(text, 3)], "G1 X2");

    let pieces = split_chunks(text, 4);
    assert_eq!(
        pieces.iter().map(|p| &text[p.clone()]).collect::<String>(),
        text
    );
    assert!(
        pieces
            .iter()
            .take(pieces.len() - 1)
            .all(|p| text[p.clone()].ends_with('\n'))
    );
}

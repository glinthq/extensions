use super::*;
use serde_json::json;

fn document(text: &str, selections: &[(u64, u64)]) -> Document {
    Document {
        path: "Untitled".into(),
        language: "plaintext".into(),
        text: text.into(),
        selections: selections.into(),
    }
}

fn run(command: &str, input: &str) -> String {
    transform(&format!("dev-toolbox.{command}"), input).unwrap()
}

fn fails(command: &str, input: &str, reason: &str) {
    let error = transform(&format!("dev-toolbox.{command}"), input)
        .unwrap_err()
        .error
        .to_string();
    assert!(error.contains(reason), "{command} returned {error:?}");
}

#[test]
fn manifest_matches_commands() {
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../glint-extension.json")).unwrap();
    assert_eq!(manifest["id"], "dev-toolbox");
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(manifest["code"]["api"], "0.1");
    assert!(manifest.get("permissions").is_none());
    assert!(manifest.get("downloads").is_none());
    let commands = manifest["contributes"]["commands"].as_array().unwrap();
    let mut ids = std::collections::BTreeSet::new();
    for command in commands {
        let id = command["id"].as_str().unwrap();
        assert!(id.starts_with("dev-toolbox.") && ids.insert(id));
        assert!(!command["title"].as_str().unwrap().is_empty());
        assert!(!command["l10n"]["ru"]["title"].as_str().unwrap().is_empty());
        let sample = if id.ends_with("decodeBase64") {
            "YQ=="
        } else if id.contains("tomlTo") {
            "key = 1"
        } else {
            r#"{"key":1}"#
        };
        transform(id, sample).unwrap();
    }
    assert_eq!(ids.len(), 13);
    assert!(transform("unknown", "value").is_err());
}

#[test]
fn selections_are_atomic() {
    let doc = document("α hi / 🦀 !", &[(5, 3), (6, 6), (8, 12)]);
    let batch = edits("dev-toolbox.encodeBase64", &doc).unwrap();
    let actual: Vec<_> = batch
        .iter()
        .map(|e| (e.start, e.end, e.text.as_str()))
        .collect();
    assert_eq!(actual, [(3, 5, "aGk="), (8, 12, "8J+mgA==")]);
    let bad = document("YQ== ##", &[(0, 4), (5, 7)]);
    let error = edits("dev-toolbox.decodeBase64", &bad)
        .unwrap_err()
        .to_string();
    assert!(error.contains("2") && error.contains("Base64"), "{error}");
    assert!(edits("dev-toolbox.stripAnsi", &doc).unwrap().is_empty());
}

#[test]
fn invalid_ranges_and_empty_selections() {
    for ranges in [
        &[][..],
        &[(2, 2)],
        &[(1, 2)],
        &[(0, u64::MAX)],
        &[(0, 3), (2, 4)],
    ] {
        assert!(edits("dev-toolbox.encodeUrl", &document("é up", ranges)).is_err());
    }
}

#[test]
fn json_layout() {
    let compact =
        r#"{"z":[1.200e+05,{},[]],"a":"a, : \" \\ \u0062 { }","z":12345678901234567890123}"#;
    let pretty = r#"{
  "z": [
    1.200e+05,
    {},
    []
  ],
  "a": "a, : \" \\ \u0062 { }",
  "z": 12345678901234567890123
}"#;
    assert_eq!(run("formatJson", compact), pretty);
    assert_eq!(run("minifyJson", pretty), compact);
    assert_eq!(run("formatJson", " [ {  }, [  ] ] "), "[\n  {},\n  []\n]");
    assert_eq!(run("minifyJson", "  true \n"), "true");
}

#[test]
fn invalid_json() {
    for command in ["formatJson", "minifyJson", "jsonToYaml", "jsonToToml"] {
        for input in ["", "{", "[1,]", "true false", r#"{"a":"\q"}"#, "/*c*/{}"] {
            fails(command, input, "JSON");
        }
    }
}

#[test]
fn six_conversions() {
    let json = r#"{"z":"true","items":[1,2],"nested":{"ok":true,"label":"é","rate":1.25}}"#;
    let yaml = "z: 'true'\nitems: [1, 2]\nnested:\n  ok: true\n  label: é\n  rate: 1.25";
    let toml = "z = 'true'\nitems = [1, 2]\n[nested]\nok = true\nlabel = 'é'\nrate = 1.25";
    let expected: serde_json::Value = serde_json::from_str(json).unwrap();
    for text in [run("yamlToJson", yaml), run("tomlToJson", toml)] {
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap(),
            expected
        );
    }
    for text in [run("jsonToYaml", json), run("tomlToYaml", toml)] {
        assert_eq!(
            yaml_serde::from_str::<serde_json::Value>(&text).unwrap(),
            expected
        );
    }
    for text in [run("jsonToToml", json), run("yamlToToml", yaml)] {
        assert_eq!(
            toml::from_str::<serde_json::Value>(&text).unwrap(),
            expected
        );
    }
    let dated = run("tomlToJson", "when = 2020-12-19\n");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&dated).unwrap(),
        json!({"when": "2020-12-19"})
    );
    assert_eq!(run("yamlToJson", "null"), "null");
    assert_eq!(run("jsonToYaml", r#""a\nb\n""#).lines().next(), Some("|"));
    assert_eq!(
        run("yamlToJson", &run("jsonToYaml", r#""a\nb\n""#)),
        r#""a\nb\n""#
    );
}

#[test]
fn unsupported_data() {
    fails("jsonToToml", "[]", "TOML");
    fails("jsonToToml", r#"{"x":{"missing":null}}"#, "null");
    fails("yamlToToml", "x: [null]", "null");
    fails("yamlToJson", "true: value", "key");
    fails("yamlToJson", "x: .nan", "finite");
    fails("tomlToJson", "x = -inf", "finite");
    fails("yamlToToml", "x: !custom text", "tag");
    fails("jsonToYaml", r#"{"a":1,"a":2}"#, "JSON");
    fails("jsonToToml", r#"{"x":18446744073709551615}"#, "TOML");
    fails("jsonToYaml", r#"{"x":18446744073709551616}"#, "integer");
}

#[test]
fn invalid_documents() {
    for command in ["tomlToJson", "tomlToYaml"] {
        fails(command, "x = [", "TOML");
        fails(command, "x = 1\nx = 2", "TOML");
    }
    for command in ["yamlToJson", "yamlToToml"] {
        for input in ["x: [", "x: 1\nx: 2", "a: 1\n---\nb: 2"] {
            fails(command, input, "YAML");
        }
    }
}

#[test]
fn codecs() {
    assert_eq!(run("encodeBase64", "🦀"), "8J+mgA==");
    assert_eq!(run("decodeBase64", "8J+m\ngA==\r\n"), "🦀");
    assert_eq!(
        run("encodeUrl", "é x+/%?&~_-."),
        "%C3%A9%20x%2B%2F%25%3F%26~_-."
    );
    assert_eq!(run("decodeUrl", "%c3%a9+x%2b%20"), "é+x+ ");
}

#[test]
fn invalid_encodings() {
    for input in ["abc#", "Zg=", "Zh==", "==="] {
        fails("decodeBase64", input, "Base64");
    }
    for input in ["%", "x%5", "%0g", "%%2a", "%é"] {
        fails("decodeUrl", input, "%");
    }
    fails("decodeBase64", "/w==", "UTF-8");
    fails("decodeUrl", "%ff", "UTF-8");
}

#[test]
fn random_round_trips() {
    let mut seed = 238_005_u32;
    for n in 1..100 {
        let text: String = (0..n)
            .filter_map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                char::from_u32(seed % 0x110000)
            })
            .collect();
        assert_eq!(run("decodeBase64", &run("encodeBase64", &text)), text);
        assert_eq!(run("decodeUrl", &run("encodeUrl", &text)), text);
    }
}

#[test]
fn log_controls() {
    let log =
        "\x1b[31;1mé\x1b[0m\t\x1b[2Kok\r\n\x1b]8;;https://example.org\x1b\\link\x1b]8;;\x07\n";
    assert_eq!(run("stripAnsi", log), "é\tok\r\nlink\n");
    assert_eq!(run("stripAnsi", "\u{9b}34mblue\u{9b}m\x1b[?25h"), "blue");
    assert_eq!(run("stripAnsi", "\\x1b[31m remains"), "\\x1b[31m remains");
}

#[test]
fn a_broken_log_control_does_not_stop_the_rest() {
    // Cut short by the end of the text, a line end or another control.
    assert_eq!(
        run("stripAnsi", "\x1b[32mok\x1b[0m\ncut \x1b[3"),
        "ok\ncut "
    );
    assert_eq!(
        run("stripAnsi", "a\x1b[31;\nb\x1b\x1b[1mc\x1b(\td\x1b"),
        "a\nbc\td"
    );
    // Not certainly a control: nothing of the text is lost.
    for text in [
        "keep\x1b]0;unfinished\nnext",
        "keep\x1bP1;unfinished",
        "\x1b[31é",
        "\x1bé",
        // Quotes, a letter and a dash of UTF-8 read as Latin-1.
        "\u{e2}\u{80}\u{9d} KEEP \u{e2}\u{80}\u{9c}\u{d0}\u{9b}\u{d0}\u{be} \u{d0}\u{9b} a",
        "a\u{85}b",
    ] {
        assert_eq!(run("stripAnsi", text), text);
    }
    assert_eq!(run("stripAnsi", "\x1b]0;a\nb\x1b[1m c"), "\x1b]0;a\nb c");
}

fn selected(command: &str, text: &str, part: &str) -> String {
    let start = text.find(part).unwrap();
    let doc = document(text, &[(start as u64, (start + part.len()) as u64)]);
    let mut result = text.to_string();
    for edit in edits(&format!("dev-toolbox.{command}"), &doc).unwrap() {
        result.replace_range(edit.start as usize..edit.end as usize, &edit.text);
    }
    result
}

#[test]
fn neighboring_lines_stay_on_their_own() {
    for (command, body, result) in [
        ("formatJson", "[1]", "[\n  1\n]"),
        ("minifyJson", "[ 1 ]", "[1]"),
        ("jsonToYaml", r#"{"a":1}"#, "a: 1"),
        ("jsonToToml", r#"{"a":1}"#, "a = 1"),
        ("yamlToJson", "[]", "[]"),
        ("tomlToYaml", "a = 1", "a: 1"),
        ("decodeBase64", "YQ==", "a"),
    ] {
        let text = format!("before\n{body}\n  after\n");
        let wanted = format!("before\n{result}\n  after\n");
        for part in [
            body.to_string(),
            format!("{body}\n"),
            format!("{body}\n  "),
            format!("\n{body}"),
            format!("\n{body}\n"),
        ] {
            assert_eq!(
                selected(command, &text, &part),
                wanted,
                "{command} {part:?}"
            );
        }
    }
    // A whole file keeps its last line end, and YAML and TOML have one.
    assert_eq!(selected("minifyJson", "[ 1 ]\n\n", "[ 1 ]\n\n"), "[1]\n");
    assert_eq!(selected("minifyJson", "[ 1 ]", "[ 1 ]"), "[1]");
    assert_eq!(selected("jsonToYaml", "[1]", "[1]"), "- 1\n");
    // The text of a last block stays what it was.
    let yaml = selected("jsonToYaml", "[\"a\\n\\n\"]\nnext", "[\"a\\n\\n\"]\n");
    assert_eq!(yaml, "- |+\n  a\n\nnext");
    // These work on every selected byte.
    assert_eq!(selected("encodeBase64", "a\nb", "a\n"), "YQo=b");
    assert_eq!(selected("encodeUrl", "a\nb", "a\n"), "a%0Ab");
}

#[test]
fn errors_name_the_line_of_the_document() {
    let error = |command: &str, body: &str| {
        let text = format!("é1\n2\n{body}\n");
        let doc = document(&text, &[(6, 6 + body.len() as u64)]);
        edits(&format!("dev-toolbox.{command}"), &doc)
            .unwrap_err()
            .to_string()
    };
    for (command, body, line, column) in [
        ("formatJson", "{\n\"é\": x}", 4, 6),
        ("jsonToYaml", "{\"a\":\n1,}", 4, 3),
        ("jsonToYaml", "[1,\n 18446744073709551616]", 4, 2),
        ("jsonToYaml", "[\"é\", 1e-999]", 3, 7),
        ("jsonToToml", "{\"é\": {\"b\": [1,\n null]}}", 4, 2),
        (
            "jsonToToml",
            "{\"a\": 1, \"b\": 18446744073709551615}",
            3,
            15,
        ),
        ("yamlToJson", "a: é\né: b: c", 4, 5),
        ("yamlToJson", "é: 1\nb: 2\né: 3", 5, 1),
        ("yamlToJson", "a:\n  é: 1\n  b: 2\n  b: 3", 6, 3),
        ("yamlToJson", "a: é\nb: *c", 4, 4),
        ("yamlToJson", "a: é\nb: !c d", 4, 4),
        ("yamlToJson", "é: 1\nb: !!bool d", 4, 4),
        ("yamlToJson", "a: é\nb: .inf", 4, 4),
        ("yamlToJson", "é: {b: [c, d]}\n200: ok", 4, 1),
        ("yamlToJson", "a: é\n---\nb: 1", 4, 1),
        ("yamlToToml", "é: 1\nb: ~", 4, 4),
        (
            "yamlToJson",
            "- {a: 1, é: [a, a], ? [b] : a, b: {a: 1}}\n- {b: 1, a: b,\n b: 2}",
            5,
            2,
        ),
        ("tomlToJson", "a = 1\né = ,", 4, 5),
        ("tomlToJson", "'é' = [1,\n inf]", 4, 2),
        ("tomlToJson", "a = 1\nb = 9223372036854775808", 4, 5),
        ("tomlToJson", "a = 1\nb = 1e999", 4, 5),
        ("decodeBase64", "YWJj\n YW#j", 4, 4),
        ("decodeUrl", "é%20\né%zz", 4, 2),
    ] {
        let message = error(command, body);
        let place = format!("Line {line}, column {column}. ");
        assert!(message.starts_with(&place), "{command} {body:?}: {message}");
    }
    // Nothing to point at.
    for (command, body) in [
        ("jsonToToml", "[]"),
        ("decodeBase64", "YQ"),
        ("decodeBase64", "/w=="),
    ] {
        assert!(!error(command, body).starts_with("Line"));
    }
    let doc = document("[1]\n[}", &[(0, 3), (4, 6)]);
    let error = edits("dev-toolbox.formatJson", &doc).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Selection 2 failed. Line 2, column 2. Invalid JSON. Check syntax and duplicate keys."
    );
}

#[test]
fn yaml_strings_stay_strings_for_older_readers() {
    // What PyYAML 6 and Ruby's Psych take for a boolean, a number, a date or a merge key.
    for text in [
        "no",
        "Yes",
        "ON",
        "off",
        "y",
        "N",
        "=",
        "<<",
        "12:30:45",
        "8080:80",
        "-1:30",
        "1_000",
        "1,000",
        "+1_0.5",
        "0x1_F",
        "0b1_0",
        "0_7",
        "9e58369",
        "-e+3",
        "2026-12-31",
        "2026-1-2 03:04:05 +05:00",
        "2026-12-31T00:00:00Z",
    ] {
        let json = format!(r#"{{"{text}":["{text}"]}}"#);
        let yaml = format!("'{text}':\n- '{text}'\n");
        assert_eq!(run("jsonToYaml", &json), yaml);
        let back: serde_json::Value = serde_json::from_str(&run("yamlToJson", &yaml)).unwrap();
        assert_eq!(back, json!({ text: [text] }));
    }
    assert_eq!(run("tomlToYaml", "a = 2026-12-31"), "a: '2026-12-31'\n");
    // A date with a colon and a space after it, and what only starts as a date.
    for (text, yaml) in [
        ("2026-12-31: ", "'2026-12-31: '\n"),
        ("2026-12-31 'new'", "2026-12-31 'new'\n"),
    ] {
        assert_eq!(run("jsonToYaml", &format!("\"{text}\"")), yaml);
    }
    // Ordinary text gets no quotes, and a character of the private area is only text.
    let plain = "- north\n- yes, sir\n- 1.2.3\n- 10.0.0.1\n- .\n- -f\n- 10-20\n- 3d\n- https://example.org:80/\n- \u{e000}\n- 'no'\n";
    let json = run("yamlToJson", plain);
    assert_eq!(run("jsonToYaml", &json), plain);
}

#[test]
fn bounds_and_diagnostics() {
    let nested = format!("{}0{}", "[".repeat(5000), "]".repeat(5000));
    fails("formatJson", &nested, "large");
    for (cmd, text) in [
        ("yamlToJson", "private-value: 1\nprivate-value: 2"),
        ("tomlToYaml", "private-value = ["),
        ("jsonToYaml", r#"{"private-value":1,"private-value":2}"#),
    ] {
        let msg = transform(&format!("dev-toolbox.{cmd}"), text)
            .unwrap_err()
            .error
            .to_string();
        assert!(!msg.contains("private-value"));
    }
}

#[test]
fn toml_fields_are_never_internal_date_markers() {
    let input = r#"[meta]
"$__toml_private_datetime" = "2020-12-19"
keep = 42
values = [0xDEAD, 0o17, 1_000, 2020-12-19]
"#;
    for cmd in ["tomlToJson", "tomlToYaml"] {
        let output = run(cmd, input);
        let value: serde_json::Value = yaml_serde::from_str(&output).unwrap();
        assert_eq!(value["meta"]["keep"], 42);
        assert_eq!(value["meta"]["$__toml_private_datetime"], "2020-12-19");
        assert_eq!(
            value["meta"]["values"],
            json!([57005, 15, 1000, "2020-12-19"])
        );
    }
    fails("tomlToJson", "x = 9223372036854775808", "TOML");
}

#[test]
fn yaml_tags_and_aliases_are_not_silently_reinterpreted() {
    for cmd in ["yamlToJson", "yamlToToml"] {
        fails(cmd, "x: !<tag:example.org,2026:custom> 42", "tag");
        fails(cmd, "x: !!binary YQ==", "tag");
        fails(cmd, "a: &v 1\nb: &v 2\nc: &w 3\nd: *v", "alias");
        fails(cmd, "template: &t hello\ncopies: [*t, *t]", "alias");
    }
    let json = run(
        "yamlToJson",
        "glob: '*.toml' # *comment\ntext: '!important'\nx: !!str 2",
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap(),
        json!({"glob":"*.toml", "text":"!important", "x":"2"})
    );
}

#[test]
fn huge_integers_never_turn_into_floats() {
    let digits = "340282366920938463463374607431768211457";
    fails("yamlToJson", &format!("id: {digits}"), "integer");
    let quoted = run("yamlToJson", &format!("id: '{digits}'\ncode: 0012"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&quoted).unwrap(),
        json!({"id": digits, "code": "0012"})
    );
}

#[test]
fn repeating_a_long_table_path_is_bounded() {
    let input = format!(r#"{{"{}":[{}{{}}]}}"#, "a".repeat(8192), "{},".repeat(2048));
    assert!(matches!(
        transform("dev-toolbox.jsonToToml", &input).map_err(|problem| problem.error),
        Err(Error::Large)
    ));
}

#[test]
fn escaped_table_headers_count_towards_the_budget() {
    let input = format!(
        r#"{{"{}":[{}{{}}]}}"#,
        r"\u0001".repeat(2048),
        "{},".repeat(1600)
    );
    assert!(matches!(
        transform("dev-toolbox.jsonToToml", &input).map_err(|problem| problem.error),
        Err(Error::Large)
    ));
}

#[test]
fn yaml_integer_bases_preserve_types() {
    for prefix in ["0x", "-0o", "+0b"] {
        let number = format!("{prefix}1{}", "0".repeat(130));
        fails("yamlToJson", &format!("id: {number}"), "integer");
        fails("yamlToToml", &format!("{number}: value"), "integer");
        let text = run("yamlToJson", &format!("id: !!str {number}"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap()["id"],
            number
        );
    }
    let text = run(
        "yamlToJson",
        "[0xFF, -0o20, +0b11, -0x8000000000000000, 0x12y]",
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text).unwrap(),
        json!([255, -16, 3, i64::MIN, "0x12y"])
    );
}

#[test]
fn extreme_exponents_are_not_reinterpreted() {
    fails("yamlToJson", "x: 1e999", "range");
    fails("jsonToYaml", "[1e-999]", "range");
    fails("tomlToJson", "v = -1.0e-999", "range");
    assert_eq!(run("yamlToJson", "0e-999"), "0.0");
}

#[test]
fn explicit_yaml_types_keep_the_same_guards() {
    fails("yamlToJson", "x: !!float 1e-999", "range");
    fails("yamlToJson", "x: !list [1,2]", "tag");
    fails("yamlToToml", "x: !obj {id: sample}", "tag");
    assert_eq!(run("yamlToJson", "!!str 1e-999"), r#""1e-999""#);
}

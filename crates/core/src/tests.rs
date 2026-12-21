use crate::*;

fn ctx() -> Context {
    let date = Date::new(2026, 12, 21).unwrap();
    Context {
        now: DateTime::new(date, 9, 5, 30).unwrap(),
        clipboard: Some("CLIP".to_owned()),
    }
}

fn vals(pairs: &[(&str, Value)]) -> Values {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

fn text(s: &str) -> Value {
    Value::Text(s.to_owned())
}

fn render_with(src: &str, values: &Values) -> Rendered {
    parse(src).unwrap().render(values, &ctx())
}

fn render(src: &str, pairs: &[(&str, Value)]) -> String {
    render_with(src, &vals(pairs)).text
}

fn err(src: &str) -> ParseError {
    parse(src).unwrap_err()
}

fn kind(src: &str) -> ParseErrorKind {
    err(src).kind
}

fn names(src: &str) -> Vec<String> {
    parse(src)
        .unwrap()
        .fields()
        .iter()
        .map(|f| f.name.clone())
        .collect()
}

// --- plain text and escapes ------------------------------------------------------------------

#[test]
fn plain_text_round_trips() {
    for src in [
        "",
        "hello",
        "line 1\nline 2\r\n",
        "æøå 😀 日本語",
        "{ single } braces }} and {",
        "{ {not a tag} }",
        r"C:\Users\x\",
    ] {
        let t = parse(src).unwrap();
        assert!(!t.needs_form(), "{src}");
        assert_eq!(t.render(&Values::new(), &ctx()).text, src);
    }
}

#[test]
fn escaped_open_is_literal() {
    assert_eq!(render(r"\{{name}}", &[]), "{{name}}");
    assert_eq!(render(r"a \{{ b", &[]), "a {{ b");
    assert!(!parse(r"\{{name}}").unwrap().needs_form());
}

#[test]
fn escaped_backslash_before_tag() {
    assert_eq!(render(r"\\{{x}}", &[("x", text("v"))]), r"\v");
    assert_eq!(render(r"\\\{{x}}", &[]), r"\{{x}}");
    assert_eq!(render(r"\\\\{{x}}", &[("x", text("v"))]), r"\\v");
}

#[test]
fn backslashes_elsewhere_are_literal() {
    assert_eq!(render(r"a\b \\ {{x}}\", &[("x", text("v"))]), r"a\b \\ v\");
}

#[test]
fn triple_braces_are_an_error() {
    assert!(matches!(kind("{{{x}}}"), ParseErrorKind::InvalidName(_)));
    assert_eq!(render(r"\{{{{x}}", &[("x", text("v"))]), "{{v");
}

// --- fields --------------------------------------------------------------------------------

#[test]
fn simple_field() {
    let t = parse("Hi {{name}}!").unwrap();
    assert!(t.needs_form());
    assert_eq!(
        t.fields(),
        &[Field {
            name: "name".into(),
            label: None,
            kind: FieldKind::Text { default: None },
        }]
    );
    assert_eq!(render("Hi {{name}}!", &[("name", text("Bob"))]), "Hi Bob!");
}

#[test]
fn missing_value_renders_empty() {
    assert_eq!(render("Hi {{name}}!", &[]), "Hi !");
}

#[test]
fn whitespace_inside_tags() {
    assert_eq!(render("{{ name }}", &[("name", text("x"))]), "x");
    assert_eq!(render("{{\tname:text \t default=\"d\"  }}", &[]), "d");
}

#[test]
fn unicode_names_and_values() {
    let src = "Hej {{navn}}, købt {{købsdato:date format=\"%d.%m\"}} 😀";
    assert_eq!(names(src), ["navn", "købsdato"]);
    let date = Date::new(2026, 5, 17).unwrap();
    assert_eq!(
        render(
            src,
            &[("navn", text("Søren")), ("købsdato", Value::Date(date))]
        ),
        "Hej Søren, købt 17.05 😀"
    );
}

#[test]
fn name_characters() {
    assert_eq!(names("{{_a}} {{a-b_c9}}"), ["_a", "a-b_c9"]);
    assert_eq!(kind("{{1a}}"), ParseErrorKind::InvalidName("1a".into()));
    assert_eq!(kind("{{-a}}"), ParseErrorKind::InvalidName("-a".into()));
    assert_eq!(
        kind("{{na!me}}"),
        ParseErrorKind::InvalidName("na!me".into())
    );
}

#[test]
fn repeated_fields_are_filled_once() {
    let src = "{{b}} {{a}} {{b}} {{a}}";
    assert_eq!(names(src), ["b", "a"]);
    assert_eq!(
        render(src, &[("a", text("1")), ("b", text("2"))]),
        "2 1 2 1"
    );
}

#[test]
fn repeated_field_inherits_default() {
    assert_eq!(render("{{x default=d}} {{x}}", &[]), "d d");
}

#[test]
fn label() {
    let t = parse(r#"{{name label="Customer name"}} {{other}}"#).unwrap();
    assert_eq!(t.fields()[0].label(), "Customer name");
    assert_eq!(t.fields()[1].label(), "other");
}

#[test]
fn text_and_multiline_defaults() {
    assert_eq!(render(r#"{{name:text default="Bob"}}"#, &[]), "Bob");
    assert_eq!(
        render(r#"{{name:text default="Bob"}}"#, &[("name", text("Al"))]),
        "Al"
    );
    let t = parse(r#"{{notes:multiline default="a\nb"}}"#).unwrap();
    assert_eq!(
        t.fields()[0].kind,
        FieldKind::Multiline {
            default: Some("a\nb".into())
        }
    );
    assert_eq!(
        render("{{notes:multiline}}", &[("notes", text("l1\nl2"))]),
        "l1\nl2"
    );
}

#[test]
fn quoted_values() {
    assert_eq!(render(r#"{{x default="say \"hi\""}}"#, &[]), r#"say "hi""#);
    assert_eq!(render(r#"{{x default="a\\b"}}"#, &[]), r"a\b");
    assert_eq!(render(r#"{{x default="a\tb"}}"#, &[]), r"a\tb");
    assert_eq!(render(r#"{{x default="}} {{y}}"}}"#, &[]), "}} {{y}}");
    assert_eq!(render(r#"{{x default=""}}"#, &[]), "");
    assert_eq!(render(r#"{{x default="æ 😀"}}"#, &[]), "æ 😀");
}

#[test]
fn bare_values() {
    assert_eq!(render("{{@date format=%H:%M}}", &[]), "09:05");
    assert_eq!(render("{{x default=Bob}}", &[]), "Bob");
}

// --- select and multi ------------------------------------------------------------------------

#[test]
fn select() {
    let src = r#"{{tone:select options="Formal | Casual, friendly" default="Casual, friendly"}}"#;
    let t = parse(src).unwrap();
    assert_eq!(
        t.fields()[0].kind,
        FieldKind::Select {
            options: vec!["Formal".into(), "Casual, friendly".into()],
            default: Some(1),
        }
    );
    assert_eq!(render(src, &[]), "Casual, friendly");
    assert_eq!(render(src, &[("tone", Value::Choice(0))]), "Formal");
    assert_eq!(render(src, &[("tone", text("Custom"))]), "Custom");
}

#[test]
fn select_without_default_or_valid_choice() {
    let src = r#"{{tone:select options="A|B"}}"#;
    assert_eq!(render(src, &[]), "");
    assert_eq!(render(src, &[("tone", Value::Choice(9))]), "");
}

#[test]
fn escaped_pipe_in_options() {
    let t = parse(r#"{{x:select options="a\|b|c"}}"#).unwrap();
    assert_eq!(
        t.fields()[0].kind,
        FieldKind::Select {
            options: vec!["a|b".into(), "c".into()],
            default: None,
        }
    );
}

#[test]
fn multi() {
    let src = r#"{{tags:multi options="A|B|C" default="C|A"}}"#;
    assert_eq!(render(src, &[]), "C, A");
    assert_eq!(render(src, &[("tags", Value::Choices(vec![1, 2]))]), "B, C");
    assert_eq!(render(src, &[("tags", Value::Choices(vec![]))]), "");
    assert_eq!(render(src, &[("tags", Value::Choice(1))]), "B");
    assert_eq!(render(src, &[("tags", Value::Choices(vec![0, 7]))]), "A");
}

#[test]
fn multi_separator() {
    let src = r#"{{tags:multi options="A|B" separator=" / "}}"#;
    assert_eq!(
        render(src, &[("tags", Value::Choices(vec![0, 1]))]),
        "A / B"
    );
    let src = r#"{{tags:multi options="A|B" separator="\n"}}"#;
    assert_eq!(render(src, &[("tags", Value::Choices(vec![0, 1]))]), "A\nB");
}

// --- dates -----------------------------------------------------------------------------------

#[test]
fn date_field() {
    let d = Date::new(2027, 1, 2).unwrap();
    assert_eq!(
        render("{{when:date}}", &[("when", Value::Date(d))]),
        "2027-01-02"
    );
    assert_eq!(
        render(
            r#"{{when:date format="%A %e %B"}}"#,
            &[("when", Value::Date(d))]
        ),
        "Saturday  2 January"
    );
}

#[test]
fn empty_date_field_is_today_at_midnight() {
    assert_eq!(
        render("{{when:date format=%Y-%m-%d_%H}}", &[]),
        "2026-12-21_00"
    );
}

#[test]
fn repeated_date_field_can_override_format() {
    let src = r#"Due {{d:date format="%d/%m"}} ({{d format="%A"}}), {{d}}"#;
    let d = Date::new(2026, 12, 24).unwrap();
    assert_eq!(names(src), ["d"]);
    assert_eq!(
        render(src, &[("d", Value::Date(d))]),
        "Due 24/12 (Thursday), 24/12"
    );
}

#[test]
fn builtins() {
    assert_eq!(render("{{@date}}", &[]), "2026-12-21");
    assert_eq!(render("{{@time}}", &[]), "09:05");
    assert_eq!(
        render(r#"{{@date format="%d/%m/%Y %I:%M:%S %p"}}"#, &[]),
        "21/12/2026 09:05:30 AM"
    );
    assert_eq!(render(r#"{{@time format="%H.%M"}}"#, &[]), "09.05");
    assert_eq!(render("[{{@clipboard}}]", &[]), "[CLIP]");
    assert!(
        !parse("{{@date}} {{@clipboard}} {{@cursor}}")
            .unwrap()
            .needs_form()
    );
}

#[test]
fn clipboard_without_text() {
    let t = parse("[{{@clipboard}}]").unwrap();
    let ctx = Context {
        clipboard: None,
        ..ctx()
    };
    assert_eq!(t.render(&Values::new(), &ctx).text, "[]");
}

// --- cursor --------------------------------------------------------------------------------

#[test]
fn cursor_offset_is_in_bytes() {
    let r = render_with("æ {{x}}{{@cursor}} end", &vals(&[("x", text("😀"))]));
    assert_eq!(r.text, "æ 😀 end");
    assert_eq!(r.cursor, Some("æ 😀".len()));
    assert_eq!(&r.text[r.cursor.unwrap()..], " end");
}

#[test]
fn cursor_at_edges_and_absent() {
    assert_eq!(
        render_with("{{@cursor}}abc", &Values::new()).cursor,
        Some(0)
    );
    assert_eq!(
        render_with("abc{{@cursor}}", &Values::new()).cursor,
        Some(3)
    );
    assert_eq!(render_with("abc", &Values::new()).cursor, None);
}

// --- errors --------------------------------------------------------------------------------

#[test]
fn unclosed_tag() {
    assert_eq!(
        err("Hi {{name"),
        ParseError::new(ParseErrorKind::UnclosedTag, 3..5)
    );
    assert_eq!(
        err("{{"),
        ParseError::new(ParseErrorKind::UnclosedTag, 0..2)
    );
    assert_eq!(err("{{name\n}}").kind, ParseErrorKind::UnclosedTag);
    assert_eq!(
        err("{{name default=a\r\n}}").kind,
        ParseErrorKind::UnclosedTag
    );
    assert_eq!(err("{{name:").kind, ParseErrorKind::UnclosedTag);
    assert_eq!(err("{{x default=").kind, ParseErrorKind::UnclosedTag);
    assert_eq!(err("{{x default").kind, ParseErrorKind::UnclosedTag);
    assert_eq!(err("ok {{a}} then {{b").span, 14..16);
}

#[test]
fn empty_tag() {
    assert_eq!(err("{{}}"), ParseError::new(ParseErrorKind::EmptyTag, 0..4));
    assert_eq!(
        err("a{{  }}"),
        ParseError::new(ParseErrorKind::EmptyTag, 1..7)
    );
}

#[test]
fn syntax_errors() {
    assert_eq!(
        err("{{name}x"),
        ParseError::new(ParseErrorKind::Expected("a space or '}}'"), 6..7)
    );
    assert_eq!(
        err("{{name default}}").kind,
        ParseErrorKind::Expected("'=' after the attribute name")
    );
    assert_eq!(
        kind(r#"{{name"x"}}"#),
        ParseErrorKind::Expected("a space or '}}'")
    );
    assert_eq!(kind("{{:text}}"), ParseErrorKind::Expected("a field name"));
    assert_eq!(kind("{{@}}"), ParseErrorKind::Expected("a built-in name"));
    assert_eq!(kind("{{name:}}"), ParseErrorKind::Expected("a field type"));
    assert_eq!(
        kind("{{x default= y}}"),
        ParseErrorKind::Expected("a value")
    );
}

#[test]
fn unterminated_string() {
    assert_eq!(
        err(r#"{{x default="abc}}"#),
        ParseError::new(ParseErrorKind::UnterminatedString, 12..18)
    );
    assert_eq!(
        kind("{{x default=\"ab\nc\"}}"),
        ParseErrorKind::UnterminatedString
    );
    assert_eq!(
        kind(r#"{{x default="abc\"}}"#),
        ParseErrorKind::UnterminatedString
    );
}

#[test]
fn unknown_type_builtin_attribute() {
    assert_eq!(
        err("{{name:bogus}}"),
        ParseError::new(ParseErrorKind::UnknownType("bogus".into()), 7..12)
    );
    assert_eq!(
        err("{{@bogus}}"),
        ParseError::new(ParseErrorKind::UnknownBuiltin("bogus".into()), 3..8)
    );
    assert_eq!(
        err("{{name foo=1}}"),
        ParseError::new(ParseErrorKind::UnknownAttribute("foo".into()), 7..10)
    );
    assert_eq!(
        kind("{{@cursor x=1}}"),
        ParseErrorKind::UnknownAttribute("x".into())
    );
    assert_eq!(
        kind("{{@clipboard format=x}}"),
        ParseErrorKind::UnknownAttribute("format".into())
    );
    assert_eq!(
        kind("{{x:text format=%Y}}"),
        ParseErrorKind::UnknownAttribute("format".into())
    );
    assert_eq!(
        kind("{{x:date default=a}}"),
        ParseErrorKind::UnknownAttribute("default".into())
    );
    assert_eq!(
        kind(r#"{{x:select options="a" separator=","}}"#),
        ParseErrorKind::UnknownAttribute("separator".into())
    );
}

#[test]
fn duplicate_attribute() {
    assert_eq!(
        err("{{name default=a default=b}}"),
        ParseError::new(ParseErrorKind::DuplicateAttribute("default".into()), 17..24)
    );
}

#[test]
fn option_errors() {
    assert_eq!(
        err("{{x:select}}"),
        ParseError::new(ParseErrorKind::MissingAttribute("options"), 0..12)
    );
    assert_eq!(
        kind("{{x:multi}}"),
        ParseErrorKind::MissingAttribute("options")
    );
    assert_eq!(
        err(r#"{{x:select options="a||b"}}"#),
        ParseError::new(ParseErrorKind::InvalidOptions("an option is empty"), 19..25)
    );
    assert_eq!(
        kind(r#"{{x:select options=""}}"#),
        ParseErrorKind::InvalidOptions("an option is empty")
    );
    assert_eq!(
        kind(r#"{{x:select options="a| "}}"#),
        ParseErrorKind::InvalidOptions("an option is empty")
    );
    assert_eq!(
        kind(r#"{{x:select options="a|b|a"}}"#),
        ParseErrorKind::InvalidOptions("an option is repeated")
    );
    assert_eq!(
        kind(r#"{{x:select options="a|b" default="c"}}"#),
        ParseErrorKind::DefaultNotInOptions("c".into())
    );
    assert_eq!(
        kind(r#"{{x:multi options="a|b" default="a|c"}}"#),
        ParseErrorKind::DefaultNotInOptions("c".into())
    );
}

#[test]
fn invalid_date_format() {
    assert_eq!(
        err(r#"{{@date format="%Q"}}"#),
        ParseError::new(ParseErrorKind::InvalidDateFormat("%Q".into()), 15..19)
    );
    assert_eq!(
        kind("{{d:date format=%Y%}}"),
        ParseErrorKind::InvalidDateFormat("%".into())
    );
    assert_eq!(
        kind("{{d:date}} {{d format=%Q}}"),
        ParseErrorKind::InvalidDateFormat("%Q".into())
    );
}

#[test]
fn conflicting_definitions() {
    let conflict = |s| ParseErrorKind::ConflictingDefinition(s);
    assert_eq!(
        err("{{x}} {{x:text}}"),
        ParseError::new(conflict("x".into()), 6..16)
    );
    assert_eq!(kind("{{x}} {{x default=a}}"), conflict("x".into()));
    assert_eq!(kind("{{x}} {{x format=%Y}}"), conflict("x".into()));
    assert_eq!(kind("{{d:date}} {{d:date}}"), conflict("d".into()));
    assert_eq!(kind("{{d:date}} {{d label=x}}"), conflict("d".into()));
    assert_eq!(
        kind("{{d:date}} {{d format=%Y format=%m}}"),
        ParseErrorKind::DuplicateAttribute("format".into())
    );
}

#[test]
fn multiple_cursors() {
    assert_eq!(
        err("{{@cursor}} a {{@cursor}}"),
        ParseError::new(ParseErrorKind::MultipleCursors, 14..25)
    );
}

#[test]
fn first_error_wins() {
    assert_eq!(kind("{{1}} {{x"), ParseErrorKind::InvalidName("1".into()));
}

#[test]
fn line_col() {
    let src = "a\nbé {{x";
    let e = err(src);
    assert_eq!(e.line_col(src), (2, 4));
    let src = "{{}}";
    assert_eq!(err(src).line_col(src), (1, 1));
}

#[test]
fn error_display() {
    assert_eq!(
        err("Hi {{name").to_string(),
        "unclosed tag: missing '}}' on the same line (at byte 3)"
    );
    assert_eq!(
        kind("{{x}} {{x:text}}").to_string(),
        "field 'x' is already defined; repeat it as {{x}}"
    );
}

#[test]
fn from_str() {
    let t: Template = "Hi {{name}}".parse().unwrap();
    assert_eq!(t.fields().len(), 1);
}

// --- tags (chips) ----------------------------------------------------------------------------

fn tag_sources(src: &str) -> Vec<&str> {
    tags(src).into_iter().map(|t| &src[t.range]).collect()
}

#[test]
fn tags_have_ranges_and_kinds() {
    let src = "Hi {{name label=\"Name\"}}, on {{@date}} {{name}} ✓ {{@cursor}}";
    let found = tags(src);
    assert_eq!(
        tag_sources(src),
        [
            "{{name label=\"Name\"}}",
            "{{@date}}",
            "{{name}}",
            "{{@cursor}}"
        ]
    );
    assert!(
        matches!(&found[0].kind, TagKind::Field { field, first_use: true, .. } if field.label() == "Name")
    );
    assert!(matches!(found[1].kind, TagKind::Date(_)));
    // The reuse knows the field's label.
    assert!(
        matches!(&found[2].kind, TagKind::Field { field, first_use: false, .. } if field.label() == "Name")
    );
    assert_eq!(found[3].kind, TagKind::Cursor);
}

#[test]
fn tags_skip_broken_ones() {
    let src = "{{a}} {{b:nope}} {{ {{c:select}} \\{{d}} {{@cursor}} {{@cursor}} {{e}}";
    assert_eq!(tag_sources(src), ["{{a}}", "{{@cursor}}", "{{e}}"]);
    assert!(tags("no tags").is_empty());
    // A broken definition is skipped, so a later bare use defines a plain text field.
    assert_eq!(tag_sources("{{x:select}} {{x}}"), ["{{x}}"]);
}

// --- writing tags ----------------------------------------------------------------------------

fn round_trip(src: &str) {
    let template = parse(src).unwrap();
    let field = &template.fields()[0];
    let written = field.to_tag();
    assert_eq!(written, src, "writing {field:?}");
    assert_eq!(&parse(&written).unwrap().fields()[0], field);
}

#[test]
fn writes_fields() {
    round_trip("{{name}}");
    round_trip("{{name label=\"Your name\" default=\"Bob\"}}");
    round_trip("{{notes:multiline default=\"line one\\nline two\"}}");
    round_trip("{{when:date}}");
    round_trip("{{when:date label=\"Back on\" format=\"%A %e %B\"}}");
    round_trip("{{tone:select options=\"Formal|Casual\"}}");
    round_trip("{{tone:select options=\"Formal|Casual\" default=\"Casual\"}}");
    round_trip("{{tags:multi options=\"A|B|C\" default=\"A|C\" separator=\" / \"}}");
    round_trip("{{tags:multi options=\"A|B\" separator=\"\\n\"}}");
}

#[test]
fn writes_awkward_values() {
    let field = Field {
        name: "q".into(),
        label: Some("Say \"hi\" \\ there".into()),
        kind: FieldKind::Select {
            options: vec!["a|b".into(), "C:\\temp".into(), "{{x}}".into()],
            default: Some(0),
        },
    };
    let written = field.to_tag();
    assert_eq!(&parse(&written).unwrap().fields()[0], &field);
    // Even inside a snippet, next to other text.
    let src = format!("before {written} after");
    assert_eq!(&parse(&src).unwrap().fields()[0], &field);
}

#[test]
fn writes_builtins_and_reuses() {
    let src = "{{@date}} {{@date format=\"%d/%m/%Y\"}} {{@time}} {{@time format=\"%I:%M %p\"}} \
               {{@clipboard}} {{@cursor}} {{d:date}} {{d format=\"%e %B\"}} {{d}}";
    let written: Vec<String> = tags(src).iter().map(|t| t.kind.to_tag()).collect();
    assert_eq!(written, tag_sources(src));
}

#[test]
fn field_names_from_labels() {
    let none = |_: &str| false;
    assert_eq!(field_name("Name", none), "name");
    assert_eq!(field_name("  Return date ", none), "return_date");
    assert_eq!(field_name("Købsdato (ny)", none), "købsdato_ny");
    assert_eq!(field_name("2nd line", none), "_2nd_line");
    assert_eq!(field_name("!!!", none), "field");
    assert_eq!(field_name("", none), "field");
    let taken = |n: &str| n == "name" || n == "name_2";
    assert_eq!(field_name("Name", taken), "name_3");
    // Every generated name parses.
    for label in ["Name", "Return date", "Købsdato (ny)", "2nd line", "!!!"] {
        let name = field_name(label, none);
        assert!(parse(&format!("{{{{{name}}}}}")).is_ok(), "{name}");
    }
}

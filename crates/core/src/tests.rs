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
            insert: true,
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
    assert!(matches!(found[1].kind, TagKind::Date { .. }));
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
        insert: true,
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

// --- formulas --------------------------------------------------------------------------------

fn eval(formula: &str, src: &str, pairs: &[(&str, Value)]) -> Result<String, String> {
    parse(src).unwrap().evaluate(formula, &vals(pairs), &ctx())
}

fn calc(formula: &str) -> String {
    eval(formula, "", &[]).unwrap()
}

fn calc_err(formula: &str) -> String {
    eval(formula, "", &[]).unwrap_err()
}

#[test]
fn formula_literals_and_arithmetic() {
    assert_eq!(calc("1 + 2 * 3"), "7");
    assert_eq!(calc("(1 + 2) * 3"), "9");
    assert_eq!(calc("10 / 4"), "2.5");
    assert_eq!(calc("0.1 + 0.2"), "0.3");
    assert_eq!(calc("-3 + 1"), "-2");
    assert_eq!(calc("7 % 3"), "1");
    assert_eq!(calc("\"a\" & 1 & yes"), "a1yes");
    assert_eq!(calc("'single' + \" double\""), "single double");
    assert_eq!(calc("\"12,5\" + 1"), "13.5");
    assert_eq!(calc("\"line\\nbreak\""), "line\nbreak");
    assert_eq!(calc("[1, 2, 3]"), "1, 2, 3");
    assert_eq!(calc("[\"a\", \"b\"][2]"), "b");
    assert_eq!(calc("\"hello\"[-1]"), "o");
}

#[test]
fn formula_comparisons_and_logic() {
    assert_eq!(calc("1 = 1"), "yes");
    assert_eq!(calc("1 == \"1\""), "yes");
    assert_eq!(calc("\"a\" <> \"A\""), "yes");
    assert_eq!(calc("\"a\" != \"a\""), "no");
    assert_eq!(calc("2 < 10"), "yes");
    assert_eq!(calc("\"2\" < \"10\""), "yes");
    assert_eq!(calc("\"2026-01-05\" < \"2026-12-01\""), "yes");
    assert_eq!(calc("yes and not no"), "yes");
    assert_eq!(calc("no || 1 = 1 && yes"), "yes");
    assert_eq!(calc("!yes"), "no");
    assert_eq!(calc("TRUE and Yes"), "yes");
}

#[test]
fn formula_errors() {
    assert_eq!(calc_err("1 / 0"), "division by zero");
    assert_eq!(calc_err("\"abc\" * 2"), "'abc' is not a number");
    assert_eq!(calc_err("nope"), "unknown field 'nope'");
    assert_eq!(calc_err("frob(1)"), "unknown function 'frob'");
    assert!(calc_err("left(\"a\")").starts_with("wrong number of values"));
    assert!(calc_err("1 < 2 < 3").contains("chained"));
    assert!(calc_err("(1 + 2").contains("expected ')'"));
    assert!(calc_err("1 +").contains("expected a value"));
    assert!(calc_err("\"open").contains("missing closing"));
    assert!(calc_err("1 $ 2").contains("unexpected '$'"));
    assert!(calc_err("[1][5]").contains("no item 5"));
    assert_eq!(calc_err(""), "expected a formula");
}

#[test]
fn text_functions() {
    assert_eq!(calc("upper(\"æble\")"), "ÆBLE");
    assert_eq!(calc("lower(\"ÆBLE\")"), "æble");
    assert_eq!(calc("proper(\"anna o'neil-lee\")"), "Anna O'neil-Lee");
    assert_eq!(calc("trim(\"  hi  \")"), "hi");
    assert_eq!(calc("len(\"日本語\")"), "3");
    assert_eq!(calc("left(\"hello\", 2) & right(\"hello\", 3)"), "hello");
    assert_eq!(calc("right(\"hi\", 9)"), "hi");
    assert_eq!(calc("mid(\"hello\", 2, 3)"), "ell");
    assert_eq!(calc("mid(\"hello\", 3)"), "llo");
    assert_eq!(calc("replace(\"a-b-c\", \"-\", \"+\")"), "a+b+c");
    assert_eq!(calc("contains(\"hello\", \"ell\")"), "yes");
    assert_eq!(calc("contains([\"a\", \"b\"], \"c\")"), "no");
    assert_eq!(
        calc("startswith(\"A-12\", \"A-\") and endswith(\"x.dk\", \".dk\")"),
        "yes"
    );
    assert_eq!(calc("split(\"Anna Lee\", \" \")[1]"), "Anna");
    assert_eq!(calc("join(split(\"a,b\", \",\"), \" & \")"), "a & b");
    assert_eq!(calc("isempty(\"  \") and not isempty(\"x\")"), "yes");
    assert_eq!(calc("if(1 > 2, \"big\", \"small\")"), "small");
    assert_eq!(calc("if(no, 1)"), "");
    // `if` only evaluates the branch it takes.
    assert_eq!(calc("if(yes, \"ok\", 1 / 0)"), "ok");
}

#[test]
fn number_functions() {
    assert_eq!(calc("round(2.567, 1)"), "2.6");
    assert_eq!(calc("round(2.5)"), "3");
    assert_eq!(calc("floor(2.7) + ceil(2.1) + abs(-4)"), "9");
    assert_eq!(calc("min(3, 8, -1)"), "-1");
    assert_eq!(calc("max([3, 8], 5)"), "8");
    assert_eq!(calc("sum(2, \"3\", [4, 1])"), "10");
    assert_eq!(calc("number(\"12,5\") * 2"), "25");
    assert!(calc_err("number(\"x\")").contains("not a number"));
}

#[test]
fn date_functions() {
    assert_eq!(calc("today()"), "2026-12-21");
    assert_eq!(calc("now()"), "2026-12-21 09:05");
    assert_eq!(calc("dateadd(today(), 14)"), "2027-01-04");
    assert_eq!(calc("dateadd(\"2026-01-31\", 1, \"months\")"), "2026-02-28");
    assert_eq!(calc("dateadd(\"2024-02-29\", 1, \"year\")"), "2025-02-28");
    assert_eq!(calc("dateadd(\"2026-12-21\", -2, \"weeks\")"), "2026-12-07");
    assert_eq!(
        calc("dateadd(\"2026-12-31 23:30\", 45, \"minutes\")"),
        "2027-01-01 00:15"
    );
    assert_eq!(calc("dateadd(today(), 3, \"hours\")"), "2026-12-21 03:00");
    assert_eq!(calc("datediff(\"2026-12-21\", \"2027-01-04\")"), "14");
    assert_eq!(calc("datediff(\"2026-12-21\", \"2026-12-01\")"), "-20");
    assert_eq!(
        calc("datediff(\"2026-01-31\", \"2026-02-28\", \"months\")"),
        "0"
    );
    assert_eq!(
        calc("datediff(\"2026-01-15\", \"2026-03-15\", \"months\")"),
        "2"
    );
    assert_eq!(
        calc("datediff(\"2000-06-01\", \"2026-05-31\", \"years\")"),
        "25"
    );
    assert_eq!(
        calc("datediff(\"2026-12-21 08:00\", \"2026-12-21 10:30\", \"hours\")"),
        "2"
    );
    assert_eq!(
        calc("dateformat(\"2026-12-21\", \"%A %e %B\")"),
        "Monday 21 December"
    );
    assert_eq!(calc("dateformat(now(), \"%H.%M\")"), "09.05");
    assert!(calc_err("dateadd(\"soon\", 1)").contains("not a date"));
    assert!(calc_err("dateadd(today(), 1, \"fortnights\")").contains("unknown unit"));
    assert!(calc_err("dateadd(today(), 1.5)").contains("not a whole number"));
    assert!(calc_err("dateformat(today(), \"%Q\")").contains("%Q"));
}

#[test]
fn regex_functions() {
    assert_eq!(calc(r#"testregex("A-123", "^A-\d+$")"#), "yes");
    assert_eq!(calc(r#"testregex("a-1", "^A-", "i")"#), "yes");
    assert_eq!(
        calc(r#"extractregex("anna@example.com", "@(.+)")"#),
        "example.com"
    );
    assert_eq!(calc(r#"extractregex("order 42 and 7", "\d+")"#), "42");
    assert_eq!(calc(r#"extractregex("none", "\d+")"#), "");
    assert_eq!(calc(r#"replaceregex("1 2 3", "\s", "")"#), "12 3");
    assert_eq!(calc(r#"replaceregex("1 2 3", "\s", "", "g")"#), "123");
    assert_eq!(
        calc(r#"replaceregex("Lee, Anna", "(\w+), (\w+)", "$2 $1")"#),
        "Anna Lee"
    );
    assert!(calc_err(r#"testregex("x", "(")"#).starts_with("invalid pattern"));
}

#[test]
fn formulas_read_fields() {
    let src = "{{name}}{{tone:select options=\"Formal|Casual\" default=\"Casual\"}}\
               {{people:multi options=\"A|B|C\"}}{{when:date}}{{urgent:toggle}}";
    let e = |f: &str, pairs: &[(&str, Value)]| eval(f, src, pairs).unwrap();
    assert_eq!(e("upper(name)", &[("name", text("bo"))]), "BO");
    assert_eq!(e("name", &[]), "");
    assert_eq!(e("tone", &[]), "Casual");
    assert_eq!(e("tone", &[("tone", Value::Choice(0))]), "Formal");
    assert_eq!(
        e("count(people)", &[("people", Value::Choices(vec![0, 2]))]),
        "2"
    );
    assert_eq!(
        e(
            "join(people, \"+\")",
            &[("people", Value::Choices(vec![2, 0]))]
        ),
        "C+A"
    );
    assert_eq!(e("contains(people, \"B\")", &[]), "no");
    assert_eq!(e("when", &[]), "2026-12-21");
    let date = Value::Date(Date::new(2027, 1, 4).unwrap());
    assert_eq!(e("datediff(today(), when)", &[("when", date)]), "14");
    assert_eq!(e("urgent", &[]), "no");
    assert_eq!(e("urgent", &[("urgent", Value::Toggle(true))]), "yes");
}

// --- formula and block tags ------------------------------------------------------------------

#[test]
fn formula_tags() {
    let src = "Hi {{name}} ({{= len(name)}} letters, {{= upper(name) }})";
    assert_eq!(
        render(src, &[("name", text("bo"))]),
        "Hi bo (2 letters, BO)"
    );
    // A `}}` inside quotes doesn't end the tag.
    assert_eq!(render("{{= \"a}}b\" & '}}'}}", &[]), "a}}b}}");
}

#[test]
fn formula_tag_errors() {
    let e = err("x {{= 1 + }} y");
    assert!(matches!(e.kind, ParseErrorKind::Formula(_)));
    assert_eq!(e.span, 9..9);
    let e = err("{{= upper(nmae)}}{{name}}");
    assert_eq!(e.kind, ParseErrorKind::UnknownField("nmae".into()));
    assert_eq!(e.span, 10..14);
    assert_eq!(kind("{{= \"open}}"), ParseErrorKind::UnterminatedString);
    assert_eq!(kind("{{= 1 + 1"), ParseErrorKind::UnclosedTag);
    assert!(matches!(kind("{{=}}"), ParseErrorKind::Formula(_)));
}

#[test]
fn failed_formulas_render_nothing_and_report() {
    let r = render_with("a{{= 1 / 0}}b", &Values::new());
    assert_eq!(r.text, "ab");
    assert_eq!(r.errors, vec!["1 / 0: division by zero".to_owned()]);
    let r = render_with("{{#if 1 / 0}}x{{#else}}y{{/if}}", &Values::new());
    assert_eq!(r.text, "y");
    assert_eq!(r.errors.len(), 1);
}

#[test]
fn if_elif_else() {
    let src = "{{tone:select options=\"Formal|Casual|Pirate\"}}\
               : {{#if tone = \"Formal\"}}Dear{{#elif tone = \"Casual\"}}Hi{{#else}}Ahoy{{/if}} {{name}}";
    let r = |i| render(src, &[("tone", Value::Choice(i)), ("name", text("Bo"))]);
    assert_eq!(r(0), "Formal: Dear Bo");
    assert_eq!(r(1), "Casual: Hi Bo");
    assert_eq!(r(2), "Pirate: Ahoy Bo");
    assert_eq!(render("{{x}}{{#if x}}[{{x}}]{{/if}}", &[]), "");
    assert_eq!(
        render("{{x}}{{#if x}}[{{x}}]{{/if}}", &[("x", text("a"))]),
        "a[a]"
    );
}

#[test]
fn nested_blocks() {
    let src = "{{a:toggle}}{{b:toggle}}{{#if a}}A{{#if b}}B{{#else}}-{{/if}}{{/if}}.";
    let r = |a, b| render(src, &[("a", Value::Toggle(a)), ("b", Value::Toggle(b))]);
    assert_eq!(r(false, true), ".");
    assert_eq!(r(true, false), "A-.");
    assert_eq!(r(true, true), "AB.");
}

#[test]
fn standalone_block_lines_disappear() {
    let src = "Hi\n{{urgent:toggle label=\"Urgent\"}}\n  {{#if urgent}}  \nUrgent!\n{{#else}}\r\nNo rush.\n{{/if}}\nBye";
    assert_eq!(
        render(src, &[("urgent", Value::Toggle(true))]),
        "Hi\nUrgent!\nBye"
    );
    assert_eq!(render(src, &[]), "Hi\nNo rush.\nBye");
    // Inline blocks keep their surroundings.
    let src = "a {{#if yes}}b{{/if}} c";
    assert_eq!(render(src, &[]), "a b c");
    // A block at the end without a line break.
    assert_eq!(render("x\n{{#if no}}\ny\n{{/if}}", &[]), "x\n");
}

#[test]
fn toggles() {
    let t = parse("{{p:toggle label=\"Add P.S.\" default=yes}}").unwrap();
    assert_eq!(t.fields()[0].kind, FieldKind::Toggle { default: true });
    assert_eq!(t.fields()[0].label(), "Add P.S.");
    assert_eq!(render("[{{p:toggle default=on}}{{p}}]", &[]), "[]");
    assert_eq!(
        kind("{{p:toggle default=maybe}}"),
        ParseErrorKind::Expected("yes or no")
    );
}

#[test]
fn block_errors() {
    assert_eq!(err("a {{#if yes}}b").kind, ParseErrorKind::UnclosedBlock);
    assert_eq!(err("a {{#if yes}}b").span, 2..13);
    assert!(matches!(kind("{{/if}}"), ParseErrorKind::MisplacedBlock(_)));
    assert!(matches!(
        kind("{{#else}}"),
        ParseErrorKind::MisplacedBlock(_)
    ));
    assert!(matches!(
        kind("{{#if yes}}{{#else}}{{#elif no}}{{/if}}"),
        ParseErrorKind::MisplacedBlock(_)
    ));
    assert!(matches!(
        kind("{{#if yes}}{{#else}}{{#else}}{{/if}}"),
        ParseErrorKind::MisplacedBlock(_)
    ));
    assert_eq!(
        kind("{{#unless x}}"),
        ParseErrorKind::UnknownBlock("#unless".into())
    );
    assert_eq!(
        kind("{{/each}}"),
        ParseErrorKind::UnknownBlock("/each".into())
    );
    assert!(matches!(kind("{{#if}}{{/if}}"), ParseErrorKind::Formula(_)));
    assert!(matches!(kind("{{#else x}}"), ParseErrorKind::Expected(_)));
    assert_eq!(
        kind("{{#if y}}{{/if}}"),
        ParseErrorKind::UnknownField("y".into())
    );
}

#[test]
fn visible_fields_follow_conditions() {
    let src = "{{kind:select options=\"Bug|Idea\"}}\
               {{#if kind = \"Bug\"}}{{steps:multiline}}{{#else}}{{pitch}}{{/if}}\
               {{#if no}}{{hidden}}{{/if}}{{= len(hidden2)}}{{#if no}}{{hidden2}}{{/if}}";
    let t = parse(src).unwrap();
    let names: Vec<&str> = t.fields().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["kind", "steps", "pitch", "hidden", "hidden2"]);
    let vis = |i| t.visible_fields(&vals(&[("kind", Value::Choice(i))]), &ctx());
    assert_eq!(vis(0), [true, true, false, false, true]);
    assert_eq!(vis(1), [true, false, true, false, true]);
}

#[test]
fn fields_defined_after_use_in_formula() {
    assert_eq!(render("{{= upper(n)}} {{n}}", &[("n", text("x"))]), "X x");
}

#[test]
fn block_and_formula_tags_are_listed() {
    let src = "{{t:toggle}}{{#if t}}a{{#elif not t}}b{{#else}}c{{/if}}{{= 1+1 }}";
    let kinds: Vec<TagKind> = tags(src).into_iter().map(|t| t.kind).collect();
    assert_eq!(kinds[1], TagKind::If("t".into()));
    assert_eq!(kinds[2], TagKind::ElseIf("not t".into()));
    assert_eq!(kinds[3], TagKind::Else);
    assert_eq!(kinds[4], TagKind::EndIf);
    assert_eq!(kinds[5], TagKind::Formula("1+1".into()));
    // Lenient: a stray block tag is still a tag, a broken formula isn't.
    assert_eq!(tags("{{/if}}{{= (}}").len(), 1);
}

#[test]
fn writes_new_tags() {
    round_trip("{{t:toggle label=\"Add P.S.\" default=\"yes\"}}");
    round_trip("{{tone:select options=\"A|B\" insert=\"no\"}}");
    let t = parse("{{t:toggle default=yes}}").unwrap();
    assert_eq!(t.fields()[0].to_tag(), "{{t:toggle default=\"yes\"}}");
    for kind in [
        TagKind::Formula("1 + 1".into()),
        TagKind::If("a".into()),
        TagKind::ElseIf("b".into()),
        TagKind::Else,
        TagKind::EndIf,
    ] {
        let src = kind.to_tag();
        let found = tags(&src);
        assert_eq!(found.len(), 1, "{src}");
        assert_eq!(found[0].kind, kind);
    }
}

// --- condition builder -----------------------------------------------------------------------

#[test]
fn conditions_round_trip() {
    use expr::{Condition, Rule, RuleOp};
    let rule = |field: &str, op, value: &str| Rule {
        field: field.into(),
        op,
        value: value.into(),
    };
    let condition = Condition {
        any: false,
        rules: vec![
            rule("tone", RuleOp::Is, "Formal \"x\""),
            rule("tone", RuleOp::IsNot, "a\\b"),
            rule("notes", RuleOp::Contains, "line\nbreak"),
            rule("notes", RuleOp::NotContains, "x"),
            rule("name", RuleOp::IsEmpty, ""),
            rule("name", RuleOp::IsFilled, ""),
            rule("urgent", RuleOp::IsOn, ""),
            rule("urgent", RuleOp::IsOff, ""),
        ],
    };
    let src = condition.to_source();
    assert_eq!(Condition::from_source(&src), Some(condition.clone()));
    let any = Condition {
        any: true,
        ..condition
    };
    assert_eq!(Condition::from_source(&any.to_source()), Some(any));
    assert_eq!(Condition::from_source("n = 5").unwrap().rules[0].value, "5");
    assert_eq!(Condition::from_source("a and b or c"), None);
    assert_eq!(Condition::from_source("len(a) > 2"), None);
    assert_eq!(Condition::from_source("a = b"), None);
    assert_eq!(Condition::from_source("("), None);
}

#[test]
fn fields_with_insert_no_are_asked_but_not_inserted() {
    let src = "{{tone:select options=\"Formal|Casual\" insert=no}}\n{{#if tone = \"Formal\"}}Dear{{#else}}Hi{{/if}} ({{tone}})";
    let t = parse(src).unwrap();
    assert!(!t.fields()[0].insert);
    assert_eq!(render(src, &[("tone", Value::Choice(1))]), "Hi (Casual)");
    assert!(parse("{{a}}").unwrap().fields()[0].insert);
    assert_eq!(
        kind("{{a insert=maybe}}"),
        ParseErrorKind::Expected("yes or no")
    );
    assert_eq!(
        kind("{{a}}{{a insert=no}}"),
        ParseErrorKind::ConflictingDefinition("a".into())
    );
}

#[test]
fn string_escapes_keep_unknown_backslashes() {
    assert_eq!(calc(r#""a\"b\\c\d\'""#), r#"a"b\c\d'"#);
}

#[test]
fn clipboard_in_formulas() {
    assert_eq!(calc("upper(clipboard())"), "CLIP");
    let mut ctx = ctx();
    ctx.clipboard = None;
    let r = parse("[{{= clipboard()}}]")
        .unwrap()
        .render(&Values::new(), &ctx);
    assert_eq!(r.text, "[]");
}

// --- conditions on lines of their own ---------------------------------------------------------

#[test]
fn a_block_that_inserts_nothing_takes_its_lines() {
    let off = |src: &str| render(&format!("{{{{o:toggle}}}}\n{src}"), &[]);
    assert_eq!(off("Regards\n{{#if o}}P.S. x{{/if}}"), "Regards");
    assert_eq!(off("Regards\n\n{{#if o}}P.S. x{{/if}}"), "Regards");
    assert_eq!(off("A\n\n{{#if o}}x\ny{{/if}}\n\nB"), "A\n\nB");
    assert_eq!(off("A\n{{#if o}}x{{/if}}\nB"), "A\nB");
    assert_eq!(off("{{#if o}}x{{/if}}\n\nB"), "B");
    assert_eq!(off("A\n{{#if o}}x{{/if}}\n{{#if o}}y{{/if}}\nB"), "A\nB");
    // Inside a line, the line stays.
    assert_eq!(off("A {{#if o}}x{{/if}}\nB"), "A\nB");
    // Lines the user left blank on purpose stay.
    assert_eq!(off("A\n{{#if o}}\nx\n{{/if}}\n\nB"), "A\n\nB");
}

#[test]
fn a_false_block_in_a_sentence_takes_a_space() {
    let say = |src: &str, on| {
        let src = format!("{{{{o:toggle}}}}{src}");
        render(&src, &[("o", Value::Toggle(on))])
    };
    let src = "This is a {{#if o}}stupid{{/if}} test.";
    assert_eq!(say(src, true), "This is a stupid test.");
    assert_eq!(say(src, false), "This is a test.");
    // The space can be in the text just as well.
    let src = "This is a{{#if o}} stupid{{/if}} test.";
    assert_eq!(say(src, true), "This is a stupid test.");
    assert_eq!(say(src, false), "This is a test.");

    let off = |src: &str| say(src, false);
    assert_eq!(off("{{#if o}}x{{/if}} A"), "A");
    assert_eq!(off("A {{#if o}}x{{/if}}"), "A");
    assert_eq!(off("A {{#if o}}x{{/if}}, B {{#if o}}x{{/if}}."), "A, B.");
    assert_eq!(off("A {{#if o}}x{{/if}} {{#if o}}x{{/if}} B"), "A B");
    assert_eq!(off("A {{#if o}}x{{/if}}{{#if o}}x{{/if}} B"), "A B");
    assert_eq!(off("A{{#if o}}x{{/if}} B"), "A B");
    assert_eq!(off("A{{#if o}}x{{/if}}B"), "AB");
    // Only one, so other spaces stay as they were written.
    assert_eq!(off("A  {{#if o}}x{{/if}}  B"), "A   B");
    // An empty field isn't a condition.
    assert_eq!(render("Hi {{n}} B", &[]), "Hi  B");

    let r = render_with(
        "{{o:toggle}}A {{#if o}}x{{/if}} B{{@cursor}}C",
        &Values::new(),
    );
    assert_eq!((r.text.as_str(), r.cursor), ("A BC", Some(3)));
}

#[test]
fn an_empty_field_alone_on_its_line_takes_the_line() {
    let src = "{{o:select options=\"A|B\"}}\n\n{{n}}\n\n{{#if o = \"B\"}}Text.{{/if}}";
    let name = || ("n", Value::Text("Bo".into()));
    let pick = |i| ("o", Value::Choice(i));
    assert_eq!(render(src, &[pick(1)]), "B\n\nText.");
    assert_eq!(render(src, &[pick(1), name()]), "B\n\nBo\n\nText.");
    assert_eq!(render(src, &[pick(0)]), "A");
    assert_eq!(render(src, &[pick(0), name()]), "A\n\nBo");
    assert_eq!(render(src, &[]), "");

    assert_eq!(render("{{a}}\n\nB", &[]), "B");
    assert_eq!(render("A\n{{a}}\n{{b}}\nB", &[]), "A\nB");
    assert_eq!(render("A\n\n{{a}}\n\n{{b}}\n\nB", &[]), "A\n\nB");
    assert_eq!(render("A\n\n{{= \"\"}}\n\nB", &[]), "A\n\nB");
    // With anything else on the line, the line stays.
    assert_eq!(render("Name: {{a}}\nB", &[]), "Name: \nB");
    // A checkbox takes only its own line.
    assert_eq!(render("A\n\n{{t:toggle}}\nB", &[]), "A\n\nB");
}

#[test]
fn closing_a_gap_keeps_the_line_of_the_cursor() {
    let at = |src: &str| {
        let r = render_with(src, &Values::new());
        (r.text, r.cursor)
    };
    assert_eq!(at("A\n\n{{@cursor}}\n\nB"), ("A\n\n\n\nB".into(), Some(3)));
    assert_eq!(at("A\n\n{{@cursor}}\n\n{{a}}"), ("A\n\n".into(), Some(3)));
    assert_eq!(
        at("A\n\n{{a}}\n{{@cursor}}\nB"),
        ("A\n\n\nB".into(), Some(3))
    );
}

#[test]
fn closing_a_gap_moves_the_cursor() {
    let r = render_with(
        "{{o:toggle}}\nA\n{{#if o}}x{{/if}}\nB{{@cursor}}C",
        &Values::new(),
    );
    assert_eq!((r.text.as_str(), r.cursor), ("A\nBC", Some(3)));
}

// --- options ----------------------------------------------------------------------------------

fn options(tags: &[&str]) -> Vec<Field> {
    option_fields(&tags.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
}

#[test]
fn options_stay_out_of_the_text() {
    let o = options(&[
        "{{ps:toggle label=\"Add a P.S.\"}}",
        "{{tone:select options=\"A|B\" default=\"A\"}}",
        "{{unused:toggle}}",
        "not a tag",
        "{{ps:toggle}}",
    ]);
    assert_eq!(o.len(), 3);
    let body = "{{#if ps}}Hi{{/if}} {{= lower(tone)}} {{tone}}";
    let t = parse(&with_options(&o, body)).unwrap();
    // Only the options in use are asked, in their own order.
    let names: Vec<_> = t.fields().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["ps", "tone"]);
    let values = vals(&[("ps", Value::Toggle(true))]);
    assert_eq!(t.render(&values, &ctx()).text, "Hi a A");
    assert_eq!(with_options(&o, "plain"), "plain");
    assert!(uses_option(&o, body, "tone"));
    assert!(!uses_option(&o, body, "unused"));
}

#[test]
fn tags_and_errors_are_positioned_in_the_text() {
    let o = options(&["{{ps:toggle label=\"Add a P.S.\"}}"]);
    let body = "a {{#if ps}}b{{/if}}";
    let all = tags_with(&o, body);
    assert_eq!(&body[all[0].range.clone()], "{{#if ps}}");
    assert_eq!(all.len(), 2);
    let e = parse_with(&o, "ab {{#if ps}}").unwrap_err();
    assert_eq!((e.kind, e.span.start), (ParseErrorKind::UnclosedBlock, 3));
}

#[test]
fn lifting_options_keeps_what_is_inserted() {
    let body = "Hi {{name}}\n{{ps:toggle label=\"P.S.\"}}\n{{t insert=no}}{{#if ps}}\nx {{t}}\n{{in:toggle}}{{/if}}";
    let (tags, lifted) = lift_options(body).unwrap();
    assert_eq!(tags.len(), 2);
    // `in` is only asked when the condition holds, so it stays.
    assert_eq!(
        lifted,
        "Hi {{name}}\n{{#if ps}}\nx {{t}}\n{{in:toggle}}{{/if}}"
    );
    assert!(lift_options("{{name}}").is_none());
    assert!(lift_options("{{a:toggle}} {{broken").is_none());
}

#[test]
fn writes_answers_in_another_case() {
    let src = "{{n label=\"Name\" case=upper}} {{n}} {{n case=lower}} {{n case=title}} {{n case=sentence}}";
    assert_eq!(
        render(src, &[("n", Value::Text("aNNA o'neil-lee".into()))]),
        "ANNA O'NEIL-LEE aNNA o'neil-lee anna o'neil-lee Anna O'neil-Lee ANNA o'neil-lee"
    );
    let choices = "{{t:multi options=\"red|blue\" default=\"red|blue\" case=upper}}";
    assert_eq!(render(choices, &[]), "RED, BLUE");
    // Conditions read the answer as it was given.
    assert_eq!(
        render(
            "{{t default=\"a\" case=upper}}{{#if t = \"a\"}}!{{/if}}",
            &[]
        ),
        "A!"
    );
}

#[test]
fn cleans_up_text() {
    let clip = |attrs: &str, clipboard: &str| {
        let ctx = Context {
            clipboard: Some(clipboard.to_owned()),
            ..ctx()
        };
        let src = format!("[{{{{@clipboard {attrs}}}}}]");
        parse(&src).unwrap().render(&Values::new(), &ctx).text
    };
    assert_eq!(clip("trim=yes", " \n a b \n"), "[a b]");
    assert_eq!(clip("oneline=yes", "a \r\n\n  b\nc"), "[a b c]");
    assert_eq!(clip("max=2", "æøå"), "[æø]");
    assert_eq!(clip("max=5", "abc"), "[abc]");
    assert_eq!(clip("bullets=yes", "a\n\n- b\nc"), "[- a\n\n- b\n- c]");
    assert_eq!(clip("bullets=yes", ""), "[]");
    // The order they're written in doesn't matter.
    assert_eq!(clip("case=upper max=3 trim=yes", "  abcd "), "[ABC]");
    assert_eq!(clip("trim=no", " a "), "[ a ]");
    let src = "{{n trim=yes max=4}}|{{n}}";
    assert_eq!(render(src, &[("n", text(" abcdef "))]), "abcd| abcdef ");
}

#[test]
fn moves_dates() {
    let moved = |from: (i32, u8, u8), add: &str| {
        let date = Date::new(from.0, from.1, from.2).unwrap();
        let src = format!("{{{{d:date add=\"{add}\"}}}}");
        render(&src, &[("d", Value::Date(date))])
    };
    assert_eq!(moved((2026, 12, 24), "7 days"), "2026-12-31");
    assert_eq!(moved((2026, 12, 24), "-1 day"), "2026-12-23");
    assert_eq!(moved((2026, 1, 31), "1 month"), "2026-02-28");
    assert_eq!(moved((2024, 2, 29), "+1 year"), "2025-02-28");
    assert_eq!(moved((2026, 12, 24), "2 weeks"), "2027-01-07");
    // Thursday, Friday and Saturday.
    assert_eq!(moved((2026, 12, 24), "2 workdays"), "2026-12-28");
    assert_eq!(moved((2026, 12, 25), "1 workday"), "2026-12-28");
    assert_eq!(moved((2026, 12, 26), "1 workdays"), "2026-12-28");
    assert_eq!(moved((2026, 12, 28), "-1 workdays"), "2026-12-25");
    let src = "{{d:date}} {{d add=\"1 day\" format=%d}} {{d}}";
    let day = Date::new(2026, 12, 24).unwrap();
    assert_eq!(
        render(src, &[("d", Value::Date(day))]),
        "2026-12-24 25 2026-12-24"
    );
}

#[test]
fn style_errors() {
    for src in [
        "{{x case=big}}",
        "{{x add=\"7 days\"}}",
        "{{d:date case=upper}}",
        "{{d:date add=\"soon\"}}",
        "{{@date add=\"0 days\"}}",
        "{{@date add=\"10000 days\"}}",
        "{{@time add=\"7 days\"}}",
        "{{d:date}} {{d case=upper}}",
        "{{t:toggle}}{{t case=upper}}",
        "{{x max=0}}",
        "{{x max=many}}",
        "{{x trim=maybe}}",
        "{{x bullets=yes}}",
        "{{d:date trim=yes}}",
        "{{@clipboard add=\"1 day\"}}",
    ] {
        assert!(parse(src).is_err(), "{src}");
    }
}

#[test]
fn styled_tags_round_trip() {
    let src = "{{n label=\"Name\" case=\"upper\"}} {{n case=\"title\"}} {{d:date add=\"7 days\"}} \
               {{d format=\"%d\" add=\"-2 weeks\"}} {{@date format=\"%d\" add=\"3 workdays\"}} \
               {{@clipboard}} {{l:multiline trim=\"yes\" oneline=\"yes\" max=\"9\" case=\"lower\" bullets=\"yes\"}} \
               {{l bullets=\"yes\"}} {{@clipboard trim=\"yes\" bullets=\"yes\"}}";
    let written: Vec<String> = tags(src).iter().map(|t| t.kind.to_tag()).collect();
    assert_eq!(written.join(" "), src);
}

#[test]
fn settling_keeps_how_answers_are_written() {
    let field = |src: &str| match tags(src).remove(0).kind {
        TagKind::Field { field, .. } => field,
        _ => unreachable!(),
    };
    let name = field("{{n label=\"Name\"}}");
    // The definition was removed; the next use takes over.
    assert_eq!(
        settle("{{n case=upper}} {{n}}", &[], std::slice::from_ref(&name)),
        "{{n label=\"Name\" case=\"upper\"}} {{n}}"
    );
    assert_eq!(
        settle("{{n}} {{n label=\"Name\" case=upper}}", &[], &[name]),
        "{{n label=\"Name\"}} {{n case=upper}}"
    );
    // It became a date, where a case means nothing.
    assert_eq!(
        settle(
            "{{n case=upper}} {{n case=upper}}",
            &[],
            &[field("{{n:date}}")]
        ),
        "{{n:date}} {{n}}"
    );
    let option = field("{{n:date}}");
    assert_eq!(
        settle("{{n case=upper}} {{n add=\"1 days\"}}", &[option], &[]),
        "{{n}} {{n add=\"1 days\"}}"
    );
}

#[test]
fn tells_uses_from_definitions() {
    assert!(!defines_field("{{n}}"));
    assert!(!defines_field("{{ n case=upper }}"));
    assert!(!defines_field("{{d add=\"7 days\" format=%d}}"));
    assert!(defines_field("{{n label=\"Name\" case=upper}}"));
    assert!(defines_field("{{d:date}}"));
    // A date that's defined elsewhere is still a tag by itself.
    assert_eq!(tags("{{d add=\"7 days\"}}").len(), 1);
    // So is a long text.
    assert!(!defines_field("{{l trim=yes bullets=yes}}"));
    assert_eq!(tags("{{l bullets=yes}}").len(), 1);
}

#[test]
fn settles_definitions_on_the_first_use() {
    let fields = option_fields(&["{{n label=\"Name\"}}".to_owned()]);
    assert_eq!(
        settle("{{n}} {{n label=\"Name\"}} \\{{n}}", &[], &fields),
        "{{n label=\"Name\"}} {{n}} \\{{n}}"
    );
    assert_eq!(settle("{{ n }} {{x}}", &fields, &[]), "{{ n }} {{x}}");
    assert_eq!(settle("{{n label=\"Old\"}}", &fields, &[]), "{{n}}");
    assert_eq!(
        settle("{{n label=\"Old\"}}{{n}}", &[], &fields),
        "{{n label=\"Name\" insert=\"no\"}}{{n}}"
    );
}

//! Conditions as rows ("tone is Formal", "notes is filled in"), so the editor can offer a
//! builder instead of a formula. [`Condition::from_source`] reads back exactly what
//! [`Condition::to_source`] writes; any other formula is `None` and is edited as a formula.

use super::func;
use super::syntax::{BinOp, Expr, Node, UnOp};
use crate::template::FieldKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleOp {
    Is,
    IsNot,
    Contains,
    NotContains,
    IsEmpty,
    IsFilled,
    /// A toggle is on.
    IsOn,
    /// A toggle is off.
    IsOff,
}

impl RuleOp {
    /// What can be asked about a field: only what makes sense for its kind. A date always has
    /// an answer, so there's nothing to ask about it.
    pub fn for_field(kind: &FieldKind) -> &'static [Self] {
        match kind {
            FieldKind::Toggle { .. } => &[Self::IsOn, Self::IsOff],
            FieldKind::Select { .. } => &[Self::Is, Self::IsNot],
            FieldKind::Multi { .. } => &[
                Self::Contains,
                Self::NotContains,
                Self::IsFilled,
                Self::IsEmpty,
            ],
            FieldKind::Text { .. } | FieldKind::Multiline { .. } => {
                &[Self::IsFilled, Self::IsEmpty]
            }
            FieldKind::Date { .. } => &[],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Is => "is",
            Self::IsNot => "is not",
            Self::Contains => "contains",
            Self::NotContains => "doesn't contain",
            Self::IsEmpty => "is left empty",
            Self::IsFilled => "is filled in",
            Self::IsOn => "is ticked",
            Self::IsOff => "is not ticked",
        }
    }

    /// Whether the rule compares against a value.
    pub fn takes_value(self) -> bool {
        matches!(
            self,
            Self::Is | Self::IsNot | Self::Contains | Self::NotContains
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub field: String,
    pub op: RuleOp,
    /// Ignored unless the op takes a value.
    pub value: String,
}

/// Rules joined by "and" (all must hold) or "or" (any).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Condition {
    pub any: bool,
    pub rules: Vec<Rule>,
}

impl Rule {
    fn to_source(&self) -> String {
        let (f, v) = (&self.field, quote(&self.value));
        match self.op {
            RuleOp::Is => format!("{f} = {v}"),
            RuleOp::IsNot => format!("{f} <> {v}"),
            RuleOp::Contains => format!("contains({f}, {v})"),
            RuleOp::NotContains => format!("not contains({f}, {v})"),
            RuleOp::IsEmpty => format!("isempty({f})"),
            RuleOp::IsFilled => format!("not isempty({f})"),
            RuleOp::IsOn => f.clone(),
            RuleOp::IsOff => format!("not {f}"),
        }
    }

    fn from_node(node: &Node) -> Option<Self> {
        let rule = |field: &str, op, value: String| {
            Some(Self {
                field: field.to_owned(),
                op,
                value,
            })
        };
        match node {
            Node::Var(f, _) => rule(f, RuleOp::IsOn, String::new()),
            Node::Binary(op @ (BinOp::Eq | BinOp::Ne), a, b) => {
                let (Node::Var(f, _), value) = (&**a, literal(b)?) else {
                    return None;
                };
                let op = if *op == BinOp::Eq {
                    RuleOp::Is
                } else {
                    RuleOp::IsNot
                };
                rule(f, op, value)
            }
            Node::Call(..) => {
                let (name, field, value) = call(node)?;
                match (name, value) {
                    ("contains", Some(v)) => rule(field, RuleOp::Contains, v),
                    ("isempty", None) => rule(field, RuleOp::IsEmpty, String::new()),
                    _ => None,
                }
            }
            Node::Unary(UnOp::Not, inner) => match &**inner {
                Node::Var(f, _) => rule(f, RuleOp::IsOff, String::new()),
                call_node @ Node::Call(..) => {
                    let (name, field, value) = call(call_node)?;
                    match (name, value) {
                        ("contains", Some(v)) => rule(field, RuleOp::NotContains, v),
                        ("isempty", None) => rule(field, RuleOp::IsFilled, String::new()),
                        _ => None,
                    }
                }
                _ => None,
            },
            _ => None,
        }
    }
}

/// A call's function name, its first argument (a field) and its second (a literal), if any.
fn call(node: &Node) -> Option<(&'static str, &str, Option<String>)> {
    let Node::Call(index, args) = node else {
        return None;
    };
    let name = func::FUNCTIONS.get(*index)?.name;
    match args.as_slice() {
        [Node::Var(f, _)] => Some((name, f, None)),
        [Node::Var(f, _), value] => Some((name, f, Some(literal(value)?))),
        _ => None,
    }
}

fn literal(node: &Node) -> Option<String> {
    match node {
        Node::Str(s) => Some(s.clone()),
        Node::Num(n) => Some(super::Val::Num(*n).display()),
        _ => None,
    }
}

impl Condition {
    /// The formula for these rules. No rules means always true.
    pub fn to_source(&self) -> String {
        if self.rules.is_empty() {
            return "yes".to_owned();
        }
        let join = if self.any { " or " } else { " and " };
        self.rules
            .iter()
            .map(Rule::to_source)
            .collect::<Vec<_>>()
            .join(join)
    }

    /// The rules for a formula, if it's one the builder can show.
    pub fn from_source(src: &str) -> Option<Self> {
        let expr = Expr::parse(src).ok()?;
        let any = matches!(expr.root, Node::Binary(BinOp::Or, ..));
        let op = if any { BinOp::Or } else { BinOp::And };
        let mut leaves = Vec::new();
        flatten(&expr.root, op, &mut leaves);
        let rules = leaves
            .into_iter()
            .map(Rule::from_node)
            .collect::<Option<Vec<_>>>()?;
        Some(Self { any, rules })
    }
}

fn flatten<'a>(node: &'a Node, op: BinOp, out: &mut Vec<&'a Node>) {
    match node {
        Node::Binary(o, a, b) if *o == op => {
            flatten(a, op, out);
            flatten(b, op, out);
        }
        other => out.push(other),
    }
}

/// A formula string literal.
pub(crate) fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

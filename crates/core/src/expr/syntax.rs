//! Lexing and parsing formulas into a syntax tree.

use std::ops::Range;

use super::func;

/// A parsed formula. `source` is the trimmed text it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub(crate) root: Node,
    source: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node {
    Num(f64),
    Str(String),
    Bool(bool),
    /// A field name and its byte range in the formula.
    Var(String, Range<usize>),
    List(Vec<Node>),
    Unary(UnOp, Box<Node>),
    Binary(BinOp, Box<Node>, Box<Node>),
    /// An index into [`func::FUNCTIONS`].
    Call(usize, Vec<Node>),
    /// `list[i]`, 1-based.
    Index(Box<Node>, Box<Node>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Concat,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

/// A formula that doesn't parse. `span` is a byte range into the formula's source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprError {
    pub message: String,
    pub span: Range<usize>,
}

impl ExprError {
    fn new(message: impl Into<String>, span: Range<usize>) -> Self {
        Self {
            message: message.into(),
            span,
        }
    }
}

impl Expr {
    /// Parses a formula. Spans in errors and variables are relative to `src`.
    pub fn parse(src: &str) -> Result<Self, ExprError> {
        let tokens = lex(src)?;
        let mut parser = Parser {
            tokens: &tokens,
            pos: 0,
            end: src.trim_end().len(),
        };
        if tokens.is_empty() {
            return Err(ExprError::new("expected a formula", 0..src.len()));
        }
        let root = parser.or()?;
        if let Some(token) = parser.tokens.get(parser.pos) {
            return Err(ExprError::new(
                format!("unexpected {}", token.tok.describe()),
                token.span.clone(),
            ));
        }
        Ok(Self {
            root,
            source: src.trim().to_owned(),
        })
    }

    /// The formula's text, trimmed.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Every field name the formula reads, with its byte range in the untrimmed source.
    pub fn variables(&self) -> Vec<(&str, Range<usize>)> {
        let mut out = Vec::new();
        self.root.walk(&mut |node| {
            if let Node::Var(name, span) = node {
                out.push((name.as_str(), span.clone()));
            }
        });
        out
    }
}

impl Node {
    pub(crate) fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Node)) {
        f(self);
        match self {
            Node::List(items) | Node::Call(_, items) => items.iter().for_each(|n| n.walk(f)),
            Node::Unary(_, a) => a.walk(f),
            Node::Binary(_, a, b) | Node::Index(a, b) => {
                a.walk(f);
                b.walk(f);
            }
            Node::Num(_) | Node::Str(_) | Node::Bool(_) | Node::Var(..) => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Lexer

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Sym(&'static str),
}

impl Tok {
    fn describe(&self) -> String {
        match self {
            Tok::Num(_) => "number".to_owned(),
            Tok::Str(_) => "text".to_owned(),
            Tok::Ident(s) => format!("'{s}'"),
            Tok::Sym(s) => format!("'{s}'"),
        }
    }
}

struct Token {
    tok: Tok,
    span: Range<usize>,
}

const SYMBOLS: &[&str] = &[
    "==", "<>", "!=", "<=", ">=", "&&", "||", "+", "-", "*", "/", "%", "&", "=", "<", ">", "!",
    "(", ")", "[", "]", ",",
];

fn lex(src: &str) -> Result<Vec<Token>, ExprError> {
    let mut tokens = Vec::new();
    let mut pos = 0;
    while let Some(c) = src[pos..].chars().next() {
        let start = pos;
        if c.is_whitespace() {
            pos += c.len_utf8();
            continue;
        }
        let tok = if c.is_ascii_digit() {
            let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
            pos += digits(&src[pos..]);
            if src[pos..].starts_with('.')
                && src[pos + 1..].starts_with(|c: char| c.is_ascii_digit())
            {
                pos += 1 + digits(&src[pos + 1..]);
            }
            let n = src[start..pos]
                .parse()
                .map_err(|_| ExprError::new("invalid number", start..pos))?;
            Tok::Num(n)
        } else if c == '"' || c == '\'' {
            let (s, end) = string(src, pos, c)?;
            pos = end;
            Tok::Str(s)
        } else if c.is_alphabetic() || c == '_' {
            let len = src[pos..]
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(src.len() - pos);
            pos += len;
            Tok::Ident(src[start..pos].to_owned())
        } else if let Some(sym) = SYMBOLS.iter().find(|s| src[pos..].starts_with(**s)) {
            pos += sym.len();
            Tok::Sym(sym)
        } else {
            let end = pos + c.len_utf8();
            return Err(ExprError::new(format!("unexpected '{c}'"), pos..end));
        };
        tokens.push(Token {
            tok,
            span: start..pos,
        });
    }
    Ok(tokens)
}

/// A string literal starting at `start` (its opening quote). Escapes: `\"`, `\'`, `\\`, `\n`,
/// `\t`. Returns the value and the position after the closing quote.
fn string(src: &str, start: usize, quote: char) -> Result<(String, usize), ExprError> {
    let mut out = String::new();
    let mut chars = src[start + 1..].char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            c if c == quote => return Ok((out, start + 1 + i + 1)),
            '\\' => match chars.next() {
                Some((_, 'n')) => out.push('\n'),
                Some((_, 't')) => out.push('\t'),
                Some((_, e @ ('"' | '\'' | '\\'))) => out.push(e),
                // Other backslashes are kept, so patterns like `\d` work as written.
                Some((_, e)) => {
                    out.push('\\');
                    out.push(e);
                }
                None => break,
            },
            c => out.push(c),
        }
    }
    Err(ExprError::new(
        format!("missing closing {quote}"),
        start..src.len(),
    ))
}

// ---------------------------------------------------------------------------------------------
// Parser (recursive descent, lowest precedence first)

struct Parser<'t> {
    tokens: &'t [Token],
    pos: usize,
    /// End of the source, for errors at the end.
    end: usize,
}

type PResult<T> = std::result::Result<T, ExprError>;

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos).map(|t| &t.tok)
    }

    fn here(&self) -> Range<usize> {
        self.tokens
            .get(self.pos)
            .map_or(self.end..self.end, |t| t.span.clone())
    }

    fn eat_sym(&mut self, syms: &[&'static str]) -> Option<&'static str> {
        match self.peek() {
            Some(Tok::Sym(s)) if syms.contains(s) => {
                let s = *s;
                self.pos += 1;
                Some(s)
            }
            _ => None,
        }
    }

    /// A keyword, case-insensitive.
    fn eat_word(&mut self, word: &str) -> bool {
        let found = matches!(self.peek(), Some(Tok::Ident(s)) if s.eq_ignore_ascii_case(word));
        if found {
            self.pos += 1;
        }
        found
    }

    fn expect(&mut self, sym: &'static str) -> PResult<()> {
        if self.eat_sym(&[sym]).is_some() {
            return Ok(());
        }
        let found = self.peek().map_or("the end".to_owned(), |t| t.describe());
        Err(ExprError::new(
            format!("expected '{sym}' but found {found}"),
            self.here(),
        ))
    }

    fn or(&mut self) -> PResult<Node> {
        let mut left = self.and()?;
        while self.eat_sym(&["||"]).is_some() || self.eat_word("or") {
            left = Node::Binary(BinOp::Or, Box::new(left), Box::new(self.and()?));
        }
        Ok(left)
    }

    fn and(&mut self) -> PResult<Node> {
        let mut left = self.not()?;
        while self.eat_sym(&["&&"]).is_some() || self.eat_word("and") {
            left = Node::Binary(BinOp::And, Box::new(left), Box::new(self.not()?));
        }
        Ok(left)
    }

    fn not(&mut self) -> PResult<Node> {
        if self.eat_sym(&["!"]).is_some() || self.eat_word("not") {
            return Ok(Node::Unary(UnOp::Not, Box::new(self.not()?)));
        }
        self.compare()
    }

    fn compare(&mut self) -> PResult<Node> {
        const OPS: &[&str] = &["=", "==", "<>", "!=", "<=", ">=", "<", ">"];
        let left = self.concat()?;
        let Some(op) = self.eat_sym(OPS) else {
            return Ok(left);
        };
        let op = match op {
            "=" | "==" => BinOp::Eq,
            "<>" | "!=" => BinOp::Ne,
            "<=" => BinOp::Le,
            ">=" => BinOp::Ge,
            "<" => BinOp::Lt,
            _ => BinOp::Gt,
        };
        let right = self.concat()?;
        if matches!(self.peek(), Some(Tok::Sym(s)) if OPS.contains(s)) {
            return Err(ExprError::new(
                "comparisons can't be chained; join them with 'and'",
                self.here(),
            ));
        }
        Ok(Node::Binary(op, Box::new(left), Box::new(right)))
    }

    fn concat(&mut self) -> PResult<Node> {
        let mut left = self.add()?;
        while self.eat_sym(&["&"]).is_some() {
            left = Node::Binary(BinOp::Concat, Box::new(left), Box::new(self.add()?));
        }
        Ok(left)
    }

    fn add(&mut self) -> PResult<Node> {
        let mut left = self.mul()?;
        while let Some(op) = self.eat_sym(&["+", "-"]) {
            let op = if op == "+" { BinOp::Add } else { BinOp::Sub };
            left = Node::Binary(op, Box::new(left), Box::new(self.mul()?));
        }
        Ok(left)
    }

    fn mul(&mut self) -> PResult<Node> {
        let mut left = self.unary()?;
        while let Some(op) = self.eat_sym(&["*", "/", "%"]) {
            let op = match op {
                "*" => BinOp::Mul,
                "/" => BinOp::Div,
                _ => BinOp::Rem,
            };
            left = Node::Binary(op, Box::new(left), Box::new(self.unary()?));
        }
        Ok(left)
    }

    fn unary(&mut self) -> PResult<Node> {
        if self.eat_sym(&["-"]).is_some() {
            return Ok(Node::Unary(UnOp::Neg, Box::new(self.unary()?)));
        }
        let mut node = self.primary()?;
        while self.eat_sym(&["["]).is_some() {
            let index = self.or()?;
            self.expect("]")?;
            node = Node::Index(Box::new(node), Box::new(index));
        }
        Ok(node)
    }

    fn primary(&mut self) -> PResult<Node> {
        let span = self.here();
        let Some(tok) = self.peek().cloned() else {
            return Err(ExprError::new("expected a value", span));
        };
        self.pos += 1;
        match tok {
            Tok::Num(n) => Ok(Node::Num(n)),
            Tok::Str(s) => Ok(Node::Str(s)),
            Tok::Ident(name) => {
                let lower = name.to_lowercase();
                match lower.as_str() {
                    "yes" | "true" => return Ok(Node::Bool(true)),
                    "no" | "false" => return Ok(Node::Bool(false)),
                    "and" | "or" | "not" => {
                        return Err(ExprError::new("expected a value", span));
                    }
                    _ => {}
                }
                if self.eat_sym(&["("]).is_none() {
                    return Ok(Node::Var(name, span));
                }
                let Some(index) = func::lookup(&lower) else {
                    return Err(ExprError::new(format!("unknown function '{name}'"), span));
                };
                let args = self.items(")")?;
                let f = &func::FUNCTIONS[index];
                if args.len() < f.min || args.len() > f.max {
                    return Err(ExprError::new(
                        format!("wrong number of values: use {}", f.signature),
                        span,
                    ));
                }
                Ok(Node::Call(index, args))
            }
            Tok::Sym("(") => {
                let inner = self.or()?;
                self.expect(")")?;
                Ok(inner)
            }
            Tok::Sym("[") => Ok(Node::List(self.items("]")?)),
            other => Err(ExprError::new(
                format!("expected a value but found {}", other.describe()),
                span,
            )),
        }
    }

    /// Comma-separated values up to `close`, which is consumed.
    fn items(&mut self, close: &'static str) -> PResult<Vec<Node>> {
        let mut items = Vec::new();
        if self.eat_sym(&[close]).is_some() {
            return Ok(items);
        }
        loop {
            items.push(self.or()?);
            if self.eat_sym(&[close]).is_some() {
                return Ok(items);
            }
            self.expect(",")?;
        }
    }
}

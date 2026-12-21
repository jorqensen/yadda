//! Evaluating formulas. Never panics: every problem is an `Err` with a short message.

use std::collections::HashMap;

use regex::{Regex, RegexBuilder};

use super::func::FUNCTIONS;
use super::syntax::{BinOp, Expr, Node, UnOp};
use crate::date::{Date, DateFormat, DateTime};

/// A formula value. Dates are text (`YYYY-MM-DD` or `YYYY-MM-DD HH:MM`), so they print and
/// compare naturally.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Val {
    Text(String),
    Num(f64),
    Bool(bool),
    List(Vec<Val>),
}

/// What a formula can read: field values by name, and the current time.
pub(crate) struct Env<'a> {
    pub vars: &'a HashMap<String, Val>,
    pub now: DateTime,
    /// The clipboard text, empty if there is none.
    pub clipboard: &'a str,
}

type Result<T> = std::result::Result<T, String>;

impl Val {
    pub(crate) fn text(s: impl Into<String>) -> Self {
        Self::Text(s.into())
    }

    /// The text inserted for this value. Lists are joined with ", ".
    pub(crate) fn display(&self) -> String {
        match self {
            Val::Text(s) => s.clone(),
            Val::Num(n) => format_number(*n),
            Val::Bool(b) => if *b { "yes" } else { "no" }.to_owned(),
            Val::List(items) => items
                .iter()
                .map(Val::display)
                .collect::<Vec<_>>()
                .join(", "),
        }
    }

    /// Conditions: empty text, zero, `no` and empty lists are false.
    pub(crate) fn truthy(&self) -> bool {
        match self {
            Val::Text(s) => !s.trim().is_empty(),
            Val::Num(n) => *n != 0.0,
            Val::Bool(b) => *b,
            Val::List(items) => !items.is_empty(),
        }
    }

    /// A number for arithmetic. Empty text counts as 0, so blank form fields don't error.
    fn number(&self) -> Result<f64> {
        match self {
            Val::Num(n) => Ok(*n),
            Val::Text(s) if s.trim().is_empty() => Ok(0.0),
            Val::Text(s) => parse_number(s).ok_or_else(|| format!("'{s}' is not a number")),
            Val::Bool(_) => Err("yes/no is not a number".to_owned()),
            Val::List(_) => Err("a list is not a number".to_owned()),
        }
    }
}

/// Reads `12`, `-3.5` or `12,5` (a lone comma is a decimal comma).
fn parse_number(s: &str) -> Option<f64> {
    let s = s.trim();
    let n: f64 = if s.contains(',') && !s.contains('.') && s.matches(',').count() == 1 {
        s.replace(',', ".").parse().ok()?
    } else {
        s.parse().ok()?
    };
    n.is_finite().then_some(n)
}

/// Whole numbers without a decimal point; others rounded to 10 decimals, so `0.1 + 0.2` is
/// `0.3`.
fn format_number(n: f64) -> String {
    let rounded = (n * 1e10).round() / 1e10;
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    if rounded.fract() == 0.0 && rounded.abs() < 1e15 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

impl Expr {
    pub(crate) fn eval(&self, env: &Env) -> Result<Val> {
        eval(&self.root, env)
    }
}

fn eval(node: &Node, env: &Env) -> Result<Val> {
    match node {
        Node::Num(n) => Ok(Val::Num(*n)),
        Node::Str(s) => Ok(Val::Text(s.clone())),
        Node::Bool(b) => Ok(Val::Bool(*b)),
        Node::Var(name, _) => env
            .vars
            .get(name)
            .cloned()
            .ok_or_else(|| format!("unknown field '{name}'")),
        Node::List(items) => Ok(Val::List(
            items.iter().map(|n| eval(n, env)).collect::<Result<_>>()?,
        )),
        Node::Unary(UnOp::Not, a) => Ok(Val::Bool(!eval(a, env)?.truthy())),
        Node::Unary(UnOp::Neg, a) => Ok(Val::Num(-eval(a, env)?.number()?)),
        Node::Binary(BinOp::And, a, b) => {
            Ok(Val::Bool(eval(a, env)?.truthy() && eval(b, env)?.truthy()))
        }
        Node::Binary(BinOp::Or, a, b) => {
            Ok(Val::Bool(eval(a, env)?.truthy() || eval(b, env)?.truthy()))
        }
        Node::Binary(op, a, b) => binary(*op, eval(a, env)?, eval(b, env)?),
        Node::Index(list, index) => {
            let list = eval(list, env)?;
            let i = eval(index, env)?.number()?;
            item(&list, i)
        }
        Node::Call(index, args) => call(*index, args, env),
    }
}

fn binary(op: BinOp, a: Val, b: Val) -> Result<Val> {
    let num = |f: fn(f64, f64) -> f64| Ok(Val::Num(f(a.number()?, b.number()?)));
    match op {
        BinOp::Eq => Ok(Val::Bool(equal(&a, &b))),
        BinOp::Ne => Ok(Val::Bool(!equal(&a, &b))),
        BinOp::Lt => Ok(Val::Bool(order(&a, &b).is_lt())),
        BinOp::Gt => Ok(Val::Bool(order(&a, &b).is_gt())),
        BinOp::Le => Ok(Val::Bool(order(&a, &b).is_le())),
        BinOp::Ge => Ok(Val::Bool(order(&a, &b).is_ge())),
        BinOp::Concat => Ok(Val::Text(a.display() + &b.display())),
        // `+` adds numbers and joins anything else.
        BinOp::Add => match (a.number(), b.number()) {
            (Ok(x), Ok(y)) => Ok(Val::Num(x + y)),
            _ => Ok(Val::Text(a.display() + &b.display())),
        },
        BinOp::Sub => num(|x, y| x - y),
        BinOp::Mul => num(|x, y| x * y),
        BinOp::Div | BinOp::Rem => {
            let (x, y) = (a.number()?, b.number()?);
            if y == 0.0 {
                return Err("division by zero".to_owned());
            }
            Ok(Val::Num(if op == BinOp::Div { x / y } else { x % y }))
        }
        BinOp::And | BinOp::Or => Err("internal: logic operator".to_owned()),
    }
}

/// Numbers compare as numbers when either side is a number and the other reads as one;
/// everything else compares by its text.
fn as_numbers(a: &Val, b: &Val) -> Option<(f64, f64)> {
    let n = |v: &Val| match v {
        Val::Num(n) => Some(*n),
        Val::Text(s) => parse_number(s),
        _ => None,
    };
    let either = matches!(a, Val::Num(_)) || matches!(b, Val::Num(_));
    either.then(|| Some((n(a)?, n(b)?))).flatten()
}

fn equal(a: &Val, b: &Val) -> bool {
    match (a, b) {
        (Val::List(x), Val::List(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| equal(a, b))
        }
        (Val::Bool(x), Val::Bool(y)) => x == y,
        _ => match as_numbers(a, b) {
            Some((x, y)) => x == y,
            None => a.display() == b.display(),
        },
    }
}

fn order(a: &Val, b: &Val) -> std::cmp::Ordering {
    let both_numbers = (|| Some((parse_number(&a.display())?, parse_number(&b.display())?)))();
    match both_numbers {
        Some((x, y)) => x.total_cmp(&y),
        None => a.display().cmp(&b.display()),
    }
}

/// `value[i]`: 1-based; negative counts from the end.
fn item(value: &Val, i: f64) -> Result<Val> {
    let len = match value {
        Val::List(items) => items.len(),
        other => other.display().chars().count(),
    };
    let i = i.trunc() as i64;
    let index = if i < 0 { len as i64 + i } else { i - 1 };
    let index = usize::try_from(index)
        .ok()
        .filter(|&x| x < len)
        .ok_or_else(|| format!("there is no item {i}"))?;
    Ok(match value {
        Val::List(items) => items.get(index).cloned().unwrap_or(Val::text("")),
        other => Val::Text(
            other
                .display()
                .chars()
                .nth(index)
                .map(String::from)
                .unwrap_or_default(),
        ),
    })
}

// ---------------------------------------------------------------------------------------------
// Functions

struct Args(Vec<Val>);

impl Args {
    fn get(&self, i: usize) -> Result<&Val> {
        self.0.get(i).ok_or_else(|| "missing value".to_owned())
    }

    fn text(&self, i: usize) -> Result<String> {
        Ok(self.get(i)?.display())
    }

    fn opt_text(&self, i: usize) -> String {
        self.0.get(i).map(Val::display).unwrap_or_default()
    }

    fn number(&self, i: usize) -> Result<f64> {
        self.get(i)?.number()
    }

    /// A whole number, e.g. a count or position.
    fn int(&self, i: usize) -> Result<i64> {
        let n = self.number(i)?;
        if n.fract() != 0.0 || n.abs() > 1e12 {
            return Err(format!("{} is not a whole number", format_number(n)));
        }
        Ok(n as i64)
    }

    /// Numbers from all arguments, flattening lists.
    fn numbers(&self) -> Result<Vec<f64>> {
        let mut out = Vec::new();
        for v in &self.0 {
            match v {
                Val::List(items) => {
                    for item in items {
                        out.push(item.number()?);
                    }
                }
                v => out.push(v.number()?),
            }
        }
        Ok(out)
    }
}

fn call(index: usize, args: &[Node], env: &Env) -> Result<Val> {
    let name = FUNCTIONS.get(index).map_or("", |f| f.name);
    if name == "if" {
        let condition = eval(args.first().ok_or("missing condition")?, env)?;
        return match args.get(if condition.truthy() { 1 } else { 2 }) {
            Some(node) => eval(node, env),
            None => Ok(Val::text("")),
        };
    }
    let a = Args(args.iter().map(|n| eval(n, env)).collect::<Result<_>>()?);
    let chars = |s: &str| s.chars().collect::<Vec<_>>();
    let take = |s: &str, skip: usize, count: usize| s.chars().skip(skip).take(count).collect();
    let count = |n: i64| usize::try_from(n.max(0)).unwrap_or(0);
    Ok(match name {
        "isempty" => Val::Bool(!a.get(0)?.truthy()),
        "upper" => Val::Text(a.text(0)?.to_uppercase()),
        "lower" => Val::Text(a.text(0)?.to_lowercase()),
        "proper" => Val::Text(proper(&a.text(0)?)),
        "trim" => Val::text(a.text(0)?.trim()),
        "len" => Val::Num(match a.get(0)? {
            Val::List(items) => items.len(),
            v => v.display().chars().count(),
        } as f64),
        "left" => Val::Text(take(&a.text(0)?, 0, count(a.int(1)?))),
        "right" => {
            let s = chars(&a.text(0)?);
            let n = count(a.int(1)?).min(s.len());
            Val::Text(s[s.len() - n..].iter().collect())
        }
        "mid" => {
            let start = count(a.int(1)? - 1);
            let n = if a.0.len() > 2 {
                count(a.int(2)?)
            } else {
                usize::MAX
            };
            Val::Text(take(&a.text(0)?, start, n))
        }
        "replace" => {
            let find = a.text(1)?;
            let text = a.text(0)?;
            Val::Text(if find.is_empty() {
                text
            } else {
                text.replace(&find, &a.text(2)?)
            })
        }
        "contains" => Val::Bool(match a.get(0)? {
            Val::List(items) => {
                let needle = a.get(1)?;
                items.iter().any(|v| equal(v, needle))
            }
            v => v.display().contains(&a.text(1)?),
        }),
        "startswith" => Val::Bool(a.text(0)?.starts_with(&a.text(1)?)),
        "endswith" => Val::Bool(a.text(0)?.ends_with(&a.text(1)?)),
        "split" => {
            let (text, sep) = (a.text(0)?, a.text(1)?);
            Val::List(if sep.is_empty() {
                text.chars().map(|c| Val::Text(c.to_string())).collect()
            } else {
                text.split(sep.as_str()).map(Val::text).collect()
            })
        }
        "number" => Val::Num(
            parse_number(&a.text(0)?)
                .ok_or_else(|| format!("'{}' is not a number", a.opt_text(0)))?,
        ),
        "round" => {
            let digits = if a.0.len() > 1 {
                a.int(1)?.clamp(-12, 12)
            } else {
                0
            };
            let factor = 10f64.powi(digits as i32);
            Val::Num((a.number(0)? * factor).round() / factor)
        }
        "floor" => Val::Num(a.number(0)?.floor()),
        "ceil" => Val::Num(a.number(0)?.ceil()),
        "abs" => Val::Num(a.number(0)?.abs()),
        "min" | "max" => {
            let numbers = a.numbers()?;
            let pick = if name == "min" { f64::min } else { f64::max };
            Val::Num(numbers.into_iter().reduce(pick).ok_or("no numbers given")?)
        }
        "sum" => Val::Num(a.numbers()?.into_iter().sum()),
        "clipboard" => Val::text(env.clipboard),
        "today" => Val::Text(env.now.date().to_string()),
        "now" => Val::Text(
            When {
                date: env.now.date(),
                time: Some((env.now.hour(), env.now.minute(), 0)),
            }
            .to_string(),
        ),
        "dateadd" => {
            let when = When::from_val(a.get(0)?)?;
            let unit = Unit::parse(&a.opt_text(2))?;
            Val::Text(when.add(a.int(1)?, unit)?.to_string())
        }
        "datediff" => {
            let from = When::from_val(a.get(0)?)?;
            let to = When::from_val(a.get(1)?)?;
            Val::Num(from.diff(to, Unit::parse(&a.opt_text(2))?) as f64)
        }
        "dateformat" => {
            let when = When::from_val(a.get(0)?)?;
            let format = DateFormat::parse(&a.text(1)?)
                .map_err(|spec| format!("unknown date code '{spec}'"))?;
            let (h, m, s) = when.time.unwrap_or_default();
            let dt = DateTime::new(when.date, h, m, s).unwrap_or(DateTime::midnight(when.date));
            Val::Text(format.format(dt))
        }
        "count" => Val::Num(match a.get(0)? {
            Val::List(items) => items.len() as f64,
            v => f64::from(u8::from(v.truthy())),
        }),
        "join" => {
            let sep = if a.0.len() > 1 {
                a.text(1)?
            } else {
                ", ".to_owned()
            };
            Val::Text(match a.get(0)? {
                Val::List(items) => items
                    .iter()
                    .map(Val::display)
                    .collect::<Vec<_>>()
                    .join(&sep),
                v => v.display(),
            })
        }
        "testregex" => Val::Bool(regex(&a.text(1)?, &a.opt_text(2))?.is_match(&a.text(0)?)),
        "extractregex" => {
            let text = a.text(0)?;
            let re = regex(&a.text(1)?, &a.opt_text(2))?;
            let found = re
                .captures(&text)
                .and_then(|c| c.get(1).or_else(|| c.get(0)));
            Val::text(found.map_or("", |m| m.as_str()))
        }
        "replaceregex" => {
            let (text, with) = (a.text(0)?, a.text(2)?);
            let flags = a.opt_text(3);
            let re = regex(&a.text(1)?, &flags)?;
            Val::Text(if flags.contains('g') {
                re.replace_all(&text, with.as_str()).into_owned()
            } else {
                re.replace(&text, with.as_str()).into_owned()
            })
        }
        other => return Err(format!("unknown function '{other}'")),
    })
}

fn proper(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
        start = !c.is_alphanumeric() && c != '\'';
    }
    out
}

/// Flags: `i` ignores case, `s` lets `.` match line breaks, `m` makes `^`/`$` match at lines.
/// Patterns are size-limited so a snippet can't use much memory.
fn regex(pattern: &str, flags: &str) -> Result<Regex> {
    RegexBuilder::new(pattern)
        .case_insensitive(flags.contains('i'))
        .dot_matches_new_line(flags.contains('s'))
        .multi_line(flags.contains('m'))
        .size_limit(1 << 20)
        .dfa_size_limit(1 << 20)
        .build()
        .map_err(|e| {
            let detail = e.to_string();
            let last = detail.lines().last().unwrap_or("").trim();
            let last = last.strip_prefix("error: ").unwrap_or(last);
            format!("invalid pattern: {last}")
        })
}

// ---------------------------------------------------------------------------------------------
// Dates

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Minutes,
    Hours,
    Days,
    Weeks,
    Months,
    Years,
}

impl Unit {
    /// Empty means days.
    fn parse(s: &str) -> Result<Self> {
        Ok(match s.trim().to_lowercase().as_str() {
            "" | "d" | "day" | "days" => Self::Days,
            "w" | "week" | "weeks" => Self::Weeks,
            "month" | "months" => Self::Months,
            "y" | "year" | "years" => Self::Years,
            "h" | "hour" | "hours" => Self::Hours,
            "min" | "minute" | "minutes" => Self::Minutes,
            other => {
                return Err(format!(
                    "unknown unit '{other}' (use days, weeks, months, years, hours or minutes)"
                ));
            }
        })
    }
}

/// A date, with a time of day if it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct When {
    date: Date,
    time: Option<(u8, u8, u8)>,
}

impl When {
    /// `YYYY-MM-DD`, optionally followed by ` HH:MM` or ` HH:MM:SS` (or `T` instead of the
    /// space).
    fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let (date, time) = match s.find([' ', 'T']) {
            Some(i) => (&s[..i], Some(s[i + 1..].trim())),
            None => (s, None),
        };
        let date = Date::parse_iso(date)?;
        let time = match time {
            None => None,
            Some(t) => {
                let mut parts = t.split(':').map(|p| p.parse::<u8>().ok());
                let h = parts.next()??;
                let m = parts.next()??;
                let sec = parts.next().unwrap_or(Some(0))?;
                if parts.next().is_some() {
                    return None;
                }
                DateTime::new(date, h, m, sec)?;
                Some((h, m, sec))
            }
        };
        Some(Self { date, time })
    }

    fn from_val(v: &Val) -> Result<Self> {
        let s = v.display();
        Self::parse(&s).ok_or_else(|| format!("'{s}' is not a date (write it as YYYY-MM-DD)"))
    }

    fn minutes(self) -> i64 {
        let (h, m, _) = self.time.unwrap_or_default();
        self.date.days_since_epoch() * 1440 + i64::from(h) * 60 + i64::from(m)
    }

    fn add(self, n: i64, unit: Unit) -> Result<Self> {
        let out_of_range = || "the date is out of range".to_owned();
        let shift_minutes = |minutes: i64| -> Result<Self> {
            let total = self
                .minutes()
                .checked_add(minutes)
                .ok_or_else(out_of_range)?;
            let date =
                Date::from_days_since_epoch(total.div_euclid(1440)).ok_or_else(out_of_range)?;
            let rem = total.rem_euclid(1440);
            let sec = self.time.map_or(0, |t| t.2);
            Ok(Self {
                date,
                time: Some(((rem / 60) as u8, (rem % 60) as u8, sec)),
            })
        };
        let with_date = |date: Option<Date>| -> Result<Self> {
            Ok(Self {
                date: date.ok_or_else(out_of_range)?,
                time: self.time,
            })
        };
        match unit {
            Unit::Minutes => shift_minutes(n),
            Unit::Hours => shift_minutes(n.checked_mul(60).ok_or_else(out_of_range)?),
            Unit::Days => with_date(self.date.add_days(n)),
            Unit::Weeks => with_date(
                self.date
                    .add_days(n.checked_mul(7).ok_or_else(out_of_range)?),
            ),
            Unit::Months => with_date(self.date.add_months(n)),
            Unit::Years => with_date(
                self.date
                    .add_months(n.checked_mul(12).ok_or_else(out_of_range)?),
            ),
        }
    }

    /// Whole `unit`s from `self` to `to`, rounded towards zero.
    fn diff(self, to: Self, unit: Unit) -> i64 {
        let minutes = to.minutes() - self.minutes();
        match unit {
            Unit::Minutes => minutes,
            Unit::Hours => minutes / 60,
            Unit::Days => minutes / 1440,
            Unit::Weeks => minutes / (1440 * 7),
            Unit::Months | Unit::Years => {
                let index = |w: Self| i64::from(w.date.year()) * 12 + i64::from(w.date.month());
                let mut months = index(to) - index(self);
                let rest = |w: Self| (w.date.day(), w.time.unwrap_or_default());
                if months > 0 && rest(to) < rest(self) {
                    months -= 1;
                } else if months < 0 && rest(to) > rest(self) {
                    months += 1;
                }
                if unit == Unit::Years {
                    months / 12
                } else {
                    months
                }
            }
        }
    }
}

impl std::fmt::Display for When {
    /// The form [`When::parse`] reads; seconds only when they aren't zero.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.date)?;
        match self.time {
            Some((h, m, 0)) => write!(f, " {h:02}:{m:02}"),
            Some((h, m, s)) => write!(f, " {h:02}:{m:02}:{s:02}"),
            None => Ok(()),
        }
    }
}

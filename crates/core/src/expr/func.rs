//! The built-in functions formulas can call.

/// A built-in function. Names are matched case-insensitively.
#[derive(Debug)]
pub struct Function {
    pub name: &'static str,
    /// How to call it, e.g. `left(text, count)`.
    pub signature: &'static str,
    pub(crate) min: usize,
    pub(crate) max: usize,
}

const MANY: usize = usize::MAX;

macro_rules! functions {
    ($($name:literal $min:literal..$max:expr, $sig:literal;)*) => {
        /// Every built-in function.
        pub const FUNCTIONS: &[Function] = &[$(Function {
            name: $name,
            signature: $sig,
            min: $min,
            max: $max,
        }),*];
    };
}

functions! {
    "if" 2..3, "if(condition, then, otherwise)";
    "isempty" 1..1, "isempty(value)";
    "upper" 1..1, "upper(text)";
    "lower" 1..1, "lower(text)";
    "proper" 1..1, "proper(text)";
    "trim" 1..1, "trim(text)";
    "len" 1..1, "len(text or list)";
    "left" 2..2, "left(text, count)";
    "right" 2..2, "right(text, count)";
    "mid" 2..3, "mid(text, start, count)";
    "replace" 3..3, "replace(text, find, with)";
    "contains" 2..2, "contains(text or list, value)";
    "startswith" 2..2, "startswith(text, start)";
    "endswith" 2..2, "endswith(text, end)";
    "split" 2..2, "split(text, separator)";
    "clipboard" 0..0, "clipboard()";
    "number" 1..1, "number(text)";
    "round" 1..2, "round(number, decimals)";
    "floor" 1..1, "floor(number)";
    "ceil" 1..1, "ceil(number)";
    "abs" 1..1, "abs(number)";
    "min" 1..MANY, "min(a, b, …)";
    "max" 1..MANY, "max(a, b, …)";
    "sum" 1..MANY, "sum(a, b, …)";
    "today" 0..0, "today()";
    "now" 0..0, "now()";
    "dateadd" 2..3, "dateadd(date, amount, unit)";
    "datediff" 2..3, "datediff(from, to, unit)";
    "dateformat" 2..2, "dateformat(date, format)";
    "count" 1..1, "count(list)";
    "join" 1..2, "join(list, separator)";
    "testregex" 2..3, "testregex(text, pattern, flags)";
    "extractregex" 2..3, "extractregex(text, pattern, flags)";
    "replaceregex" 3..4, "replaceregex(text, pattern, with, flags)";
}

/// The index of the function called `name` (lower case).
pub(crate) fn lookup(name: &str) -> Option<usize> {
    FUNCTIONS.iter().position(|f| f.name == name)
}

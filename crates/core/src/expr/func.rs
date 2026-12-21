//! The built-in functions formulas can call, with the text the editor shows for them.

/// Groups for the editor's function picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Logic,
    Text,
    Numbers,
    Dates,
    Lists,
    Patterns,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Self::Logic,
        Self::Text,
        Self::Numbers,
        Self::Dates,
        Self::Lists,
        Self::Patterns,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Logic => "Logic",
            Self::Text => "Text",
            Self::Numbers => "Numbers",
            Self::Dates => "Dates",
            Self::Lists => "Lists",
            Self::Patterns => "Patterns",
        }
    }
}

/// A built-in function. Names are matched case-insensitively.
#[derive(Debug)]
pub struct Function {
    pub name: &'static str,
    /// How to call it, e.g. `left(text, count)`.
    pub signature: &'static str,
    pub summary: &'static str,
    pub example: &'static str,
    pub category: Category,
    pub(crate) min: usize,
    pub(crate) max: usize,
}

const MANY: usize = usize::MAX;

macro_rules! functions {
    ($($cat:ident $name:literal $min:literal..$max:expr, $sig:literal, $summary:literal, $example:literal;)*) => {
        /// Every built-in function, grouped by category.
        pub const FUNCTIONS: &[Function] = &[$(Function {
            name: $name,
            signature: $sig,
            summary: $summary,
            example: $example,
            category: Category::$cat,
            min: $min,
            max: $max,
        }),*];
    };
}

functions! {
    Logic "if" 2..3, "if(condition, then, otherwise)", "Picks a value by a condition.", "if(urgent, \"ASAP\", \"soon\")";
    Logic "isempty" 1..1, "isempty(value)", "Yes if the value is empty.", "isempty(notes)";
    Text "upper" 1..1, "upper(text)", "Upper case.", "upper(\"hi\") → HI";
    Text "lower" 1..1, "lower(text)", "Lower case.", "lower(\"Hi\") → hi";
    Text "proper" 1..1, "proper(text)", "Capitalises each word.", "proper(\"anna lee\") → Anna Lee";
    Text "trim" 1..1, "trim(text)", "Removes spaces at both ends.", "trim(\"  hi \") → hi";
    Text "len" 1..1, "len(text or list)", "Number of characters (or items).", "len(\"hello\") → 5";
    Text "left" 2..2, "left(text, count)", "The first characters.", "left(\"hello\", 2) → he";
    Text "right" 2..2, "right(text, count)", "The last characters.", "right(\"hello\", 3) → llo";
    Text "mid" 2..3, "mid(text, start, count)", "Characters from a position (1 is the first).", "mid(\"hello\", 2, 3) → ell";
    Text "replace" 3..3, "replace(text, find, with)", "Replaces every occurrence.", "replace(\"a-b\", \"-\", \"+\") → a+b";
    Text "contains" 2..2, "contains(text or list, value)", "Yes if the text has it (or the list includes it).", "contains(email, \"@\")";
    Text "startswith" 2..2, "startswith(text, start)", "Yes if the text starts with it.", "startswith(order, \"A-\")";
    Text "endswith" 2..2, "endswith(text, end)", "Yes if the text ends with it.", "endswith(email, \".dk\")";
    Text "split" 2..2, "split(text, separator)", "Splits text into a list.", "split(name, \" \")[1] → first word";
    Text "clipboard" 0..0, "clipboard()", "The text you last copied.", "trim(clipboard())";
    Numbers "number" 1..1, "number(text)", "Reads a number from text.", "number(\"12,5\") → 12.5";
    Numbers "round" 1..2, "round(number, decimals)", "Rounds, to whole numbers unless decimals are given.", "round(2.567, 1) → 2.6";
    Numbers "floor" 1..1, "floor(number)", "Rounds down.", "floor(2.7) → 2";
    Numbers "ceil" 1..1, "ceil(number)", "Rounds up.", "ceil(2.1) → 3";
    Numbers "abs" 1..1, "abs(number)", "Drops the minus sign.", "abs(-4) → 4";
    Numbers "min" 1..MANY, "min(a, b, …)", "The smallest number.", "min(3, 8) → 3";
    Numbers "max" 1..MANY, "max(a, b, …)", "The largest number.", "max(3, 8) → 8";
    Numbers "sum" 1..MANY, "sum(a, b, …)", "Adds numbers (and lists of numbers).", "sum(2, 3, 4) → 9";
    Dates "today" 0..0, "today()", "Today's date (YYYY-MM-DD).", "today() → 2026-12-21";
    Dates "now" 0..0, "now()", "The date and time now.", "now() → 2026-12-21 09:05";
    Dates "dateadd" 2..3, "dateadd(date, amount, unit)", "Moves a date. Units: days, weeks, months, years, hours, minutes.", "dateadd(today(), 2, \"weeks\")";
    Dates "datediff" 2..3, "datediff(from, to, unit)", "Whole units between two dates (days unless given).", "datediff(today(), deadline)";
    Dates "dateformat" 2..2, "dateformat(date, format)", "Writes a date with a format like %d/%m/%Y or %A.", "dateformat(today(), \"%A\") → Monday";
    Lists "count" 1..1, "count(list)", "Number of items.", "count(attendees)";
    Lists "join" 1..2, "join(list, separator)", "Joins items into text (\", \" unless given).", "join(attendees, \" and \")";
    Patterns "testregex" 2..3, "testregex(text, pattern, flags)", "Yes if the pattern matches. Flags: i ignores case.", "testregex(order, \"^A-\\d+$\")";
    Patterns "extractregex" 2..3, "extractregex(text, pattern, flags)", "The first match (or its first group in parentheses).", "extractregex(email, \"@(.+)\") → domain";
    Patterns "replaceregex" 3..4, "replaceregex(text, pattern, with, flags)", "Replaces the first match, or all with flag g. $1 inserts a group.", "replaceregex(phone, \"\\s\", \"\", \"g\")";
}

/// The index of the function called `name` (lower case).
pub(crate) fn lookup(name: &str) -> Option<usize> {
    FUNCTIONS.iter().position(|f| f.name == name)
}

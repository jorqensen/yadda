//! Platform-free snippet logic.
//!
//! # Placeholder grammar
//!
//! ```text
//! {{name}}                                      text field (default type)
//! {{name:text default="Bob" label="Name"}}      text field with default and form label
//! {{notes:multiline}}                           multi-line text
//! {{when:date format="%d/%m/%Y"}}               date picker (default format %Y-%m-%d)
//! {{tone:select options="Formal|Casual"}}       dropdown, optional default="Casual"
//! {{tags:multi options="A|B|C" default="A|C"}}  multiple choice, optional separator=", "
//! {{urgent:toggle label="Urgent?"}}             yes/no checkbox, optional default=yes;
//!                                               inserts nothing itself
//! {{@date format="%d/%m/%Y"}}                   current date (default %Y-%m-%d)
//! {{@date add="7 days"}}                        a week from now
//! {{@time}}                                     current time (default %H:%M)
//! {{@clipboard}}                                clipboard text
//! {{@clipboard trim=yes case=upper}}            the same, changed on the way in
//! {{@cursor}}                                   caret position after inserting (at most one)
//! {{= upper(name)}}                             a formula's result (see [`expr`])
//! {{#if tone = "Formal"}}…{{#elif …}}…{{#else}}…{{/if}}
//!                                               conditional text; blocks nest
//! \{{                                           literal "{{"
//! ```
//!
//! - A tag sits on one line. Whitespace inside it is allowed: `{{ name }}`.
//! - Names start with a letter or `_`, then letters, digits, `_` or `-`. Unicode letters are
//!   fine: `{{navn}}`. Formulas can't read names containing `-`.
//! - Attribute values are `"quoted"` (escapes `\"`, `\\`, `\n`) or bare up to whitespace or
//!   `}`, e.g. `format=%H:%M`.
//! - In `options` and multi `default`, `|` separates items, `\|` is a literal pipe, and items
//!   are trimmed.
//! - Backslashes are only special in a run right before `{{`: each pair becomes one
//!   backslash, and an odd one out makes the `{{` literal. `\\{{x}}` is a backslash
//!   followed by the field `x`.
//! - A field used more than once is filled once. Later uses must be bare `{{name}}`,
//!   except that a date field may add `format=`.
//! - Formulas may read any field of the snippet, wherever it's defined.
//! - A condition that fills whole lines (`{{#if}}` starts one, `{{/if}}` ends one) takes them
//!   with it when it inserts nothing, and one of the blank lines around it. So does a field,
//!   a formula or `{{@clipboard}}` alone on its line.
//! - A condition inside a line that inserts nothing takes one of the spaces around it with it,
//!   so `a {{#if x}}b{{/if}} c` is `a c`.
//! - A tag that inserts nothing (`#if`, `#elif`, `#else`, `/if`, a toggle) alone on its
//!   line removes that line, line break included.
//! - A field's tag can say how the answer is written there, without affecting other places:
//!   `case` (`upper`, `lower`, `title` or `sentence`) for text and choices, `trim=yes` and
//!   `max=10` (characters) for text, `oneline=yes` and `bullets=yes` (each line starts with
//!   `- `) for multi-line text, `add` for dates (`"7 days"`, `"-2 weeks"`; also `workdays`,
//!   `months` and `years`), and `format` for a later use of a date:
//!   `{{name}} … {{name case=upper}}`. The clipboard takes the same as multi-line text.
//!   They're applied in the order trim, oneline, max, case, bullets, however they're written.
//!   Formulas read the plain answer.
//! - Unknown types, built-ins, attributes, fields and functions are errors.
//! - Date formats are strftime-style: `%Y %y %m %d %e %H %I %M %S %p %A %a %B %b %j %%`.

mod blocks;
mod date;
mod error;
pub mod expr;
mod fuzzy;
mod options;
mod parse;
mod style;
mod template;
mod text;
mod write;

pub use blocks::{Block, blocks};
pub use date::{Date, DateFormat, DateTime};
pub use error::{ParseError, ParseErrorKind};
pub use fuzzy::{Match, Snippet, search};
pub use options::{
    lift_options, option_fields, parse_with, reads, tags_with, uses_option, with_options,
};
pub use parse::{defines_field, parse, settle, tags};
pub use style::{Shift, ShiftUnit, Style, TextCase};
pub use template::{Context, Field, FieldKind, Rendered, Tag, TagKind, Template, Value, Values};
pub use text::caret_steps;
pub use write::field_name;

#[cfg(test)]
mod tests;

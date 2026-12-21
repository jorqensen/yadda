//! Formulas: the small expression language used by `{{= …}}` and `{{#if …}}`.
//!
//! ```text
//! "text" 'text' 12 3.5 yes no [1, 2]     literals (yes/no also as true/false)
//! name                                   a field's value
//! + - * / %                              arithmetic (+ joins text that isn't a number)
//! &                                      joins text
//! = <> < > <= >=                         comparisons (also == and !=)
//! and or not                             logic (also && || !)
//! f(a, b)   list[1]                      function calls, 1-based indexing
//! ```
//!
//! Field values: text fields are text, dates are `YYYY-MM-DD` text, a dropdown is its chosen
//! option, multiple choice is a list, a toggle is yes/no.
//!
//! In conditions, empty text, 0, `no` and empty lists are false: `{{#if notes}}` means
//! "notes was filled in". Text comparisons are exact; numbers compare as numbers.

mod eval;
mod func;
mod rule;
mod syntax;

pub(crate) use eval::{Env, Val};
pub use func::{Category, FUNCTIONS, Function};
pub use rule::{Condition, Rule, RuleOp};
pub use syntax::{Expr, ExprError};

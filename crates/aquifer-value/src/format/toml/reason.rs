//! The kind of a TOML syntax error, named without quoting the document.
//!
//! `toml`'s message is the parser's description, then `, expected …`; a description that comes
//! from a serde type instead, such as `invalid type: integer `…``, quotes the value. A reason
//! is therefore only ever one of the fixed descriptions below: a message whose description is
//! not on the list has no reason, and its text is never reported.

/// The descriptions `toml` and `toml_parser` give a syntax error, none of which holds document
/// text.
const REASONS: &[&str] = &[
    "`_` may only go between digits",
    "cannot extend value of type array with a dotted key",
    "cannot extend value of type inline table with a dotted key",
    "cannot recurse further; max recursion depth met",
    "carriage return must be followed by newline",
    "duplicate key",
    "extra `=`",
    "extra assignment between key-value pairs",
    "extra comma in array",
    "extra comma in inline table",
    "floating-point number overflowed",
    "integer number overflowed",
    "integers with a radix cannot be signed",
    "invalid basic string",
    "invalid binary number",
    "invalid boolean",
    "invalid comment character",
    "invalid date-time",
    "invalid float",
    "invalid hexadecimal number",
    "invalid inline table element",
    "invalid integer number",
    "invalid key-value pair",
    "invalid literal string",
    "invalid multi-line basic string",
    "invalid multi-line literal string",
    "invalid octal number",
    "invalid string",
    "invalid unquoted key",
    "invalid value",
    "key with no value",
    "keys cannot be multi-line basic strings",
    "keys cannot be multi-line literal strings",
    "missing array opening",
    "missing assignment between key-value pairs",
    "missing comma between array elements",
    "missing comma between key-value pairs",
    "missing comment start",
    "missing escaped value",
    "missing inline table opening",
    "missing key for inline table element",
    "missing opening quote",
    "missing table open",
    "missing value",
    "missing value for key",
    "radix must be lowercase",
    "redundant integer number prefix",
    "redundant numeric sign",
    "string values must be quoted",
    "too few unicode value digits",
    "unclosed array",
    "unclosed array table",
    "unclosed inline table",
    "unclosed table",
    "unexpected `=` in array",
    "unexpected content",
    "unexpected content between comment and newline",
    "unexpected key or value",
    "unexpected leading zero",
    "unexpected sign",
    "unquoted keys cannot be empty",
];

/// The fixed reason for `toml`'s error `message`, or `None` when its description is not one
/// of the known ones.
pub(super) fn known(message: &str) -> Option<&'static str> {
    let description = message.split(", expected ").next().unwrap_or(message);

    REASONS.iter().copied().find(|known| *known == description)
}

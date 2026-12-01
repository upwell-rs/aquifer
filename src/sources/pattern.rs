//! How a name becomes a file next to a base: a template over `{base}` and `{name}`.

use std::path::PathBuf;

/// A parsed file pattern such as `"{base}-{name}"`. Extensions come from the formats, never
/// from the pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FilePattern {
    segments: Vec<Segment>,
}

/// One piece of a pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Segment {
    Literal(String),
    Base,
    Name,
}

/// Why a template is not a file pattern. Positions count characters from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PatternError {
    /// `{name}` does not appear.
    #[error("a file pattern needs `{{name}}` exactly once")]
    MissingName,
    /// `{name}` appears more than once.
    #[error("a file pattern may contain `{{name}}` only once")]
    RepeatedName,
    /// A placeholder other than `{base}` and `{name}`.
    #[error("unknown placeholder at character {position}: only `{{base}}` and `{{name}}` exist")]
    UnknownPlaceholder { position: usize },
    /// A `{` without its `}`, or a lone `}`.
    #[error("unmatched brace at character {position}: write `{{{{` or `}}}}` for a literal brace")]
    UnmatchedBrace { position: usize },
    /// The template starts at the file system root.
    #[error("a file pattern must be relative")]
    Absolute,
    /// A `.` or `..` segment.
    #[error("a file pattern may not contain a `.` or `..` segment")]
    DotSegment,
    /// Two `/` in a row, or a trailing `/`.
    #[error("a file pattern may not contain an empty segment")]
    EmptySegment,
    /// The template ends with `.`, which would double the extension's dot.
    #[error("a file pattern may not end with `.`")]
    TrailingDot,
}

/// A name that is not a valid file name: it must match `[A-Za-z0-9_-][A-Za-z0-9_.-]*`. The
/// error names the position, never the name, since names may come from the environment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid name: character {position} is not allowed there")]
pub(crate) struct InvalidName {
    /// The first offending character, counted from 0; 0 for an empty name.
    pub(crate) position: usize,
}

impl FilePattern {
    /// Parses `template`.
    pub(crate) fn new(template: &str) -> Result<Self, PatternError> {
        let segments = parse(template)?;

        match segments
            .iter()
            .filter(|segment| **segment == Segment::Name)
            .count()
        {
            0 => return Err(PatternError::MissingName),
            1 => {}
            _ => return Err(PatternError::RepeatedName),
        }

        check_path(&segments)?;

        Ok(Self { segments })
    }

    /// The file stem for `name`, relative to the base's directory and without an extension.
    pub(crate) fn stem(&self, base: &str, name: &str) -> Result<PathBuf, InvalidName> {
        check_name(name)?;

        let stem: String = self
            .segments
            .iter()
            .map(|segment| match segment {
                Segment::Literal(text) => text.as_str(),
                Segment::Base => base,
                Segment::Name => name,
            })
            .collect();

        Ok(PathBuf::from(stem))
    }
}

/// Splits `template` into literals and placeholders, unescaping `{{` and `}}`.
fn parse(template: &str) -> Result<Vec<Segment>, PatternError> {
    let chars: Vec<char> = template.chars().collect();
    let mut segments = Vec::new();
    let mut literal = String::new();
    let mut index = 0;

    while let Some(&current) = chars.get(index) {
        let next = chars.get(index + 1).copied();

        match (current, next) {
            ('{', Some('{')) | ('}', Some('}')) => {
                literal.push(current);
                index += 2;
            }

            ('{', _) => {
                let close = chars[index..]
                    .iter()
                    .position(|&c| c == '}')
                    .ok_or(PatternError::UnmatchedBrace { position: index })?;
                let placeholder: String = chars[index + 1..index + close].iter().collect();
                let segment = match placeholder.as_str() {
                    "base" => Segment::Base,
                    "name" => Segment::Name,
                    _ => return Err(PatternError::UnknownPlaceholder { position: index }),
                };

                if !literal.is_empty() {
                    segments.push(Segment::Literal(std::mem::take(&mut literal)));
                }

                segments.push(segment);
                index += close + 1;
            }

            ('}', _) => return Err(PatternError::UnmatchedBrace { position: index }),

            _ => {
                literal.push(current);
                index += 1;
            }
        }
    }

    if !literal.is_empty() {
        segments.push(Segment::Literal(literal));
    }

    Ok(segments)
}

/// Rejects templates that could leave the base's directory or build a malformed file name. A
/// placeholder counts as a plain, non-empty name, since names are checked on their own.
fn check_path(segments: &[Segment]) -> Result<(), PatternError> {
    let skeleton: String = segments
        .iter()
        .map(|segment| match segment {
            Segment::Literal(text) => text.as_str(),
            Segment::Base | Segment::Name => "x",
        })
        .collect();

    if skeleton.starts_with('/') {
        return Err(PatternError::Absolute);
    }

    for part in skeleton.split('/') {
        match part {
            "" => return Err(PatternError::EmptySegment),
            "." | ".." => return Err(PatternError::DotSegment),
            _ => {}
        }
    }

    if skeleton.ends_with('.') {
        return Err(PatternError::TrailingDot);
    }

    Ok(())
}

/// Checks `name` against `[A-Za-z0-9_-][A-Za-z0-9_.-]*`.
fn check_name(name: &str) -> Result<(), InvalidName> {
    let mut chars = name.chars().enumerate();
    let starts_well = chars
        .next()
        .is_some_and(|(_, c)| c.is_ascii_alphanumeric() || c == '_' || c == '-');

    if !starts_well {
        return Err(InvalidName { position: 0 });
    }

    for (position, c) in chars {
        if !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) {
            return Err(InvalidName { position });
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests;

//! vetter's collected errors as aquifer's [`Invalid`], for `#[config(validate)]` output.

use vetter::{Constraint, ErrorSet, ValidationError, ValidationErrors};

use super::Invalid;

/// One violation per vetter error, in vetter's order: its path, its rule, and its kind with
/// the constraint it broke, which is vetter's `Display` without the path. Neither holds the
/// value.
pub fn invalid_from_vetter<E: ErrorSet>(errors: ValidationErrors<E>) -> Invalid {
    let mut invalid = Invalid::new();

    for error in &errors {
        invalid.push(error.path().to_string(), error.rule(), message(error));
    }

    invalid
}

/// What `error` broke, such as `value out of range (between 1 and 65535)`.
fn message<E: ErrorSet>(error: &ValidationError<E>) -> String {
    let kind = error.kind();

    match error.constraint() {
        Some(Constraint::Opaque) | None => kind.to_string(),
        Some(constraint) => format!("{kind} ({constraint})"),
    }
}

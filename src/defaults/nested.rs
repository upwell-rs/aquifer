//! How a `#[config(nested)]` field's type reaches its config section's [`DefaultSpec`]:
//! directly, or through `Arc`, `Box` and `Option`.
//!
//! The derive emits `<FieldType as NestedDefaults<_>>::SPEC`. The marker parameter is what
//! lets `T`, `Box<T>` and the others each have an impl: a blanket impl for every
//! `ConfigProperties` type would otherwise overlap the `Box<T>` impl, since `Box` is
//! `#[fundamental]` and a downstream crate may implement `ConfigProperties` for a
//! `Box<Local>`. Inference picks the one marker whose impl applies.

use std::marker::PhantomData;
use std::sync::Arc;

use super::DefaultSpec;
use crate::ConfigProperties;

/// A field type holding a config section, and the section's defaults.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a config section, so `#[config(nested)]` cannot fill its defaults",
    label = "expected a `ConfigProperties` type, optionally in `Arc`, `Box` or `Option`"
)]
pub trait NestedDefaults<Via> {
    /// The section's [`ConfigProperties::DEFAULTS`].
    const SPEC: &'static DefaultSpec;

    /// Whether an absent section stays absent (an `Option` somewhere on the way to it).
    const OPTIONAL: bool;
}

/// The field type is the config section itself.
pub enum Direct {}

/// The field type holds the section in a smart pointer.
pub struct Pointer<Via>(PhantomData<Via>);

/// The field type holds the section in an `Option`.
pub struct Optional<Via>(PhantomData<Via>);

impl<T: ConfigProperties> NestedDefaults<Direct> for T {
    const SPEC: &'static DefaultSpec = &T::DEFAULTS;
    const OPTIONAL: bool = false;
}

impl<T: NestedDefaults<Via>, Via> NestedDefaults<Pointer<Via>> for Arc<T> {
    const SPEC: &'static DefaultSpec = T::SPEC;
    const OPTIONAL: bool = T::OPTIONAL;
}

impl<T: NestedDefaults<Via>, Via> NestedDefaults<Pointer<Via>> for Box<T> {
    const SPEC: &'static DefaultSpec = T::SPEC;
    const OPTIONAL: bool = T::OPTIONAL;
}

impl<T: NestedDefaults<Via>, Via> NestedDefaults<Optional<Via>> for Option<T> {
    const SPEC: &'static DefaultSpec = T::SPEC;
    const OPTIONAL: bool = true;
}

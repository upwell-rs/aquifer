//! A parsed tree as the tokens of an equal `StaticValue`, valid in a `const` initializer.
//!
//! Strings are emitted as their `ConfigStr::to_source` text, which `StaticValue::to_value` parses
//! back into an equal string. Numbers are emitted exactly: a negative one as `-` before its
//! magnitude, a finite float in Rust's shortest round-trip form, and the float specials as the
//! `f64` constants.

use aquifer_value::ConfigValue;
use proc_macro2::{Literal, TokenStream};
use quote::quote;

use crate::root::Root;

/// Emits `StaticValue` tokens under one crate root.
pub(super) struct Emitter {
    static_value: TokenStream,
}

impl Emitter {
    pub(super) fn new(root: &Root) -> Self {
        Self {
            static_value: root.path("StaticValue"),
        }
    }

    /// `StaticValue::Table(&[..])` of `entries`, in order.
    pub(super) fn table(&self, entries: &[(String, ConfigValue)]) -> TokenStream {
        let static_value = &self.static_value;
        let entries = entries.iter().map(|(key, value)| {
            let value = self.value(value);

            quote!((#key, #value))
        });

        quote!(#static_value::Table(&[#(#entries),*]))
    }

    /// The `StaticValue` of `value`.
    pub(super) fn value(&self, value: &ConfigValue) -> TokenStream {
        let static_value = &self.static_value;

        match value {
            ConfigValue::Null => quote!(#static_value::Null),
            ConfigValue::Bool(value) => quote!(#static_value::Bool(#value)),
            ConfigValue::Int(value) => {
                let value = int(*value);

                quote!(#static_value::Int(#value))
            }
            ConfigValue::Float(value) => {
                let value = float(*value);

                quote!(#static_value::Float(#value))
            }
            ConfigValue::Str(value) => {
                let source = value.to_source();

                quote!(#static_value::Str(#source))
            }
            ConfigValue::Array(items) => {
                let items = items.iter().map(|item| self.value(item));

                quote!(#static_value::Array(&[#(#items),*]))
            }
            ConfigValue::Table(entries) => self.table(entries),
        }
    }
}

/// An `i128` expression: the magnitude as a literal, after `-` when negative, so `i128::MIN`
/// is written too.
fn int(value: i128) -> TokenStream {
    let magnitude = Literal::u128_unsuffixed(value.unsigned_abs());

    if value < 0 {
        quote!(-#magnitude)
    } else {
        quote!(#magnitude)
    }
}

/// An `f64` expression of exactly `value`: the `f64` constants for the specials, and otherwise
/// the magnitude in its shortest round-trip form, after `-` when the sign bit is set, so `-0.0`
/// keeps its sign.
fn float(value: f64) -> TokenStream {
    if value.is_nan() {
        return quote!(::core::primitive::f64::NAN);
    }

    if value.is_infinite() {
        return if value > 0.0 {
            quote!(::core::primitive::f64::INFINITY)
        } else {
            quote!(::core::primitive::f64::NEG_INFINITY)
        };
    }

    let magnitude = Literal::f64_suffixed(value.abs());

    if value.is_sign_negative() {
        quote!(-#magnitude)
    } else {
        quote!(#magnitude)
    }
}

//! `defaults!("path" [, format = Name] [, crate = path])`: a base config file read and parsed at
//! compile time with `aquifer-value`, the code aquifer reads files with at runtime, and emitted
//! as a `Defaults` over a static tree.
//!
//! Every error is spanned on the path literal, or on the name `format = ..` gives, and never
//! quotes the file's text.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use aquifer_value::format::{Enabled, parse_by_id};
use aquifer_value::{ConfigValue, ParseError, ParseErrorKind};
use proc_macro2::TokenStream;
use quote::quote;
use syn::parse::{Parse, ParseStream, Parser};
use syn::{Ident, LitStr, Token};

use crate::root::Root;
use format::Chosen;

mod emit;
mod format;

/// The macro's arguments: the file's path, relative to the invoking crate's manifest
/// directory, then an optional `format = Name` and `crate = path`.
pub(crate) struct DefaultsArgs {
    path: LitStr,
    format: Option<Ident>,
    krate: Option<syn::Path>,
}

impl Parse for DefaultsArgs {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut args = Self {
            path: input.parse()?,
            format: None,
            krate: None,
        };

        if input.is_empty() {
            return Ok(args);
        }

        input.parse::<Token![,]>()?;

        let rest: TokenStream = input.parse()?;

        syn::meta::parser(|meta| {
            if meta.path.is_ident("format") {
                set_once(&meta, &mut args.format)
            } else if meta.path.is_ident("crate") {
                set_once(&meta, &mut args.krate)
            } else {
                Err(meta.error("expected `format = Name` or `crate = path`"))
            }
        })
        .parse2(rest)?;

        Ok(args)
    }
}

/// Reads the value of `meta` into `slot`, rejecting a key given twice.
fn set_once<T: Parse>(
    meta: &syn::meta::ParseNestedMeta<'_>,
    slot: &mut Option<T>,
) -> syn::Result<()> {
    if slot.is_some() {
        return Err(meta.error("this key is already set"));
    }

    *slot = Some(meta.value()?.parse()?);

    Ok(())
}

/// The `Defaults` expression for `args`, reading the file relative to `manifest_dir`.
///
/// The format is chosen before the file is read, so an unknown extension or a format whose
/// feature is off is reported whether or not the file exists.
pub(crate) fn expand(args: DefaultsArgs, manifest_dir: &Path) -> syn::Result<TokenStream> {
    let relative = args.path.value();
    let chosen = match &args.format {
        Some(name) => format::by_name(name)?,
        None => format::by_extension(&args.path, &relative)?,
    };
    let file = manifest_dir.join(&relative);
    let label = label(&relative);
    let text = read(&args.path, &relative, &file)?;
    let entries = parse_table(&args.path, &label, chosen, &text)?;
    let Some(absolute) = file.to_str() else {
        return Err(error(&args.path, "the file's path is not valid UTF-8"));
    };
    let root = Root::new(args.krate);
    let defaults = root.path("Defaults");
    let static_value = root.path("StaticValue");
    let tree = emit::Emitter::new(&root).table(&entries);

    Ok(quote! {
        {
            const _: &[u8] = ::core::include_bytes!(#absolute);
            const TREE: &#static_value = &#tree;

            #defaults::from_static(#label, TREE)
        }
    })
}

/// The file name the defaults are labelled with, or the path as written when it has none.
fn label(relative: &str) -> String {
    Path::new(relative)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(relative)
        .to_string()
}

/// The file's text, or an error naming the path as written and why it could not be read.
fn read(path: &LitStr, relative: &str, file: &Path) -> syn::Result<String> {
    fs::read_to_string(file).map_err(|cause| {
        let why = match cause.kind() {
            ErrorKind::InvalidData => "it is not valid UTF-8".to_string(),
            kind => kind.to_string(),
        };

        error(
            path,
            &format!("cannot read '{relative}' (relative to CARGO_MANIFEST_DIR): {why}"),
        )
    })
}

/// The top-level entries of `text` parsed with the chosen format. A syntax error, a malformed
/// placeholder and a top level that is not a table are errors naming the file.
fn parse_table(
    path: &LitStr,
    label: &str,
    chosen: Chosen,
    text: &str,
) -> syn::Result<Vec<(String, ConfigValue)>> {
    let parsed = parse_by_id::<Enabled>(chosen.id(), text)
        .ok_or_else(|| error(path, &chosen.not_compiled()))?
        .map_err(|cause| error(path, &parse_message(label, &cause)))?;

    match parsed {
        ConfigValue::Table(entries) => Ok(entries),
        _ => Err(error(
            path,
            &format!("{label}: the top level of the base defaults must be a table"),
        )),
    }
}

/// `file:line:column: format syntax error: reason` for a located syntax error, and the file
/// before the error's own message, which names the key of a bad placeholder, otherwise.
fn parse_message(label: &str, cause: &ParseError) -> String {
    let ParseErrorKind::Syntax(syntax) = cause.kind() else {
        return format!("{label}: {cause}");
    };
    let Some(at) = syntax.location() else {
        return format!("{label}: {syntax}");
    };
    let mut message = format!(
        "{label}:{}:{}: {} syntax error",
        at.line,
        at.column,
        syntax.format()
    );

    if let Some(reason) = syntax.reason() {
        message.push_str(": ");
        message.push_str(reason);
    }

    message
}

/// An error spanned on the path literal.
fn error(path: &LitStr, message: &str) -> syn::Error {
    syn::Error::new(path.span(), message)
}

#[cfg(test)]
mod tests;

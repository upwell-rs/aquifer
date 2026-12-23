//! Which built-in format parses the file: named with `format = Name`, or the one of
//! `aquifer_value::format::Enabled` that reads its extension, so `.json` is read here exactly
//! as at runtime: by `Json5` when `json5` is on, or else by `SonicJson` ahead of `Json`.

use std::path::Path;

use aquifer_value::format::{Enabled, FormatId, FormatSet, Key};
use syn::{Ident, LitStr};

/// A built-in format: its name in `format = Name`, its id, the extensions it claims, the
/// feature that compiles it, and whether that feature is on in this crate, which forwards it to
/// `aquifer-value`.
struct Builtin {
    name: &'static str,
    id: &'static str,
    extensions: &'static [&'static str],
    feature: &'static str,
    compiled: bool,
}

/// Every built-in format, whether or not its feature is on.
const BUILTINS: [Builtin; 6] = [
    Builtin {
        name: "Toml",
        id: "toml",
        extensions: &["toml"],
        feature: "toml",
        compiled: cfg!(feature = "toml"),
    },
    Builtin {
        name: "Yaml",
        id: "yaml",
        extensions: &["yaml", "yml"],
        feature: "yaml",
        compiled: cfg!(feature = "yaml"),
    },
    Builtin {
        name: "SonicJson",
        id: "sonic-json",
        extensions: &["json"],
        feature: "sonic-rs",
        compiled: cfg!(feature = "sonic-rs"),
    },
    Builtin {
        name: "Json",
        id: "json",
        extensions: &["json"],
        feature: "json",
        compiled: cfg!(feature = "json"),
    },
    Builtin {
        name: "Json5",
        id: "json5",
        extensions: &["json5", "json"],
        feature: "json5",
        compiled: cfg!(feature = "json5"),
    },
    Builtin {
        name: "Ron",
        id: "ron",
        extensions: &["ron"],
        feature: "ron",
        compiled: cfg!(feature = "ron"),
    },
];

/// The format chosen to parse the file.
#[derive(Clone, Copy)]
pub(super) struct Chosen {
    id: FormatId,
    feature: &'static str,
}

impl Chosen {
    /// The chosen format's id, which `parse_by_id::<Enabled>` parses with.
    pub(super) fn id(self) -> FormatId {
        self.id
    }

    /// Why the chosen format cannot parse: its feature is off.
    pub(super) fn not_compiled(self) -> String {
        format!(
            "the `{}` format needs aquifer's `{}` feature",
            self.id, self.feature
        )
    }
}

/// The format `format = name` names. An unknown name is an error on the name, and so is a
/// format whose feature is off.
pub(super) fn by_name(name: &Ident) -> syn::Result<Chosen> {
    let Some(builtin) = BUILTINS.iter().find(|builtin| name == builtin.name) else {
        return Err(syn::Error::new_spanned(
            name,
            format!("unknown format; expected one of {}", names()),
        ));
    };
    let chosen = Chosen {
        id: FormatId::new(builtin.id),
        feature: builtin.feature,
    };

    if !builtin.compiled {
        return Err(syn::Error::new_spanned(name, chosen.not_compiled()));
    }

    Ok(chosen)
}

/// The compiled-in format that reads the file's extension. An extension no built-in format
/// claims is an error saying how to name one, and one whose formats' features are off is an
/// error naming those features.
pub(super) fn by_extension(path: &LitStr, relative: &str) -> syn::Result<Chosen> {
    let Some(extension) = Path::new(relative)
        .extension()
        .and_then(|extension| extension.to_str())
    else {
        return Err(syn::Error::new(
            path.span(),
            format!(
                "the file has no extension to choose its format by; name one with `format = ..`: {}",
                names()
            ),
        ));
    };

    let reader = Enabled::find_reader(Key::Extension(extension)).and_then(Enabled::id);

    if let Some(id) = reader {
        let feature = BUILTINS
            .iter()
            .find(|builtin| builtin.id == id.as_str())
            .map_or("", |builtin| builtin.feature);

        return Ok(Chosen { id, feature });
    }

    let features: Vec<String> = BUILTINS
        .iter()
        .filter(|builtin| builtin.extensions.contains(&extension))
        .map(|builtin| format!("`{}`", builtin.feature))
        .collect();
    let message = if features.is_empty() {
        format!(
            "no built-in format reads `.{extension}` files; name one with `format = ..` ({}), \
             or parse a custom format at runtime with `Defaults::parse`",
            names()
        )
    } else {
        format!(
            "`.{extension}` files need aquifer's {} feature",
            features.join(" or ")
        )
    };

    Err(syn::Error::new(path.span(), message))
}

/// The names `format = ..` accepts.
fn names() -> String {
    BUILTINS
        .iter()
        .map(|builtin| format!("`{}`", builtin.name))
        .collect::<Vec<_>>()
        .join(", ")
}

//! A writer's error can quote the value it was writing, so no [`RenderError`] keeps or prints it,
//! whichever built-in format was writing.

use std::error::Error;
use std::io;
use std::marker::PhantomData;

use serde::Serialize;
use upwell_format::Encode;

use super::fixtures::{str, table};
use crate::format::render::node::Node;
use crate::format::render::writer::render_as;
use crate::format::{Format, FormatError, FormatId, RenderError, RenderErrorKind};

const SECRET: &str = "s3cr3t";

/// `F`'s identity and limits, with a writer that fails quoting all that `F` would have written.
struct Quoting<F>(PhantomData<F>);

impl<F: Format> Format for Quoting<F> {
    const ID: FormatId = F::ID;
    const LIMITS: upwell_format::Limits = F::LIMITS;
}

impl<T: Serialize + ?Sized, F: Encode<T>> Encode<T> for Quoting<F> {
    fn encode(value: &T) -> Result<Vec<u8>, FormatError> {
        let written = F::encode(value)?;
        let quoted = String::from_utf8_lossy(&written).into_owned();

        assert!(quoted.contains(SECRET), "the error must quote the secret");

        Err(FormatError::data(F::ID).with_source(io::Error::other(quoted)))
    }
}

fn assert_drops_the_writer_error<F>()
where
    F: Format,
    Quoting<F>: for<'a> Encode<Node<'a>>,
{
    let tree = table(vec![("token", str(SECRET))]);

    let error: RenderError = render_as::<Quoting<F>>(&tree).expect_err("the writer fails");

    assert_eq!(error.format(), F::ID);
    assert_eq!(error.path(), "");
    assert!(matches!(error.kind(), RenderErrorKind::Unsupported(_)));
    assert!(error.source().is_none(), "{}: {error:?}", F::ID);
    assert!(!format!("{error} {error:?}").contains(SECRET), "{}", F::ID);
}

#[test]
fn a_built_in_writer_error_is_never_kept_or_printed() {
    #[cfg(feature = "toml")]
    assert_drops_the_writer_error::<crate::Toml>();
    #[cfg(feature = "yaml")]
    assert_drops_the_writer_error::<crate::Yaml>();
    #[cfg(feature = "json")]
    assert_drops_the_writer_error::<crate::Json>();
    #[cfg(feature = "sonic-rs")]
    assert_drops_the_writer_error::<crate::SonicJson>();
    #[cfg(feature = "json5")]
    assert_drops_the_writer_error::<crate::Json5>();
    #[cfg(feature = "ron")]
    assert_drops_the_writer_error::<crate::Ron>();
}

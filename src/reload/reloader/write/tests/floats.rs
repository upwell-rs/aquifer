//! Long floats in a JSON file that `Json` reads: exact with `float_roundtrip`, and never saved as
//! another number without it.

use tempfile::TempDir;

use super::{reloader, text};
use crate::Json;
use crate::sources::File;
use crate::sources::tests::write;
use crate::write::WriteErrorKind;

/// A float `serde_json` reads one bit off without its `float_roundtrip`.
const RATIO: f64 = 0.945_270_695_553_922_3;

const DOCUMENT: &str = "{\"ratio\": 0.5}\n";

// Holds whether or not another crate in the build turns `serde_json`'s feature on.
#[test]
fn a_long_float_is_saved_exactly_or_not_at_all() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config.json", DOCUMENT);
    let reloader = reloader::<Json>(File::new(&path, Json).writable());

    let saved = reloader.edit_file(|file| file.set("ratio", &RATIO));

    let committed = reloader.get::<f64>("ratio").expect("the committed tree");

    match saved {
        Ok(_) => assert_eq!(committed.to_bits(), RATIO.to_bits()),
        Err(error) => {
            assert!(matches!(error.kind(), WriteErrorKind::Verify { .. }));
            assert_eq!(text(&path), DOCUMENT);
            assert_eq!(committed.to_bits(), 0.5_f64.to_bits());
        }
    }
}

#[cfg(feature = "float_roundtrip")]
#[test]
fn a_long_float_set_in_a_json_file_reads_back_bit_for_bit() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(dir.path(), "config.json", DOCUMENT);
    let reloader = reloader::<Json>(File::new(&path, Json).writable());

    reloader
        .edit_file(|file| file.set("ratio", &RATIO))
        .expect("the edit commits");

    let committed = reloader.get::<f64>("ratio").expect("the committed tree");

    assert_eq!(committed.to_bits(), RATIO.to_bits());
    assert_eq!(text(&path), "{\"ratio\": 0.9452706955539223}\n");
}

#[cfg(feature = "float_roundtrip")]
#[test]
fn a_long_float_in_a_json_file_loads_exactly() {
    let dir = TempDir::new().expect("create a temp dir");
    let path = write(
        dir.path(),
        "config.json",
        "{\"ratio\": 0.9452706955539223}\n",
    );

    let reloader = reloader::<Json>(File::new(&path, Json));

    let loaded = reloader.get::<f64>("ratio").expect("the loaded tree");

    assert_eq!(loaded.to_bits(), RATIO.to_bits());
}

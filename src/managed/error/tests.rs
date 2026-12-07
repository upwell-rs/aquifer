use std::error::Error;
use std::mem::size_of;

use super::{ConfigError, ConfigErrorKind};

#[test]
fn a_config_error_is_one_pointer_wide() {
    assert_eq!(size_of::<ConfigError>(), size_of::<usize>());
    assert_eq!(size_of::<Result<(), ConfigError>>(), size_of::<usize>());
}

#[test]
fn a_config_error_shows_and_chains_its_kind() {
    let error = ConfigError::from(ConfigErrorKind::Substitution {
        path: "server.port".to_string(),
        source: crate::TemplateError::at(
            "server.port",
            crate::TemplateErrorKind::ParseAs { target: "u16" },
        ),
    });

    assert_eq!(
        error.to_string(),
        "config substitution failed at 'server.port': at 'server.port': cannot parse resolved value as u16"
    );
    assert!(error.source().is_some());
    assert!(matches!(
        error.kind(),
        ConfigErrorKind::Substitution { path, .. } if path == "server.port"
    ));
    assert!(matches!(
        error.into_kind(),
        ConfigErrorKind::Substitution { .. }
    ));
}

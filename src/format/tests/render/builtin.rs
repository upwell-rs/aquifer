//! Each built-in format, behind its feature: every tree it can represent renders and parses
//! back unchanged, and every other tree is refused at its path without showing its value.

#[cfg(feature = "toml")]
mod toml {
    //! Rendering TOML.

    use super::super::fixtures::{
        Refused, assert_refuses, assert_round_trips, common, duplicate_key, infinities,
        int_out_of_range, integral_floats, null_in_a_table, sorted, str, table,
    };
    use crate::ConfigValue;
    use crate::Toml;
    use crate::format::RenderErrorKind;

    #[test]
    fn toml_round_trips_every_tree_it_can_represent() {
        let cases = [common(), integral_floats(), infinities()].concat();

        assert_round_trips::<Toml>(cases, sorted);
    }

    #[test]
    fn toml_refuses_null_wide_integers_and_a_root_that_is_not_a_table() {
        let null_in_an_array = Refused {
            name: "null in an array",
            tree: table(vec![(
                "list",
                ConfigValue::Array(vec![str("s3cr3t"), ConfigValue::Null]),
            )]),
            path: "list[1]",
            kind: RenderErrorKind::Null,
            value_text: "s3cr3t".to_string(),
        };
        let scalar_root = Refused {
            name: "scalar root",
            tree: ConfigValue::Int(4242),
            path: "",
            kind: RenderErrorKind::RootNotTable,
            value_text: "4242".to_string(),
        };
        let string_root = Refused {
            name: "string root",
            tree: str("s3cr3t"),
            path: "",
            kind: RenderErrorKind::RootNotTable,
            value_text: "s3cr3t".to_string(),
        };
        let cases = vec![
            null_in_a_table(),
            null_in_an_array,
            int_out_of_range(i128::from(i64::MAX) + 1, "i64"),
            int_out_of_range(u64::MAX.into(), "i64"),
            int_out_of_range(i128::from(i64::MIN) - 1, "i64"),
            duplicate_key(),
            scalar_root,
            string_root,
        ];

        assert_refuses::<Toml>(cases);
    }
}

#[cfg(feature = "yaml")]
mod yaml {
    //! Rendering YAML.

    use super::super::fixtures::{
        assert_refuses, assert_round_trips, common, duplicate_key, infinities, int_out_of_range,
        integral_floats, nulls, roots, u64_ints,
    };
    use crate::Yaml;

    #[test]
    fn yaml_round_trips_every_tree_it_can_represent() {
        let cases = [
            common(),
            integral_floats(),
            u64_ints(),
            nulls(),
            roots(),
            infinities(),
        ]
        .concat();

        assert_round_trips::<Yaml>(cases, |tree| tree);
    }

    #[test]
    fn yaml_refuses_integers_past_u64_and_repeated_keys() {
        let cases = vec![
            int_out_of_range(i128::from(u64::MAX) + 1, "i64 or u64"),
            int_out_of_range(i128::from(i64::MIN) - 1, "i64 or u64"),
            int_out_of_range(i128::MAX, "i64 or u64"),
            duplicate_key(),
        ];

        assert_refuses::<Yaml>(cases);
    }
}

/// JSON, through `serde_json` or `sonic-rs`: the same trees, the same refusals.
#[cfg(any(feature = "json", feature = "sonic-rs"))]
mod json {
    use super::super::fixtures::{
        assert_refuses, assert_round_trips, common, duplicate_key, int_out_of_range,
        integral_floats, non_finite, nulls, roots, u64_ints,
    };
    use crate::format::{ConfigFormats, Render};

    fn assert_json_round_trips<F: Render + ConfigFormats>() {
        let cases = [common(), integral_floats(), u64_ints(), nulls(), roots()].concat();

        assert_round_trips::<F>(cases, |tree| tree);
    }

    fn assert_json_refuses<F: Render + ConfigFormats>() {
        let cases = vec![
            non_finite(f64::NAN),
            non_finite(f64::INFINITY),
            non_finite(f64::NEG_INFINITY),
            int_out_of_range(i128::from(u64::MAX) + 1, "i64 or u64"),
            int_out_of_range(i128::MIN, "i64 or u64"),
            duplicate_key(),
        ];

        assert_refuses::<F>(cases);
    }

    #[cfg(feature = "json")]
    #[test]
    fn json_round_trips_every_tree_it_can_represent() {
        assert_json_round_trips::<crate::Json>();
    }

    #[cfg(feature = "json")]
    #[test]
    fn json_refuses_non_finite_floats_wide_integers_and_repeated_keys() {
        assert_json_refuses::<crate::Json>();
    }

    #[cfg(feature = "sonic-rs")]
    #[test]
    fn sonic_json_round_trips_every_tree_it_can_represent() {
        assert_json_round_trips::<crate::SonicJson>();
    }

    #[cfg(feature = "sonic-rs")]
    #[test]
    fn sonic_json_refuses_non_finite_floats_wide_integers_and_repeated_keys() {
        assert_json_refuses::<crate::SonicJson>();
    }
}

#[cfg(feature = "json5")]
mod json5 {
    //! Rendering JSON5.

    use super::super::fixtures::{
        Refused, assert_refuses, assert_round_trips, common, duplicate_key, infinities,
        int_out_of_range, nulls, roots, table, u64_ints,
    };
    use crate::ConfigValue;
    use crate::Json5;
    use crate::format::render::limits::INTEGRAL_FLOAT;

    #[test]
    fn json5_round_trips_every_tree_it_can_represent() {
        let cases = [common(), u64_ints(), nulls(), roots(), infinities()].concat();

        assert_round_trips::<Json5>(cases, |tree| tree);
    }

    #[test]
    fn json5_refuses_floats_its_writer_turns_into_integers() {
        let whole = Refused {
            name: "whole float",
            tree: table(vec![("ratio", ConfigValue::Float(4096.0))]),
            path: "ratio",
            kind: INTEGRAL_FLOAT,
            value_text: "4096".to_string(),
        };
        let negative_zero = Refused {
            name: "negative zero",
            tree: table(vec![(
                "list",
                ConfigValue::Array(vec![ConfigValue::Float(-0.0)]),
            )]),
            path: "list[0]",
            kind: INTEGRAL_FLOAT,
            value_text: "-0".to_string(),
        };
        let cases = vec![
            whole,
            negative_zero,
            int_out_of_range(i128::from(u64::MAX) + 1, "i64 or u64"),
            duplicate_key(),
        ];

        assert_refuses::<Json5>(cases);
    }
}

#[cfg(feature = "ron")]
mod ron {
    //! Rendering RON.

    use super::super::fixtures::{
        assert_refuses, assert_round_trips, common, duplicate_key, infinities, int_out_of_range,
        integral_floats, nulls, roots, u64_ints,
    };
    use crate::Ron;

    #[test]
    fn ron_round_trips_every_tree_it_can_represent() {
        let cases = [
            common(),
            integral_floats(),
            u64_ints(),
            nulls(),
            roots(),
            infinities(),
        ]
        .concat();

        assert_round_trips::<Ron>(cases, |tree| tree);
    }

    #[test]
    fn ron_refuses_integers_past_u64_and_repeated_keys() {
        let cases = vec![
            int_out_of_range(i128::from(u64::MAX) + 1, "i64 or u64"),
            int_out_of_range(i128::MIN, "i64 or u64"),
            duplicate_key(),
        ];

        assert_refuses::<Ron>(cases);
    }
}

/// A float that is neither infinite nor finite reads back as NaN, where the format writes it.
#[cfg(any(feature = "toml", feature = "yaml", feature = "json5", feature = "ron"))]
#[test]
fn nan_reads_back_as_nan_where_the_format_writes_it() {
    use super::fixtures::table;
    use crate::ConfigValue;
    use crate::format::{ConfigFormats, Render, parse};

    fn assert_nan<F: Render + ConfigFormats>() {
        let tree = table(vec![("ratio", ConfigValue::Float(f64::NAN))]);

        let rendered = F::render(&tree).expect("the format writes NaN");
        let parsed = parse::<F>(&rendered).expect("the output parses");

        assert!(
            matches!(parsed.get_path("ratio"), Some(ConfigValue::Float(f)) if f.is_nan()),
            "{}: {parsed:?}",
            F::ID
        );
    }

    #[cfg(feature = "toml")]
    assert_nan::<crate::Toml>();
    #[cfg(feature = "yaml")]
    assert_nan::<crate::Yaml>();
    #[cfg(feature = "json5")]
    assert_nan::<crate::Json5>();
    #[cfg(feature = "ron")]
    assert_nan::<crate::Ron>();
}

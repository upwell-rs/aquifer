//! Laying rendered text out among a file's lines.

use super::super::splice::Layout;

#[test]
fn a_rendered_crlf_break_takes_an_lf_files_break() {
    let layout = Layout {
        text: "(\n    a: 1,\n)\n",
    };

    let laid_out = layout.indented("{\r\n    \"c\": 2,\r\n}", "    ");

    assert_eq!(laid_out, "{\n        \"c\": 2,\n    }");
}

#[test]
fn a_rendered_crlf_break_is_not_doubled_in_a_crlf_file() {
    let layout = Layout {
        text: "(\r\n    a: 1,\r\n)\r\n",
    };

    let laid_out = layout.indented("{\r\n    \"c\": 2,\r\n}", "    ");

    assert_eq!(laid_out, "{\r\n        \"c\": 2,\r\n    }");
}

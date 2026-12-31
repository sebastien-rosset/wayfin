use super::*;

// SPEC-0238, criterion 1: a log of any name can be replayed.
#[test]
fn a_path_is_written_as_a_toml_string() {
    assert_eq!(quoted("/a b/c.log"), "\"/a b/c.log\"");
    assert_eq!(quoted("C:\\x\"y\n"), "\"C:\\\\x\\\"y\\u000A\"");
}

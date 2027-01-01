//! SPEC-0269, criterion 5: the names of chart sets.

use engine_api::ChartSet;

#[test]
fn a_chart_set_is_named_by_all_a_state_or_a_district() {
    let read = |word: &str| word.parse::<ChartSet>().ok();
    assert_eq!(read("all"), Some(ChartSet::All));
    assert_eq!(read("WA"), Some(ChartSet::State(*b"WA")));
    assert_eq!(read("cgd13"), Some(ChartSet::District(13)));
    for word in [
        "", "al", "wa", "Wa", "wA", "W1", "1W", "WAA", "cgd0", "cgd100",
    ] {
        assert_eq!(read(word), None, "{word}");
    }
}

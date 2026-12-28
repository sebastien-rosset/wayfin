//! SPEC-0191, criterion 12.

use super::*;

#[test]
fn what_the_store_says_is_told_as_it_is() {
    for (store, client) in [
        (ChartError::BadArea, ChartQueryError::BadRequest),
        (ChartError::TooMany, ChartQueryError::TooMany),
        (
            ChartError::Unreadable("why".into()),
            ChartQueryError::Unreadable("why".into()),
        ),
        (
            ChartError::Failed("why".into()),
            ChartQueryError::Failed("why".into()),
        ),
    ] {
        assert_eq!(told(store), client);
    }
}

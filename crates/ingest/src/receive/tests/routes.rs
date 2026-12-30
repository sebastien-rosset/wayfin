//! SPEC-0069, criteria 16 and 20: what RTE and R00 sentences say.

use std::time::Duration;

use engine_api::RouteReport;

use super::*;

// SPEC-0069, criteria 16 and 20: a working route is the one followed, a complete one is not.
#[test]
fn only_a_working_route_or_a_list_is_followed() {
    let mut lines = Sentences::new(origin());
    for (body, followed) in [
        ("GPRTE,1,1,w,GO,A", true),
        ("GPRTE,1,1,c,GO,A", false),
        ("GPR00,A", true),
    ] {
        let got = lines.receive(Duration::ZERO, sentence(body).as_bytes());
        let Ok(Received::Route(_, RouteReport::Route { active, .. })) = got else {
            panic!("a route: {got:?}");
        };
        assert_eq!(active, followed, "{body}");
    }
}

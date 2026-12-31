//! SPEC-0199: a route over whatever geometry a store holds, or why there is none.

#![no_main]

use chart::model::{Class, Header, Value};
use chart::pieces::{Piece, decode};
use chart::query::Stored;
use chart::record;
use engine_api::{Area, ChartQueryError, CheckLimits, CloseQuarters, Margins, RouteTiming};
use geodesy::Position;
use libfuzzer_sys::fuzz_target;
use route::check::{Revision, Source};
use route::router::{Kept, Problem, Solved, solve};

struct Things {
    record: record::Record,
    pieces: Vec<(Class, [Piece; 1])>,
    cell: Header,
}

impl Source for Things {
    fn revision(&self) -> Result<Revision, ChartQueryError> {
        Ok((0, 0))
    }

    fn near(
        &self,
        _area: &Area,
        then: &mut dyn FnMut(&[Stored<'_>], &[Header]),
    ) -> Result<(), ChartQueryError> {
        let features: Vec<Stored<'_>> = self
            .pieces
            .iter()
            .enumerate()
            .map(|(place, (class, pieces))| Stored {
                cell: "A",
                place,
                class: *class,
                record: &self.record,
                pieces,
            })
            .collect();
        then(&features, std::slice::from_ref(&self.cell));
        Ok(())
    }
}

fuzz_target!(|input: (u8, (i16, i16), u8, &[u8], Vec<(u8, Vec<u8>)>)| {
    let (cell_usage, (east, north), timing, stored, shapes) = input;
    let Some(record) = record::decode(stored) else {
        return;
    };
    let pieces = shapes
        .iter()
        .take(8)
        .filter_map(|(class, shape)| {
            let piece = Piece {
                shape: decode(shape)?,
                quality: Default::default(),
            };
            Some((Class::ALL[usize::from(*class) % Class::ALL.len()], [piece]))
        })
        .collect();
    let things = Things {
        record,
        pieces,
        cell: Header {
            name: "A".into(),
            agency: 1,
            edition: 1,
            update: 0,
            issued: (2026, 1, 1),
            behind: None,
            usage: Value::Given(cell_usage),
            scale: Value::Unknown,
            vertical_datum: Value::Unknown,
            sounding_datum: Value::Unknown,
            signing: Default::default(),
        },
    };
    // Up to about a tenth of a degree apart, so that a run is short.
    let degrees = |part: i16| f64::from(part) / 327_680.0;
    let (Ok(start), Ok(goal)) = (
        Position::from_degrees(0.0, 0.0),
        Position::from_degrees(degrees(north), degrees(east)),
    ) else {
        return;
    };
    let limits = CheckLimits {
        draft: 2.0,
        under_keel: 0.5,
        air_draft: 15.0,
        overhead: 1.0,
        beam: 4.0,
        land: 50.0,
        dangers: 50.0,
        lit_marks: 30.0,
        unlit_marks: 30.0,
        structures: 20.0,
        zone_margin: 500.0,
        lane_angle: 0.5,
        cable_margin: None,
        traffic_rules: true,
        avoid_ship_channels: false,
        scheme_distance: None,
        turbulence_detour: 0.0,
    };
    let timing = match timing % 3 {
        0 => RouteTiming::Any,
        1 => RouteTiming::Departing { at: 0, speed: 3.0 },
        _ => RouteTiming::Arriving { at: 0, speed: 3.0 },
    };
    let problem = Problem {
        channel_preference: 0.25,
        night_begins: engine_api::NightBegins::Sunset,
        start,
        goal,
        day: limits,
        night: limits,
        // Lower than wanted, so that the lowered margins are searched too.
        minimum: Margins {
            under_keel: 0.3,
            land: 25.0,
            dangers: 25.0,
            lit_marks: 10.0,
            unlit_marks: 15.0,
            structures: 10.0,
            zone_margin: 50.0,
        },
        close: CloseQuarters {
            margins: Margins {
                under_keel: 0.2,
                land: 0.5,
                dangers: 0.5,
                lit_marks: 0.5,
                unlit_marks: 0.5,
                structures: 0.5,
                zone_margin: 0.0,
            },
            length: 1_000.0,
        },
        timing,
    };
    if let Ok(Solved::Route { check, .. }) = solve(&problem, &things, &Kept::default(), &|| None) {
        assert!(check.clear);
    }
});

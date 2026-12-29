//! SPEC-0206, criteria 7 to 11: the solve stops when it is told to, and says so.

use std::cell::Cell;

use super::*;

/// What a solve answers when it is halted at its look number `after`, counted from 0, and how
/// often it looked.
fn halted(
    problem: &Problem,
    chart: &Chart,
    kept: &Kept,
    after: usize,
    why: Halt,
) -> (Result<Solved, ChartQueryError>, usize) {
    let looks = Cell::new(0);
    let clock = || {
        let look = looks.get();
        looks.set(look + 1);
        (look >= after).then_some(why)
    };
    let answer = solve(problem, chart, kept, &clock);
    (answer, looks.get())
}

/// A way only through a gap narrower than the margins, so that the levels are tried in turn after
/// a first route is found.
fn narrow() -> (Problem, Chart) {
    walls(60.0)
}

/// Criterion 10.
#[test]
fn a_solve_that_ends_in_time_answers_as_one_with_no_limit() {
    let (problem, chart) = narrow();
    let (unlimited, looks) = halted(
        &problem,
        &chart,
        &Kept::default(),
        usize::MAX,
        Halt::OutOfTime,
    );
    let (in_time, _) = halted(&problem, &chart, &Kept::default(), looks, Halt::OutOfTime);
    assert_eq!(in_time, unlimited);
    assert!(matches!(
        unlimited,
        Ok(Solved::Route {
            cut_short: false,
            ..
        })
    ));
}

/// Criteria 8 and 9: at whatever look the time is up, the answer is a route that was checked and
/// says it was cut short, or that none was found in time.
#[test]
fn out_of_time_gives_a_checked_route_or_none() {
    let (problem, chart) = narrow();
    let (_, looks) = halted(
        &problem,
        &chart,
        &Kept::default(),
        usize::MAX,
        Halt::OutOfTime,
    );
    let (mut none, mut cut) = (0, 0);
    for after in (0..looks).step_by(looks / 24 + 1) {
        match halted(&problem, &chart, &Kept::default(), after, Halt::OutOfTime).0 {
            Ok(Solved::NoRoute(NoRoute::OutOfTime)) => none += 1,
            Ok(Solved::Route {
                check,
                cut_short: true,
                ..
            }) => {
                assert!(check.clear, "{after}: {check:?}");
                cut += 1;
            }
            other => panic!("{after} of {looks}: {other:?}"),
        }
    }
    assert!(none > 0 && cut > 0, "{none} {cut}");
}

/// Criterion 9: where there is no way at all, a search that did not end does not say so.
#[test]
fn out_of_time_is_not_no_route() {
    let (problem, chart) = walls(3.0);
    let (_, looks) = halted(
        &problem,
        &chart,
        &Kept::default(),
        usize::MAX,
        Halt::OutOfTime,
    );
    for after in [0, looks / 4, looks / 2] {
        let answer = halted(&problem, &chart, &Kept::default(), after, Halt::OutOfTime).0;
        assert_eq!(answer, Ok(Solved::NoRoute(NoRoute::OutOfTime)), "{after}");
    }
}

/// Criterion 11.
#[test]
fn a_stopped_solve_returns_nothing() {
    let (problem, chart) = narrow();
    let (_, looks) = halted(
        &problem,
        &chart,
        &Kept::default(),
        usize::MAX,
        Halt::Stopped,
    );
    for after in (0..looks).step_by(looks / 8 + 1) {
        let answer = halted(&problem, &chart, &Kept::default(), after, Halt::Stopped).0;
        assert_eq!(answer, Err(ChartQueryError::Stopped), "{after}");
    }
}

/// Criterion 7: what was half built when the time was up is not kept.
#[test]
fn an_index_half_built_is_dropped() {
    let (problem, chart) = narrow();
    let kept = Kept::default();
    // The first look is before the chart is read.
    let (answer, _) = halted(&problem, &chart, &kept, 2, Halt::OutOfTime);
    assert_eq!(answer, Ok(Solved::NoRoute(NoRoute::OutOfTime)));
    assert_eq!(kept.bytes(), 0);
}

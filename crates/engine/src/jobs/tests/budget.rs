//! SPEC-0280: the size budget, and passages along the active course.

use std::sync::Mutex;

use database::library::Library;
use engine_api::{
    Area, Category, ChartSet, ConnectionClass, Download, ForecastModel, Held, JobChange, JobRead,
    JobRequest, JobState, Leg, LegMethod, Passage, PassageEnd, Position, RoutePoint, SavedCourse,
};

use super::{Directory, Outcome, of, only, policy, run};

const KNOT: f64 = 1852.0 / 3600.0;

/// 1 908 837 bytes as estimated.
const FORECAST: JobRequest = JobRequest::Forecast(Download {
    model: ForecastModel::Gfs,
    area: Area {
        south: 0.0,
        north: 10.0,
        west: 0.0,
        east: 10.0,
    },
    wind: true,
    waves: true,
    hours: 120,
    step: 3,
});

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("a position")
}

pub(super) const fn passage(destination: PassageEnd) -> JobRequest {
    JobRequest::Passage(Passage {
        model: ForecastModel::Gfs,
        destination,
        speed: 6.0 * KNOT,
        wind: true,
        waves: true,
    })
}

// SPEC-0280, criterion 4
#[test]
fn a_job_over_the_budget_waits_for_it() {
    let data = Directory::new();
    let mut queue = data.open();
    queue.add(&of(FORECAST)).expect("added");
    policy(&mut queue, |p| {
        p.connection = ConnectionClass::Metered;
        p.metered_budget = Some(600_000);
    });
    assert_eq!(only(&queue).held, Some(Held::Budget(1_908_837)));
    assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(0));
    for budget in [Some(1_908_837), None] {
        policy(&mut queue, |p| p.metered_budget = budget);
        assert_eq!(only(&queue).held, None);
    }
    policy(&mut queue, |p| {
        p.connection = ConnectionClass::Expensive;
        p.expensive = vec![Category::Weather];
        p.expensive_budget = Some(1);
    });
    assert_eq!(only(&queue).held, Some(Held::Budget(1_908_837)));
    // A free connection has no budget.
    policy(&mut queue, |p| p.connection = ConnectionClass::Free);
    assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(1));
}

// SPEC-0280, criterion 4
#[test]
fn a_chart_set_has_a_budget_and_a_job_added_regardless_none() {
    let data = Directory::new();
    let mut queue = data.open();
    policy(&mut queue, |p| {
        p.connection = ConnectionClass::Metered;
        p.metered.push(Category::Charts);
    });
    let id = queue
        .add(&of(JobRequest::ChartSet(ChartSet::All)))
        .expect("added");
    assert_eq!(only(&queue).held, Some(Held::Budget(800_000_000)));
    queue.cancel(id).expect("cancelled");
    let mut new = of(JobRequest::ChartSet(ChartSet::All));
    new.regardless = true;
    queue.add(&new).expect("added");
    assert_eq!(only(&queue).held, None);
    assert_eq!(run(&mut queue, 0, Outcome::Complete), Some(1));
}

// SPEC-0280, criterion 6
#[test]
fn a_running_job_stops_when_the_smaller_budget_holds_it() {
    let data = Directory::new();
    let mut queue = data.open();
    queue.add(&of(FORECAST)).expect("added");
    policy(&mut queue, |p| {
        p.connection = ConnectionClass::Metered;
        p.metered_budget = None;
    });
    queue
        .run_with(
            &|| 0,
            &|_, budget, progress| {
                assert_eq!(budget, None);
                assert!(progress(1, 9));
                // Still within it.
                policy(&mut data.open_as_it_is(), |p| {
                    p.metered_budget = Some(2_100_000);
                });
                assert!(progress(2, 9));
                policy(&mut data.open_as_it_is(), |p| p.metered_budget = Some(1));
                assert!(!progress(3, 9));
                Outcome::Stopped
            },
            &|| true,
        )
        .expect("run");
    assert_eq!(only(&queue).state, JobState::Waiting);
}

// SPEC-0280, criterion 6
#[test]
fn a_running_passage_is_planned_anew_when_the_budget_becomes_smaller() {
    let (first, then) = (Some(3_000_000), Some(2_000_000));
    for start in [None, first] {
        let data = Directory::new();
        let mut queue = data.open();
        queue
            .add(&of(passage(PassageEnd::Point(at(0.0, 10.0)))))
            .expect("added");
        policy(&mut queue, |p| {
            p.connection = ConnectionClass::Metered;
            p.metered_budget = start;
        });
        let budgets = Mutex::new(Vec::new());
        queue
            .run_with(
                &|| 0,
                &|_, budget, progress| {
                    let mut seen = budgets.lock().expect("lock");
                    seen.push(budget);
                    assert!(seen.len() < 3, "run again and again");
                    if seen.len() == 1 {
                        assert!(progress(1, 9));
                        policy(&mut data.open_as_it_is(), |p| p.metered_budget = then);
                        assert!(!progress(2, 9));
                        return Outcome::Stopped;
                    }
                    assert!(progress(1, 9));
                    Outcome::Complete
                },
                &|| true,
            )
            .expect("run");
        assert_eq!(*budgets.lock().expect("lock"), [start, then]);
        assert_eq!(only(&queue).state, JobState::Done);
    }
}

// SPEC-0280, criterion 7
#[test]
fn the_budgets_are_kept() {
    let data = Directory::new();
    let mut queue = data.open();
    let usual = queue.policy().expect("policy");
    assert_eq!(
        (usual.metered_budget, usual.expensive_budget),
        (Some(50_000_000), Some(2_000_000))
    );
    policy(&mut queue, |p| {
        p.metered_budget = None;
        p.expensive_budget = Some(7);
    });
    let kept = data.open_as_it_is().policy().expect("policy");
    assert_eq!(
        (kept.metered_budget, kept.expensive_budget),
        (None, Some(7))
    );
}

// SPEC-0280, criterion 8
#[test]
fn a_client_reads_what_a_job_would_ask_and_its_size() {
    let data = Directory::new();
    let mut queue = data.open();
    let id = queue.add(&of(FORECAST)).expect("added");
    let kept = only(&queue);
    assert_eq!(kept.size, Some(1_908_837));
    assert!(matches!(FORECAST, JobRequest::Forecast(wanted) if kept.plan == Some(wanted)));
    queue.cancel(id).expect("cancelled");

    // A passage is planned from where the boat is, and made to fit.
    queue
        .add(&of(passage(PassageEnd::Point(at(0.0, 10.0)))))
        .expect("added");
    assert_eq!(only(&queue).plan, None);
    queue.here = Some(at(0.0, 0.0));
    let (plan, size) = (only(&queue).plan.expect("a plan"), only(&queue).size);
    assert_eq!(plan.step, 3);
    policy(&mut queue, |p| {
        p.connection = ConnectionClass::Metered;
        p.metered_budget = Some(size.expect("a size") - 1);
    });
    let smaller = only(&queue);
    assert_eq!(smaller.plan.expect("a plan").step, 6);
    assert!(smaller.size < size);
    assert_eq!(smaller.held, None);

    // Nothing else is estimated.
    let data = Directory::new();
    let mut queue = data.open();
    queue.add(&of(JobRequest::TimeZones)).expect("added");
    assert_eq!((only(&queue).plan, only(&queue).size), (None, None));
}

// SPEC-0280, criterion 5
#[test]
fn a_passage_that_cannot_fit_asks_nothing() {
    let data = Directory::new();
    let mut queue = data.open();
    queue
        .add(&of(passage(PassageEnd::Point(at(0.0, 10.0)))))
        .expect("added");
    queue.here = Some(at(0.0, 0.0));
    policy(&mut queue, |p| {
        p.connection = ConnectionClass::Metered;
        p.metered_budget = Some(1_000);
    });
    assert_eq!(queue.run_due(&|| true).expect("run"), Some(1));
    let kept = only(&queue);
    assert_eq!(kept.state, JobState::Waiting);
    assert!(kept.problem.expect("why").contains("budget"));
}

/// A course along the equator through 10 and 20 east, going to the point `index`.
fn follow(data: &Directory, index: usize, arrived: bool) {
    let point = |longitude| RoutePoint {
        extras: Default::default(),
        position: at(0.0, longitude),
        name: String::new(),
        waypoint: None,
        leg: Leg {
            method: LegMethod::Rhumb,
            ..Leg::default()
        },
        margins: None,
    };
    let course = SavedCourse {
        points: vec![point(10.0), point(20.0)],
        route: None,
        index,
        leg_start: at(0.0, 0.0),
        arrived,
        short: false,
        held: false,
    };
    Library::open(&data.0)
        .expect("the library")
        .set_active_course(Some(&course))
        .expect("set");
}

// SPEC-0280, criteria 1 and 8
#[test]
fn a_passage_along_the_course_covers_the_points_still_ahead() {
    let data = Directory::new();
    let mut queue = data.open();
    queue
        .add(&of(passage(PassageEnd::ActiveCourse)))
        .expect("added");
    assert_eq!(
        only(&data.open_as_it_is()).request,
        passage(PassageEnd::ActiveCourse)
    );
    queue.here = Some(at(0.0, 5.0));
    follow(&data, 0, false);
    let whole = only(&queue).plan.expect("a plan").area;
    assert!(whole.west <= 5.0 && whole.east >= 20.0, "{whole:?}");
    // The first point is passed.
    queue.here = Some(at(0.0, 18.0));
    follow(&data, 1, false);
    let rest = only(&queue).plan.expect("a plan").area;
    assert!(rest.west > 10.0 && rest.east >= 20.0, "{rest:?}");
}

// SPEC-0280, criterion 2
#[test]
fn a_passage_along_the_course_needs_one_and_ends_at_its_end() {
    let data = Directory::new();
    let mut queue = data.open();
    queue
        .add(&of(passage(PassageEnd::ActiveCourse)))
        .expect("added");
    queue.here = Some(at(0.0, 5.0));
    assert_eq!(queue.run_due(&|| true).expect("run"), Some(1));
    let kept = only(&queue);
    assert_eq!(kept.state, JobState::Waiting);
    assert!(kept.problem.expect("why").contains("course"));

    follow(&data, 1, true);
    queue.resume(kept.id).expect("resumed");
    assert_eq!(queue.run_due(&|| true).expect("run"), Some(1));
    assert_eq!(only(&queue).state, JobState::Done);
}

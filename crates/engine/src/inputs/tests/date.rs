//! SPEC-0153 criteria 6, 8 and 9 in the pipeline.

use super::*;

use engine_api::DateSource;

/// 2026-12-01, when these tests say the app was built.
const BUILT: i64 = 1_796_083_200_000;
/// 2026-12-20T12:00:00Z.
const NOON: i64 = 1_797_768_000_000;

fn rmc(second: u32) -> Vec<u8> {
    sentence(&format!(
        "GPRMC,1200{second:02}.00,A,4807.038,N,01131.000,E,5.0,90.0,201226,,,A"
    ))
}

fn zda(second: u32) -> Vec<u8> {
    sentence(&format!("GPZDA,1200{second:02}.00,20,12,2026,00,00"))
}

/// A pipeline of one connection whose computer clock read 1970 at the start.
fn at_1970(log: bool) -> Pipeline {
    let mut p = Pipeline::build(std::iter::once(Source {
        name: "gps".to_owned(),
        log,
        ..Source::default()
    }));
    p.set_built(BUILT);
    p.set_computer_clock(0, ms(0));
    p
}

fn two(p: &mut Pipeline, said: fn(u32) -> Vec<u8>) {
    line(p, 0, 1000, said(1));
    line(p, 0, 2000, said(2));
    p.tick(ms(2000));
}

#[test]
fn two_sentences_give_the_date_when_the_clock_is_at_1970() {
    for said in [rmc, zda] {
        let mut p = at_1970(false);
        assert_eq!(p.date(ms(0)).source, DateSource::Unknown);
        two(&mut p, said);
        let date = p.date(ms(5000));
        assert_eq!(
            (date.source, date.millis),
            (DateSource::Satellites, Some(NOON + 5000))
        );
    }
}

#[test]
fn a_log_that_is_played_does_not_date_the_engine() {
    let mut p = at_1970(true);
    two(&mut p, rmc);
    assert_eq!(p.date(ms(2000)).source, DateSource::Unknown);
}

#[test]
fn a_clock_that_agrees_is_used_and_read_on() {
    let mut p = at_1970(false);
    p.set_computer_clock(NOON + 300, ms(0));
    two(&mut p, rmc);
    let date = p.date(ms(9000));
    assert_eq!(
        (date.source, date.millis),
        (DateSource::ComputerChecked, Some(NOON + 9300))
    );
}

#[test]
fn a_late_connection_is_compared_at_the_time_of_its_data() {
    let mut p = at_1970(false);
    p.set_late(0, Duration::from_secs(600));
    p.set_computer_clock(NOON + 599_000, ms(599_000));
    line(&mut p, 0, 601_000, rmc(1));
    line(&mut p, 0, 602_000, rmc(2));
    assert_eq!(p.date(ms(602_000)).source, DateSource::ComputerChecked);
}

#[test]
fn what_is_recorded_is_stamped_with_the_engines_date() {
    let computer = Duration::from_millis(5000);
    let mut p = at_1970(false);
    // No date yet: recording goes on with the computer's clock.
    assert_eq!(super::super::dated(computer, &p.date(ms(0))), computer);
    two(&mut p, rmc);
    let noon = u64::try_from(NOON).expect("after 1970");
    let wall = super::super::dated(Duration::from_millis(2000), &p.date(ms(2000)));
    assert_eq!(wall, Duration::from_millis(noon + 2000));
}

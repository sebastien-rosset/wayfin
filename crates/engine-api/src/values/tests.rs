use super::*;
use crate::CertificateError;

#[test]
fn times_hold_both_ends_and_are_open_where_none_is_said() {
    let times = |from, to| Times { from, to };
    assert!(times(None, None).is_open());
    assert!(!times(Some(1), None).is_open());
    assert!(!times(None, Some(1)).is_open());
    for (held, time) in [(false, 9), (true, 10), (true, 20), (false, 21)] {
        assert_eq!(times(Some(10), Some(20)).holds(time), held, "{time}");
    }
    assert!(times(None, Some(20)).holds(i64::MIN));
    assert!(times(Some(10), None).holds(i64::MAX));
}

#[test]
fn what_failed_is_said() {
    let why = ValuesError::Unreadable("not a database".to_owned()).to_string();
    assert_eq!(why, "the values cannot be read: not a database");
}

#[test]
fn why_a_certificate_was_not_taken_is_said() {
    // SPEC-0213, criterion 10.
    for (error, said) in [
        (
            CertificateError::NoCompiler("gone".into()),
            "cannot be run: gone",
        ),
        (
            CertificateError::NotACertificate("junk".into()),
            "not a certificate: junk",
        ),
        (
            CertificateError::Store("full".into()),
            "cannot be used: full",
        ),
        (
            CertificateError::Stopped("killed".into()),
            "stopped: killed",
        ),
    ] {
        assert!(error.to_string().ends_with(said), "{error}");
    }
}

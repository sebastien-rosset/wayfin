//! SPEC-0121: beacon receiver, almanac and radiotelephone sentences.

use super::*;

#[test]
fn msk_and_mss_read_the_beacon() {
    let Ok(Sentence::Msk(k)) = parse_body(MSK) else {
        panic!("expected an MSK");
    };
    assert_close(k.frequency.expect("frequency"), 293_000.0, 1e-6, "Hz");
    assert_eq!(k.frequency_mode, Some(SelectionMode::Manual));
    assert_eq!(k.bit_rate, Some(100));
    assert_eq!(k.status_interval, Some(10));
    let Ok(Sentence::Mss(s)) = parse_body("GPMSS,55,-3,318.0,100") else {
        panic!("expected an MSS");
    };
    assert_eq!(s.signal_strength, Some(55.0));
    assert_eq!(s.snr, Some(-3.0));
    assert_close(s.frequency.expect("frequency"), 318_000.0, 1e-6, "Hz");
    assert_eq!(s.channel, None);
}

#[test]
fn alm_reads_the_orbit_words() {
    let Ok(Sentence::Alm(a)) = parse_body(ALM) else {
        panic!("expected an ALM");
    };
    assert_eq!((a.total, a.number), (Some(1), Some(1)));
    assert_eq!((a.satellite, a.week), (Some(15), Some(1159)));
    assert_eq!(a.eccentricity, Some(0x441D));
    assert_eq!(a.sqrt_semi_major_axis, Some(0x00A1_0C9F));
    assert_eq!(a.clock_f0, Some(0x0A4));
}

#[test]
fn stn_fsi_and_sfi_are_read() {
    let Ok(Sentence::Stn(n)) = parse_body(STN) else {
        panic!("expected an STN");
    };
    assert_eq!(n.number, Some(7));
    let Ok(Sentence::Fsi(f)) = parse_body(FSI) else {
        panic!("expected an FSI");
    };
    assert_eq!(f.transmit.as_deref(), Some("020230"));
    assert_eq!(f.power, Some(5));
    let Ok(Sentence::Sfi(s)) = parse_body("CDSFI,2,1,156800,m,156650,s,,") else {
        panic!("expected an SFI");
    };
    assert_eq!((s.total, s.number), (Some(2), Some(1)));
    let frequencies: Vec<_> = s.channels.iter().map(|c| c.frequency.as_deref()).collect();
    assert_eq!(frequencies, [Some("156800"), Some("156650")]);
}

#[test]
fn radio_values_are_checked() {
    assert_eq!(
        parse_body("CDSFI,1,1,156800,m,156650"),
        Err(ParseError::FieldCount { found: 5 })
    );
    assert_eq!(
        parse_body(&ALM.replace(",15,", ",33,")),
        Err(ParseError::OutOfRange(Field::Satellite))
    );
    assert_eq!(
        parse_body(&ALM.replace("A10C9F", "1A10C9F")),
        Err(ParseError::OutOfRange(Field::Almanac))
    );
}

#[test]
fn msk_reads_automatic_selection() {
    let Ok(Sentence::Msk(k)) = parse_body("GPMSK,,A,,A,") else {
        panic!("expected an MSK");
    };
    assert_eq!(k.frequency_mode, Some(SelectionMode::Automatic));
    assert_eq!(k.bit_rate_mode, Some(SelectionMode::Automatic));
}

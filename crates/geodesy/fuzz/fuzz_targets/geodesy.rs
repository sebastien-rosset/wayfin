//! SPEC-0004 criterion 9: no function panics, and none returns NaN or infinity, for valid
//! positions. Run with `cargo +nightly fuzz run geodesy` from `crates/geodesy` (see ADR-0023).
//!
//! The input is eight raw floats, so NaN, infinities, subnormals and huge values all occur, and a
//! byte of flags that snaps coordinates to the poles, the equator and the antimeridian, which
//! random floats would almost never hit.

#![no_main]

use geodesy::{Angle, Distance, Leg, Position, geodesic, rhumb_line};
use libfuzzer_sys::fuzz_target;

/// A latitude or longitude from a raw float: wrapped into range, then snapped by a flag bit.
fn fold(x: f64, limit: f64, snap: u8, snap_to: [f64; 3]) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    let wrapped = if limit == 90.0 {
        // Triangle wave through [-90, 90].
        let t = x.rem_euclid(360.0);
        if t <= 90.0 {
            t
        } else if t <= 270.0 {
            180.0 - t
        } else {
            t - 360.0
        }
    } else {
        x.rem_euclid(360.0) - 180.0
    };
    match snap & 3 {
        1 => snap_to[0],
        2 => snap_to[1],
        3 => snap_to[2],
        _ => wrapped,
    }
}

fn finite(label: &str, v: f64) {
    assert!(v.is_finite(), "{label} is not finite: {v}");
}

fuzz_target!(|input: ([f64; 8], u8, u8)| {
    let (v, flags, flags2) = input;

    // Raw values: construction never panics, and accepts exactly the valid ones.
    let raw = Position::from_degrees(v[0], v[1]);
    let valid = v[0].is_finite() && v[1].is_finite() && v[0].abs() <= 90.0;
    assert_eq!(raw.is_ok(), valid, "from_degrees({}, {})", v[0], v[1]);
    if let Ok(p) = raw {
        assert!(p.latitude_degrees().abs() <= 90.0);
        assert!(p.longitude_degrees() > -180.0 && p.longitude_degrees() <= 180.0);
    }
    let _ = Position::from_radians(v[0], v[1]);

    // Valid positions built from the same bytes, with snapping to special places.
    let lat = |x: f64, s: u8| fold(x, 90.0, s, [90.0, -90.0, 0.0]);
    let lon = |x: f64, s: u8| fold(x, 180.0, s, [180.0, -180.0, 0.0]);
    let build = |la: f64, lo: f64| match Position::from_degrees(la, lo) {
        Ok(p) => p,
        Err(e) => panic!("folded position ({la}, {lo}) rejected: {e:?}"),
    };
    let a = build(lat(v[0], flags), lon(v[1], flags >> 2));
    let b = build(lat(v[2], flags >> 4), lon(v[3], flags >> 6));
    let p = build(lat(v[4], flags2), lon(v[5], flags2 >> 2));
    // Azimuth and distance: any finite value, and the raw bits as well.
    let azimuth = Angle::from_radians(v[6]);
    let distance = Distance::from_metres(v[7]);

    let inv = geodesic::inverse(a, b);
    finite("geodesic distance", inv.distance.metres());
    finite("geodesic initial azimuth", inv.initial_azimuth.radians());
    finite("geodesic final azimuth", inv.final_azimuth.radians());
    assert!(inv.distance.metres() >= 0.0);

    if let Ok(d) = geodesic::direct(a, azimuth, distance) {
        finite("geodesic direct latitude", d.end.latitude_degrees());
        finite("geodesic direct longitude", d.end.longitude_degrees());
        finite("geodesic direct azimuth", d.final_azimuth.radians());
    }

    let rinv = rhumb_line::inverse(a, b);
    finite("rhumb distance", rinv.distance.metres());
    finite("rhumb course", rinv.course.radians());
    assert!(rinv.distance.metres() >= 0.0);

    if let Ok(end) = rhumb_line::direct(a, azimuth, distance) {
        finite("rhumb direct latitude", end.latitude_degrees());
        finite("rhumb direct longitude", end.longitude_degrees());
    }

    for leg in [Leg::geodesic(a, b), Leg::rhumb_line(a, b)] {
        finite("leg length", leg.length().metres());
        finite("cross-track", leg.cross_track(p).metres());
        finite("along-track", leg.along_track(p).metres());
        let offsets = leg.offsets(p);
        finite("offsets cross-track", offsets.cross_track.metres());
        finite("offsets along-track", offsets.along_track.metres());
        let near = leg.distance_to(p);
        finite("distance to segment", near.distance.metres());
        assert!(near.distance.metres() >= 0.0);
        finite("closest latitude", near.closest.latitude_degrees());
        finite("closest longitude", near.closest.longitude_degrees());
    }
});

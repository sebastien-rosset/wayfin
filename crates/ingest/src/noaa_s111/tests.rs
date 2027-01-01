//! SPEC-0281: NOAA's exchange catalogues and bucket listings.

#![allow(clippy::expect_used)]

use super::{MOST_BYTES, Refusal, catalogue, hours};

fn entry(name: &str, south: &str, west: &str, north: &str, east: &str) -> String {
    format!(
        "<S100XC:datasetDiscoveryMetadata><S111XC:S111_DatasetDiscoveryMetadata>\
         <S100XC:fileName>{name}</S100XC:fileName><S100XC:boundingBox>\
         <gex:westBoundLongitude><gco:Decimal>{west}</gco:Decimal></gex:westBoundLongitude>\
         <gex:eastBoundLongitude><gco:Decimal>{east}</gco:Decimal></gex:eastBoundLongitude>\
         <gex:southBoundLatitude><gco:Decimal>{south}</gco:Decimal></gex:southBoundLatitude>\
         <gex:northBoundLatitude><gco:Decimal>{north}</gco:Decimal></gex:northBoundLatitude>\
         </S100XC:boundingBox></S111XC:S111_DatasetDiscoveryMetadata>\
         </S100XC:datasetDiscoveryMetadata>"
    )
}

fn exchange(entries: &[String]) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\"?><S100XC:S100_ExchangeCatalogue>{}</S100XC:S100_ExchangeCatalogue>",
        entries.concat()
    )
    .into_bytes()
}

/// Criterion 1.
#[test]
fn each_tile_has_its_name_and_box() {
    let tiles = catalogue(&exchange(&[
        entry("a.h5", "37.2", "-122.4", "37.5", "-122.1"),
        entry("B_2.h5", "1", "2", "3", "4"),
    ]))
    .expect("read");
    assert_eq!(tiles.len(), 2);
    assert_eq!(tiles[0].name, "a.h5");
    assert_eq!(
        (tiles[0].south, tiles[0].west, tiles[0].north, tiles[0].east),
        (37.2, -122.4, 37.5, -122.1)
    );
}

/// Criterion 7.
#[test]
fn a_name_that_is_not_a_plain_file_name_refuses_the_catalogue() {
    for name in [
        "../a.h5", "a/b.h5", "a.h5?x=1", "a b.h5", "a.xml", ".h5", "", "..h5",
    ] {
        let read = catalogue(&exchange(&[entry(name, "1", "2", "3", "4")]));
        assert_eq!(read, Err(Refusal::Name), "{name}");
    }
}

/// Criterion 7.
#[test]
fn a_damaged_catalogue_is_refused() {
    for bytes in [
        b"<a><b></a>".to_vec(),
        b"not xml at all".to_vec(),
        exchange(&[]),
        exchange(&[entry("a.h5", "x", "2", "3", "4")]),
        exchange(&[entry("a.h5", "NaN", "2", "3", "4")]),
        exchange(&[entry("a.h5", "5", "2", "3", "4")]),
        exchange(&[entry("a.h5", "1", "200", "3", "4")]),
        exchange(&[entry("a.h5", "1", "2", "3", "4").replace("gex:northBoundLatitude", "x")]),
        vec![b' '; 9 << 20],
    ] {
        assert!(catalogue(&bytes).is_err(), "{}", bytes.len());
    }
}

/// Criterion 2.
#[test]
fn a_listing_gives_the_hours_of_a_day() {
    let listing = b"<ListBucketResult><Prefix>m/2026/12/31/</Prefix>\
        <CommonPrefixes><Prefix>m/2026/12/31/03/</Prefix></CommonPrefixes>\
        <CommonPrefixes><Prefix>m/2026/12/31/21/</Prefix></CommonPrefixes>\
        <CommonPrefixes><Prefix>m/2026/12/31/24/</Prefix></CommonPrefixes>\
        <CommonPrefixes><Prefix>m/2026/12/31/99/</Prefix></CommonPrefixes>\
        <CommonPrefixes><Prefix>m/2026/12/31/../</Prefix></CommonPrefixes></ListBucketResult>";
    assert_eq!(hours(listing).expect("read"), [3, 21]);
    assert_eq!(hours(b"<ListBucketResult/>").expect("empty"), [] as [u8; 0]);
    assert!(hours(b"<a>").is_err());
}

/// Criterion 7.
#[test]
fn the_size_limit_is_of_the_bytes_read() {
    let mut most = exchange(&[entry("a.h5", "1", "2", "3", "4")]);
    most.resize(MOST_BYTES, b' ');
    assert_eq!(catalogue(&most).map(|tiles| tiles.len()), Ok(1));
    most.push(b' ');
    assert_eq!(catalogue(&most), Err(Refusal::TooLarge));
}

//! SPEC-0022 criterion 10 without a fuzzer: the oracle of the fuzz target `encode_roundtrip` over changed
//! sentences, and proof that the oracle notices a wrong value.

#![allow(clippy::expect_used, clippy::panic)]

#[path = "support/encode_oracle.rs"]
mod encode_oracle;

use encode_oracle::{check, same};
use ingest::nmea0183::checksum;
use ingest::nmea0183::parse::{Sentence, parse};
use proptest::prelude::*;

const SENTENCES: [&str; 7] = [
    "GPAPB,A,A,0.105,R,N,V,V,11.5,T,DEST,12.5,M,13.5,T,D",
    "GPRMB,A,0.662,L,START,DEST,4917.2412,N,12309.5712,W,1.301,52.5,0.5,V,A",
    "GPXTE,A,A,0.154,L,N,A",
    "GPBWC,225444.25,4917.2412,N,12309.5712,W,51.9,T,31.6,M,1.301,N,DEST,A",
    "GPBWR,225444.25,4917.2412,S,12309.5712,E,51.9,T,31.6,M,1.301,N,DEST,A",
    "GPBOD,97.5,T,103.2,M,DEST,START",
    "GPWPL,4917.1612,N,12310.6412,W,DEST",
];

fn decode(body: &str) -> Option<Sentence> {
    parse(&format!("${body}*{:02X}", checksum(body))).ok()
}

#[test]
fn every_output_sentence_is_written_with_the_values_it_had() {
    for body in SENTENCES {
        let sentence = decode(body).expect(body);
        assert!(check(&sentence).is_some(), "{body} is written");
    }
}

#[test]
fn a_longitude_that_rounds_to_180_degrees_is_written_the_same_way_twice() {
    for letter in ["E", "W"] {
        let body = format!("GPWPL,4917.1612,N,17959.99999,{letter},DEST");
        let written = check(&decode(&body).expect("decodes")).expect("written");
        assert!(written.contains(",18000.0000,E,"), "{written}");
    }
}

/// A changed digit or letter is another sentence to the oracle, in every field that holds a value.
#[test]
fn the_oracle_notices_a_change_in_any_field() {
    for body in SENTENCES {
        let sentence = decode(body).expect(body);
        let fields: Vec<&str> = body.split(',').collect();
        let mut noticed = 0;
        for index in 1..fields.len() {
            let others: &[&str] = match fields[index] {
                // Status and unit letters allow one value; the change is then refused, not decoded.
                "A" => &["D", "V"],
                "V" => &["A"],
                "L" => &["R"],
                "R" => &["L"],
                "N" => &["S"],
                "S" => &["N"],
                "E" => &["W"],
                "W" => &["E"],
                "T" => &["M"],
                "M" => &["T"],
                "DEST" | "START" => &["OTHER", ""],
                _ => &["", "10.0"],
            };
            for other in others {
                let mut changed = fields.clone();
                changed[index] = other;
                if let Some(changed) = decode(&changed.join(",")) {
                    assert!(
                        !same(&sentence, &changed),
                        "{body}: field {index} {other:?}"
                    );
                    noticed += 1;
                }
            }
        }
        assert!(noticed >= 3, "{body}: only {noticed} changes decoded");
    }
}

proptest! {
    #[test]
    fn whatever_decodes_is_written_with_the_same_values(
        which in 0usize..7,
        field in 0usize..16,
        value in prop_oneof![
            "[ -~]{0,12}",
            "[0-9]{1,9}\\.[0-9]{0,6}",
            "-?[0-9]{1,6}\\.[0-9]{0,6}",
        ],
    ) {
        let mut fields: Vec<String> = SENTENCES[which].split(',').map(str::to_owned).collect();
        let index = 1 + field % (fields.len() - 1);
        fields[index] = value.replace(['*', '$', '!', '\\'], "");
        if let Some(sentence) = decode(&fields.join(",")) {
            check(&sentence);
        }
    }
}

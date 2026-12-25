//! SPEC-0005 criterion 13 and SPEC-0007 criterion 18: `parse` never panics. Run with
//! `cargo +nightly fuzz run nmea0183_parse` from `crates/ingest` (see ADR-0023).
//!
//! A random byte string almost never has a correct checksum, so it would stop at the framing check
//! and never reach the field decoders. The first byte therefore picks one of two ways to use the
//! rest: as the whole text, or as the body of a sentence that gets a correct checksum, optionally
//! behind one of the supported addresses so the decoders for each sentence type are reached. What
//! `parse` returns goes through the mapping to the store (SPEC-0031, criterion 11).

#![no_main]

use ingest::mapping::{Origin, entries};
use ingest::nmea0183::checksum;
use ingest::nmea0183::parse::parse;
use libfuzzer_sys::fuzz_target;

const ADDRESSES: [&str; 106] = [
    "GPRMC,", "GPGGA,", "GPVTG,", "HEHDT,", "SDDPT,", "SDDBT,", "GPGLL,", "GNGNS,", "GPZDA,",
    "HCHDG,", "HCHDM,", "GPTHS,", "WIMWV,", "IIMWD,", "IIVWR,", "IIMTW,", "IIVHW,", "HEROT,",
    "ERRSA,", "ERRPM,", "VWVLW,", "SDDBK,", "SDDBS,", "GPGSA,", "GPGST,", "IIOSD,", "ECAPB,",
    "ECBOD,", "GPBWC,", "GPBWR,", "GPRMB,", "ECWPL,", "GPXTE,", "GPWCV,", "GPZTG,", "GPAAM,",
    "WIMDA,", "WIMTA,", "IIVWT,", "GPGSV,", "PGRMZ,", "IIBWW,", "GPWNC,", "IIVDR,", "GPRTE,",
    "GPR00,", "HCXDR,", "GNTXT,", "GPALR,", "GPACK,", "PGRME,", "PASHR,", "AIVDM,", "AIVDO,",
    "CDDSC,", "CDDSE,",
    "GPDTM,",
    "VMVBW,",
    "RATTM,",
    "RATLL,",
    "RATLB,",
    "VDALF,",
    "RAALC,",
    "RAARC,",
    "RAACN,",
    "FRALA,",
    "IIHFB,",
    "IIITS,",
    "IITDS,",
    "IITFI,",
    "IITPC,",
    "IITPR,",
    "IITPT,",
    "LCGLC,",
    "LCLCD,",
    "OMOLN,",
    "DEDCN,",
    "TRGXA,",
    "PGRMM,",
    "PNKEP,01,",
    "PNKEP,02,",
    "PNKEP,03,",
    "PRDID,",
    "PHTRO,",
    "PSKPDPT,",
    "PSXN,20,",
    "PSXN,23,",
    "PTNL,AVR,",
    "PFEC,GPatt,",
    "PFEC,GPhve,",
    "GPAPA,",
    "GPBEC,",
    "GPXTR,",
    "GPZFO,",
    "LCGTD,",
    "LCRMA,",
    "GPTRF,",
    "GPMSK,",
    "GPMSS,",
    "GPALM,",
    "IISTN,",
    "CDFSI,",
    "CDSFI,",
    "AGHSC,",
    "IIVPW,",
    "RARSD,",
];

fn map(line: &str) {
    if let Ok(sentence) = parse(line) {
        let _ = entries(&sentence, &Origin::new("fuzz"));
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&mode, rest)) = data.split_first() else {
        return;
    };
    let Ok(text) = std::str::from_utf8(rest) else {
        return;
    };
    match mode % 3 {
        // The text as it is: framing errors, bad checksums, non-ASCII, anything.
        0 => {
            map(text);
        }
        // The text as a body with a correct checksum.
        1 => {
            map(&format!("${text}*{:02X}", checksum(text)));
        }
        // The text as the fields of a supported or unsupported sentence.
        _ => {
            let address = ADDRESSES[usize::from(mode / 3) % ADDRESSES.len()];
            let body = format!("{address}{text}");
            map(&format!("${body}*{:02X}", checksum(&body)));
        }
    }
});

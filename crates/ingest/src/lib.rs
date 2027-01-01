//! Sensor ingest: NMEA 0183, NMEA 2000 and Signal K.
//!
//! All input is untrusted. Parsers return errors and never panic; every parser is fuzzed.

pub mod grib;
pub mod mapping;
pub mod n2k;
pub mod nmea0183;
pub mod noaa_s111;
pub mod output;
pub mod receive;
pub mod record;
pub mod stream;
pub mod watch;

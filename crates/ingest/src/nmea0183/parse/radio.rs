//! Beacon receiver, almanac and radiotelephone: MSK, MSS, ALM, STN, FSI and SFI (SPEC-0121).

use super::*;

/// Who chooses a beacon receiver setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMode {
    /// `A`.
    Automatic,
    /// `M`.
    Manual,
}

/// MSK: how a beacon receiver is set. Decoding it sets nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Msk {
    /// Who sent it.
    pub talker: Talker,
    /// Beacon frequency, hertz.
    pub frequency: Option<f64>,
    /// How the frequency is chosen.
    pub frequency_mode: Option<SelectionMode>,
    /// Beacon bit rate, bits per second.
    pub bit_rate: Option<u32>,
    /// How the bit rate is chosen.
    pub bit_rate_mode: Option<SelectionMode>,
    /// Seconds between MSS reports.
    pub status_interval: Option<u32>,
}

/// MSS: what a beacon receiver hears.
#[derive(Debug, Clone, PartialEq)]
pub struct Mss {
    /// Who sent it.
    pub talker: Talker,
    /// Signal strength, dB above 1 microvolt.
    pub signal_strength: Option<f64>,
    /// Signal to noise ratio, dB.
    pub snr: Option<f64>,
    /// Beacon frequency, hertz.
    pub frequency: Option<f64>,
    /// Beacon bit rate, bits per second.
    pub bit_rate: Option<u32>,
    /// Receiver channel.
    pub channel: Option<u32>,
}

/// ALM: one satellite's almanac. The orbit and clock words are unscaled.
#[derive(Debug, Clone, PartialEq)]
pub struct Alm {
    /// Who sent it.
    pub talker: Talker,
    /// Sentences in the set.
    pub total: Option<u32>,
    /// This sentence's place.
    pub number: Option<u32>,
    /// Satellite PRN, 1 to 32.
    pub satellite: Option<u32>,
    /// GPS week.
    pub week: Option<u32>,
    /// Satellite health word.
    pub health: Option<u32>,
    /// Eccentricity word.
    pub eccentricity: Option<u32>,
    /// Almanac reference time word.
    pub reference_time: Option<u32>,
    /// Inclination word.
    pub inclination: Option<u32>,
    /// Rate of right ascension word.
    pub ascension_rate: Option<u32>,
    /// Square root of the semi-major axis word.
    pub sqrt_semi_major_axis: Option<u32>,
    /// Argument of perigee word.
    pub argument_of_perigee: Option<u32>,
    /// Longitude of the ascension node word.
    pub ascension_node: Option<u32>,
    /// Mean anomaly word.
    pub mean_anomaly: Option<u32>,
    /// Clock parameter F0 word.
    pub clock_f0: Option<u32>,
    /// Clock parameter F1 word.
    pub clock_f1: Option<u32>,
}

/// STN: which of several sources the next sentence comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct Stn {
    /// Who sent it.
    pub talker: Talker,
    /// Source number, 0 to 99.
    pub number: Option<u8>,
}

/// FSI: a radiotelephone's frequencies.
#[derive(Debug, Clone, PartialEq)]
pub struct Fsi {
    /// Who sent it.
    pub talker: Talker,
    /// Transmit frequency or channel, as sent.
    pub transmit: Option<String>,
    /// Receive frequency or channel, as sent.
    pub receive: Option<String>,
    /// Mode of operation, as sent.
    pub mode: Option<String>,
    /// Power level: 0 standby, 1 lowest, 9 highest.
    pub power: Option<u8>,
}

/// One frequency a radio scans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanChannel {
    /// Frequency or channel, as sent.
    pub frequency: Option<String>,
    /// Mode of operation, as sent.
    pub mode: Option<String>,
}

/// SFI: the frequencies a radio scans.
#[derive(Debug, Clone, PartialEq)]
pub struct Sfi {
    /// Who sent it.
    pub talker: Talker,
    /// Sentences in the set.
    pub total: Option<u32>,
    /// This sentence's place.
    pub number: Option<u32>,
    /// The pairs sent, in order; a pair with both fields empty is left out.
    pub channels: Vec<ScanChannel>,
}

/// The message counts of a set: each 1 to 999, the place not above the total.
fn set_position(total: &str, number: &str) -> Result<(Option<u32>, Option<u32>), ParseError> {
    let total = whole(total, Field::Total, 1, 999)?;
    let number = whole(number, Field::Number, 1, 999)?;
    if total
        .zip(number)
        .is_some_and(|(total, number)| number > total)
    {
        return Err(ParseError::OutOfRange(Field::Number));
    }
    Ok((total, number))
}

fn selection(text: &str) -> Result<Option<SelectionMode>, ParseError> {
    match text {
        "" => Ok(None),
        "A" => Ok(Some(SelectionMode::Automatic)),
        "M" => Ok(Some(SelectionMode::Manual)),
        _ => Err(ParseError::InvalidIndicator(Field::Mode)),
    }
}

/// Kilohertz to hertz.
fn kilohertz(text: &str) -> Result<Option<f64>, ParseError> {
    Ok(non_negative(text, Field::Frequency)?.map(|khz| khz * 1000.0))
}

pub(super) fn decode_msk(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Msk(Msk {
        talker,
        frequency: kilohertz(at(f, 0))?,
        frequency_mode: selection(at(f, 1))?,
        bit_rate: whole(at(f, 2), Field::BitRate, 0, u32::MAX)?,
        bit_rate_mode: selection(at(f, 3))?,
        status_interval: whole(at(f, 4), Field::Interval, 0, u32::MAX)?,
    }))
}

pub(super) fn decode_mss(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Mss(Mss {
        talker,
        signal_strength: number(at(f, 0), Field::Signal)?,
        snr: number(at(f, 1), Field::Signal)?,
        frequency: kilohertz(at(f, 2))?,
        bit_rate: whole(at(f, 3), Field::BitRate, 0, u32::MAX)?,
        channel: whole(at(f, 4), Field::Channel, 0, u32::MAX)?,
    }))
}

/// A word of up to 24 bits written in hexadecimal.
fn hex_word(text: &str) -> Result<Option<u32>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ParseError::InvalidNumber(Field::Almanac));
    }
    match u32::from_str_radix(text, 16) {
        Ok(value) if value <= 0x00FF_FFFF => Ok(Some(value)),
        _ => Err(ParseError::OutOfRange(Field::Almanac)),
    }
}

pub(super) fn decode_alm(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let (total, number) = set_position(at(f, 0), at(f, 1))?;
    Ok(Sentence::Alm(Alm {
        talker,
        total,
        number,
        satellite: whole(at(f, 2), Field::Satellite, 1, 32)?,
        week: whole(at(f, 3), Field::Almanac, 0, 9999)?,
        health: hex_word(at(f, 4))?,
        eccentricity: hex_word(at(f, 5))?,
        reference_time: hex_word(at(f, 6))?,
        inclination: hex_word(at(f, 7))?,
        ascension_rate: hex_word(at(f, 8))?,
        sqrt_semi_major_axis: hex_word(at(f, 9))?,
        argument_of_perigee: hex_word(at(f, 10))?,
        ascension_node: hex_word(at(f, 11))?,
        mean_anomaly: hex_word(at(f, 12))?,
        clock_f0: hex_word(at(f, 13))?,
        clock_f1: hex_word(at(f, 14))?,
    }))
}

pub(super) fn decode_stn(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Stn(Stn {
        talker,
        number: whole_u8(at(f, 0), Field::Number, 0, 99)?,
    }))
}

pub(super) fn decode_fsi(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Fsi(Fsi {
        talker,
        transmit: plain_text(at(f, 0), Field::Frequency)?,
        receive: plain_text(at(f, 1), Field::Frequency)?,
        mode: plain_text(at(f, 2), Field::Mode)?,
        power: whole_u8(at(f, 3), Field::Power, 0, 9)?,
    }))
}

pub(super) fn decode_sfi(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let (pairs, rest) = f.get(2..).unwrap_or_default().as_chunks::<2>();
    if !rest.is_empty() {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    let mut channels = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let channel = ScanChannel {
            frequency: plain_text(pair[0], Field::Frequency)?,
            mode: plain_text(pair[1], Field::Mode)?,
        };
        if channel.frequency.is_some() || channel.mode.is_some() {
            channels.push(channel);
        }
    }
    let (total, number) = set_position(at(f, 0), at(f, 1))?;
    Ok(Sentence::Sfi(Sfi {
        talker,
        total,
        number,
        channels,
    }))
}

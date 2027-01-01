//! A message to be sent, and one that was received (`mail-parser`, ADR-0055).

use mail_parser::MessageParser;

use crate::{Error, base64, smtp};

#[cfg(test)]
mod tests;

/// A message of text to one person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outgoing<'a> {
    /// The sender's address.
    pub from: &'a str,
    /// The address it goes to.
    pub to: &'a str,
    /// Its subject, of one line.
    pub subject: &'a str,
    /// Its text. Nothing is added to it.
    pub body: &'a str,
    /// When it is written, in seconds since 1970-01-01 UTC.
    pub date: i64,
    /// What tells it from every other message of this sender.
    pub id: &'a str,
}

/// Writes a message, ready to be given to [`smtp::Smtp::send`].
///
/// # Errors
///
/// When an address is not one, or the subject has more than one line.
pub fn compose(message: &Outgoing<'_>) -> Result<Vec<u8>, Error> {
    let Outgoing {
        from,
        to,
        subject,
        body,
        date,
        id,
    } = *message;
    let (from, to) = (smtp::address(from)?, smtp::address(to)?);
    let subject = crate::plain(subject, "the subject")?;
    let id = crate::plain(id, "the message's name")?;
    let domain = from
        .split_once('@')
        .map_or("localhost", |(_, domain)| domain);
    let (subject, kind) = if subject.is_ascii() {
        (subject.to_owned(), "us-ascii")
    } else {
        (
            format!("=?utf-8?B?{}?=", base64(subject.as_bytes())),
            "utf-8",
        )
    };
    let kind = if body.is_ascii() { kind } else { "utf-8" };
    let transfer = if body.is_ascii() { "7bit" } else { "8bit" };
    let mut written = format!(
        "From: <{from}>\r\nTo: <{to}>\r\nSubject: {subject}\r\nDate: {}\r\n\
         Message-ID: <{id}@{domain}>\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset={kind}\r\nContent-Transfer-Encoding: {transfer}\r\n\r\n",
        date_text(date)
    );
    for line in body.lines() {
        written.push_str(line);
        written.push_str("\r\n");
    }
    Ok(written.into_bytes())
}

/// A date as RFC 5322 writes it, in UTC.
fn date_text(seconds: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // Within the years that four digits write.
    let seconds = seconds.clamp(0, 253_402_300_799);
    let (days, time) = (seconds / 86_400, seconds % 86_400);
    // The Gregorian date, with the year starting in March.
    let shifted = days + 719_468;
    let (era, of_era) = (shifted / 146_097, shifted % 146_097);
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let from_march = (5 * of_year + 2) / 153;
    let day = of_year - (153 * from_march + 2) / 5 + 1;
    let month = (from_march + 2) % 12;
    let year = year_of_era + era * 400 + i64::from(month < 2);
    let weekday = DAYS[usize::try_from(days % 7).unwrap_or(0)];
    let month = MONTHS[usize::try_from(month).unwrap_or(0)];
    format!(
        "{weekday}, {day:02} {month} {year} {:02}:{:02}:{:02} +0000",
        time / 3_600,
        time / 60 % 60,
        time % 60
    )
}

/// A file attached to a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    /// The name it was given, if any.
    pub name: String,
    /// Its bytes.
    pub data: Vec<u8>,
}

/// A message that was received, or its header alone.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Received {
    /// The sender's address, in small letters.
    pub from: String,
    /// The subject.
    pub subject: String,
    /// When its sender says it was written, in seconds since 1970-01-01 UTC.
    pub date: Option<i64>,
    /// Its text.
    pub text: String,
    /// What is attached to it.
    pub attachments: Vec<Attachment>,
}

/// Reads a message; `None` when the bytes are not one.
#[must_use]
pub fn read(bytes: &[u8]) -> Option<Received> {
    let message = MessageParser::default().parse(bytes)?;
    let from = message
        .from()
        .and_then(|from| from.first())
        .and_then(|from| from.address())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let attachments = message
        .attachments()
        .filter(|part| !part.is_multipart() && !part.is_message())
        .map(|part| Attachment {
            name: part.attachment_name().unwrap_or_default().to_owned(),
            data: part.decoded().into_owned(),
        })
        .collect();
    Some(Received {
        from,
        subject: message.subject().unwrap_or_default().to_owned(),
        date: message.date().map(|date| date.to_timestamp()),
        text: message
            .body_text(0)
            .map(|text| text.into_owned())
            .unwrap_or_default(),
        attachments,
    })
}

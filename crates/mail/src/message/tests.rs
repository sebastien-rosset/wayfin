//! SPEC-0287: messages.

use super::{Outgoing, compose, read};

fn outgoing<'a>(subject: &'a str, body: &'a str) -> Outgoing<'a> {
    Outgoing {
        from: "boat@example.com",
        to: "query@saildocs.com",
        subject,
        body,
        // 2026-12-31 23:30:05 UTC.
        date: 1_798_759_805,
        id: "1",
    }
}

/// Criterion 1: the request is the whole of the body, with no footer.
#[test]
fn a_request_is_written_with_nothing_added() {
    let written = compose(&outgoing(
        "forecast",
        "send GFS:47N,50N,130W,125W|1,1|0,6..72|WIND",
    ));
    assert_eq!(
        String::from_utf8(written.unwrap()).unwrap(),
        "From: <boat@example.com>\r\nTo: <query@saildocs.com>\r\nSubject: forecast\r\n\
         Date: Thu, 31 Dec 2026 23:30:05 +0000\r\nMessage-ID: <1@example.com>\r\n\
         MIME-Version: 1.0\r\nContent-Type: text/plain; charset=us-ascii\r\n\
         Content-Transfer-Encoding: 7bit\r\n\r\n\
         send GFS:47N,50N,130W,125W|1,1|0,6..72|WIND\r\n"
    );
}

/// Criterion 1: text that is not ASCII arrives as it was written.
#[test]
fn text_that_is_not_ascii_is_read_back() {
    let written = compose(&outgoing("Arrivée à Brest", "Tout va bien à bord.")).unwrap();
    let read = read(&written).unwrap();
    assert_eq!(read.subject, "Arrivée à Brest");
    assert_eq!(read.text, "Tout va bien à bord.\r\n");
    assert_eq!(read.date, Some(1_798_759_805));
    assert_eq!(read.from, "boat@example.com");
}

/// Criteria 4 and 9: a subject cannot add a header, and an attachment is given with its bytes.
#[test]
fn a_subject_of_two_lines_is_refused_and_an_attachment_is_read() {
    assert!(compose(&outgoing("a\r\nBcc: x@y", "b")).is_err());
    let received = read(
        b"From: Saildocs <Query-Reply@Saildocs.com>\r\nSubject: GFS:1N\r\n\
          Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\n\r\nnotes\r\n--b\r\n\
          Content-Type: application/octet-stream\r\n\
          Content-Disposition: attachment; filename=\"a.grb\"\r\n\
          Content-Transfer-Encoding: base64\r\n\r\nR1JJQg==\r\n--b--\r\n",
    )
    .unwrap();
    assert_eq!(received.from, "query-reply@saildocs.com");
    assert_eq!(received.text, "notes");
    assert_eq!(received.attachments[0].name, "a.grb");
    assert_eq!(received.attachments[0].data, b"GRIB");
}

/// Criterion 1: the date is the Gregorian calendar's, on every day for centuries.
#[test]
fn every_day_is_dated_by_the_calendar() {
    let leap = |year: i64| year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // 1 January 1970 was a Thursday.
    let mut weekdays = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"]
        .iter()
        .cycle();
    let mut seconds = 0;
    for year in 1970..2500 {
        let february = if leap(year) { 29 } else { 28 };
        let lengths = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        for (month, length) in months.iter().zip(lengths) {
            for day in 1..=length {
                let weekday = weekdays.next().unwrap();
                assert_eq!(
                    super::date_text(seconds + 3_723),
                    format!("{weekday}, {day:02} {month} {year} 01:02:03 +0000")
                );
                seconds += 86_400;
            }
        }
    }
    assert_eq!(super::date_text(-1), "Thu, 01 Jan 1970 00:00:00 +0000");
    assert_eq!(
        super::date_text(i64::MAX),
        "Fri, 31 Dec 9999 23:59:59 +0000"
    );
}

/// Criterion 9: a message attached to a message is not taken for a file.
#[test]
fn an_attached_message_is_not_a_file() {
    let read = read(
        b"From: a@example.com\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n\
          --b\r\nContent-Type: message/rfc822\r\n\r\nSubject: inner\r\n\r\nhello\r\n\
          --b\r\nContent-Type: application/octet-stream\r\n\
          Content-Disposition: attachment; filename=a.grb\r\n\r\nGRIB\r\n--b--\r\n",
    )
    .unwrap();
    assert_eq!(read.attachments.len(), 1, "{:?}", read.attachments);
    assert_eq!(read.attachments[0].name, "a.grb");
}

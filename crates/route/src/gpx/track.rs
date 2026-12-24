//! One GPX track, written point by point as it is read (SPEC-0105).

use std::io::{self, Write};

use geodesy::Position;

use super::writer::{escaped, open};

/// Writes a document with one `trk`. Nothing is written before the first point.
#[derive(Debug)]
pub struct TrackWriter<W> {
    out: W,
    name: String,
    points: u64,
}

impl<W: Write> TrackWriter<W> {
    /// A track of this name; the time of its first point follows the name.
    pub fn new(out: W, name: &str) -> Self {
        Self {
            out,
            name: name.to_owned(),
            points: 0,
        }
    }

    /// Adds a point at a UTC time as XML writes it, in a new segment if asked.
    ///
    /// # Errors
    ///
    /// When the output cannot be written to.
    pub fn point(&mut self, position: Position, time: &str, new_segment: bool) -> io::Result<()> {
        let mut text = String::new();
        if self.points == 0 {
            text = format!(
                concat!(
                    r#"<?xml version="1.0" encoding="UTF-8"?>"#,
                    "\n",
                    r#"<gpx version="1.1" creator="engine" xmlns="http://www.topografix.com/GPX/1/1">"#,
                    "\n<trk><name>{} {}</name>\n<trkseg>\n"
                ),
                escaped(&self.name),
                escaped(time)
            );
        } else if new_segment {
            text.push_str("</trkseg>\n<trkseg>\n");
        }
        open(&mut text, "trkpt", position);
        text.push_str("<time>");
        text.push_str(&escaped(time));
        text.push_str("</time></trkpt>\n");
        self.out.write_all(text.as_bytes())?;
        self.points += 1;
        Ok(())
    }

    /// Ends the document and says how many points it has.
    ///
    /// # Errors
    ///
    /// When the output cannot be written to.
    pub fn finish(mut self) -> io::Result<u64> {
        if self.points > 0 {
            self.out.write_all(b"</trkseg></trk>\n</gpx>\n")?;
            self.out.flush()?;
        }
        Ok(self.points)
    }
}

//! Any bytes as what a server says, in each protocol (SPEC-0287).
#![no_main]

use std::io::{self, Cursor, Read, Write};

use libfuzzer_sys::fuzz_target;
use mail::{imap::Imap, pop3::Pop3, smtp::Smtp};

/// Says the bytes, whatever is sent.
struct Server<'a>(Cursor<&'a [u8]>);

impl Read for Server<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.0.read(into)
    }
}

impl Write for Server<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn server(data: &[u8]) -> Server<'_> {
    Server(Cursor::new(data))
}

const MOST: usize = 1 << 16;

fuzz_target!(|data: &[u8]| {
    let Some((&which, data)) = data.split_first() else {
        return;
    };
    match which % 3 {
        0 => {
            let Ok(mut smtp) = Smtp::new(server(data)) else {
                return;
            };
            let _ = smtp.hello("boat");
            let _ = smtp.sign_in("u", "p");
            let _ = smtp.send("a@b.c", "d@e.f", b"x");
            let _ = smtp.starttls();
        }
        1 => {
            let Ok(mut pop) = Pop3::new(server(data)) else {
                return;
            };
            let _ = pop.sign_in("u", "p");
            let _ = pop.list();
            let _ = pop.header(1, MOST);
            let _ = pop.retrieve(1, MOST);
            let _ = pop.quit();
        }
        _ => {
            let Ok(mut imap) = Imap::new(server(data)) else {
                return;
            };
            let _ = imap.sign_in("u", "pé");
            let _ = imap.examine_inbox();
            let _ = imap.search_from("a@b.c", 1);
            let _ = imap.header(1, MOST);
            let _ = imap.retrieve(1, MOST);
        }
    }
});

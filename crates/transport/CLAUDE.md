# transport

Threads, sockets and serial ports for NMEA 0183 input and output (ADR-0028). Every decision about a byte stream
(framing, baud detection, reconnection, replay) is `ingest::stream`; this crate only does the I/O and calls it.

- Not a core crate (ADR-0014): it opens files and sockets. Only `engine` may depend on it.
- One standard thread per connection, reads that time out every `poll`; no async runtime, except inside
  the Bluetooth thread, whose crate has no other interface (ADR-0047). Nothing of it leaves the crate.
- A slow consumer loses lines (counted), never stalls a reader, and never loses a state event.
- Every endpoint sets a read timeout; a test checks that `stop` returns within a second.
- No `unsafe` here.
- Only an `ingest::output::Sentence` can be written (SPEC-0144): the guard makes it. A CAN interface is
  given only the guard's `Frames`, each frame as one record (SPEC-0251). Never add a way to
  write bytes of the caller's own, and never keep a sentence across a reconnection. A Bluetooth notification
  (SPEC-0232) is not an output to the boat's instruments and is not such a write.

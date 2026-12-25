# SPEC-0130: NMEA 2000 messages: AIS management, radio, DSC calls and tracked targets

- **Charter job:** Navigate
- **Issue:** part of #81
- **Builds on:** SPEC-0128 (typed messages)

## User story

As a watchkeeper, I want the calls, radio settings and radar targets my instruments share, so that nothing sent to the boat is lost.

## Behaviour

18 definitions get a message, by the rules of SPEC-0128.

| PGN | Definitions |
|---|---|
| 128520 | Tracked Target Data |
| 129792 | AIS DGNSS Broadcast Binary Message |
| 129796 | AIS Acknowledge |
| 129799 | Radio Frequency/Mode/Power |
| 129800 | AIS UTC/Date Inquiry |
| 129803 | AIS Interrogation |
| 129804 | AIS Assignment Mode Command |
| 129805 | AIS Data Link Management Message |
| 129806 | AIS Channel Management |
| 129807 | AIS Class B Group Assignment |
| 129808 | DSC Distress Call Information; DSC Distress Acknowledgement or Relay; DSC Call Information |
| 129811 | AIS Single Slot Binary Message (Deprecated) |
| 129812 | AIS Multi Slot Binary Message (Deprecated) |
| 129814 | AIS Single Slot Binary Message |
| 129815 | AIS Multi Slot Binary Message |
| 129816 | AIS Acknowledge (Binary) |

## Acceptance criteria

1. SPEC-0128's criteria hold for each of these definitions: its own message, absent stays absent, and no payload
   panics.

## Decisions

1. **A DSC call (129808) is read and raises nothing.** Raising the alerts of SPEC-0109 from it is #420.

## Out of scope

Putting these values in the store, showing them, and sending any message or command.

## Sources

The vendored canboat 9.2.0 database. No NMEA standard or manufacturer's confidential document was read.

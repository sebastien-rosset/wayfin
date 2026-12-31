# SPEC-0236: A crew member marks when they are at the helm

- **Charter job:** Review
- **Owner:** product owner
- **Decision records:** ADR-0043, ADR-0003
- **Issues:** #1066, #1067
- **Builds on:** SPEC-0232 (the watch link), SPEC-0235 (the watch's pages), SPEC-0212 (wrist and rudder)

## User story

As a helm, I want to say on my watch that I have taken the wheel or left it, so that only my time at
the helm is set beside the rudder.

## The mark

A watch holds one of three states: not said, at the helm, off the helm. It starts as not said each
time the app is opened.

Either of two gestures changes it: holding START (upper right) for 1 s, or touching and holding the
screen. The first one, and each one after being off, says at the helm; the next says off the helm. The
watch vibrates once for at the helm and twice for off it, and every page shows the state once it has
been said.

Each record of SPEC-0232 carries the state of its window in bits that are free today: bits 4 and 5 of
the byte with the tenth of a second (0 not said, 1 at the helm, 2 off the helm). Bits 0 to 3 stay the
tenth, bit 6 is zero and bit 7 stays the mark of the oldest record. So the mark is queued, sent again
and confirmed as the record is, and needs no message of its own.

## START and the recording

START does what it does in Garmin's own activities: a press starts the recording, and the next press
stops it. A stopped recording waits, and the watch offers Resume, Save and Discard, with Resume first.
This replaces pressing START twice within 3 s to save.

## Acceptance criteria

Not implemented: #1067, criteria 1 to 6

Not implemented: #1066, criteria 7 and 8

Not implemented: #914, criterion 9

1. **Given** START held for 1 s, **then** the state changes, and no recording is started or saved.
2. **Given** START pressed for less than 1 s with no recording, **then** the recording starts; with a
   recording running, **then** it stops at once, and the watch offers Resume, Save and Discard. The
   state of the mark stays.
3. **Given** a stopped recording, **then** Resume continues it, Save saves it, and Discard drops it
   only after a second question.
4. **Given** a touch held on the screen, on any page, **then** the state changes; **given** a tap or a
   swipe, **then** nothing does.
5. **Given** a change of state, **then** the watch vibrates once for at the helm and twice for off it,
   and the page shows the new state.
6. **Given** a state, **then** every record sampled while it holds carries it, including records sent
   later because the boat was out of range.
7. **Given** a record's byte with the state 3, a tenth above 9 or bit 6 set, **then** the record is
   refused and nothing panics (fuzz target).
8. **Given** a record with a state, **then** the session's file keeps it with the record.
9. **Given** a session in which a watch said it was at the helm, **then** `engine wrist` compares only
   that time; **given** one in which it never said, **then** it compares all of it.

## Design

No frames yet. The state is a line of text on each page of SPEC-0235, "At helm" or "Off helm".

## Budgets

None in `goals/budgets.toml` applies.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 6 | `garmin/source/tests` | unit |
| 7, 8 | `ingest::watch::tests`, `engine::watches::tests` | unit, fuzz |
| 9 | `engine wrist` | replay |

## Out of scope

- Spoken notes. The watch's microphone can record, but not turn speech into text, so it would need the
  boat to do that; a button says the two things wanted now.
- The mark in the watch's activity file, for a session with no boat computer: #1068.
- Other activities (winch, bow), and the mark as a value in `engine-api`: as in SPEC-0232, these follow
  from what the sessions show.

## Decisions

Merging accepts them as written.

1. **The mark rides in each record.** Alternative: a message sent once per change, which needs its own
   queue and confirmation, and a lost one would mislabel everything after it. Cost if wrong: two more
   states need another bit.
2. **A change takes a hold, not a press.** A press of START starts and stops the recording, and a bent wrist
   or spray pushes a button or taps the screen by itself. A hold can still happen by accident; the
   vibration says so, and another hold undoes it.
3. **Holding START may belong to the watch.** On a fēnix 8 it opens Garmin's voice commands by default,
   and whether an open app gets it first is not known. If it does not, the wearer changes the watch's
   shortcut (Settings, System, Shortcuts) or uses the screen. This is tried on the watch before #1067 is
   closed.
4. **Only the time at the helm is compared** once a watch has said it was there. Alternative: compare
   everything and report the two apart. Off the helm the wrist says nothing about the rudder.
5. **One press stops, as in Garmin's activities.** It was two presses, so that a bent wrist could not
   end a recording. Now a stray press stops it until someone resumes, and the activity file has a gap;
   nothing is saved or discarded without a choice. The records sent to the boat do not stop.

# SPEC-0136: NMEA 2000 messages: Fusion audio

- **Charter job:** Monitor
- **Issue:** part of #81
- **Builds on:** SPEC-0128 (typed messages)

## User story

As the crew of a boat with a Fusion stereo on NMEA 2000, I want its state readable, so that a later panel can show what is playing.

## Behaviour

74 definitions get a message, by the rules of SPEC-0128.

| PGN | Definitions |
|---|---|
| 126720 | Fusion: Media Control; Fusion: Sirius Control; Fusion: Set Source; Fusion: Set Mute; Fusion: Set Zone Volume; Fusion: Set All Volumes; Fusion: Set Power; Fusion: Menu Action Command; Fusion: Request Menu Count; Fusion: Request Menu Items; Fusion: Request Menu Lock ID; Fusion: Set Setting; Fusion: Tuner Command; Fusion: Set Aux Gain; Fusion: Set Balance; Fusion: Set Low Pass Filter; Fusion: Set Sublevel; Fusion: Set Volume Limit; Fusion: Set Zone Name; Fusion: Set Equalizer; Fusion: Set All Sublevels; Fusion: Set Device Name |
| 130820 | Fusion: Versions; Fusion: Source; Fusion: Source Count; Fusion: Media; Fusion: Track Name; Fusion: Artist Name; Fusion: Album Name; Fusion: Device Name; Fusion: Zone Name; Fusion: Speed Volume Current Speed; Fusion: Ignition Switch State; Fusion: Menu Lock ID; Fusion: RDS Data; Fusion: Multiroom; Fusion: Multiroom Status; Fusion: Processing Bypass; Fusion: Mono; Fusion: Track Position; Fusion: Tuner; Fusion: Marine Tuner; Fusion: Marine Squelch; Fusion: Marine Scan Mode; Fusion: Menu Item; Fusion: Aux Gain; Fusion: USB Repeat Status; Fusion: Setting; Fusion: Settings; Fusion: Mute; Fusion: Balance; Fusion: Low Pass Filter; Fusion: Sublevels; Fusion: EQ; Fusion: Volume Limits; Fusion: Volumes; Fusion: Capabilities; Fusion: Line Level Control; Fusion: Power State; Fusion: SiriusXM; Fusion: SiriusXM Channel; Fusion: SiriusXM Title; Fusion: SiriusXM Artist; Fusion: SiriusXM Content Info; Fusion: SiriusXM Category; Fusion: SiriusXM Signal; Fusion: SiriusXM Presets; Fusion: Menu Action Status; Fusion: Menu Count; Fusion: Loudness; Fusion: Zone Capabilities Extended; Fusion: External Amp Gain; Fusion: Internal Amp Gain; Fusion: System Capabilities |

## Acceptance criteria

1. SPEC-0128's criteria hold for each of these definitions: its own message, absent stays absent, and no payload
   panics.

## Decisions

1. **Audio commands are read and never sent.**

## Out of scope

Putting these values in the store, showing them, and sending any message or command.

With this group #81 is finished. What it leaves: messages the database does not define (#490, #491), joining the
transport protocol (#454), and using the values (#492). Without a message by rule: definitions that carry only a
field of unnamed data (all of Honda and Suzuki, most of Yamaha, some others), and Simnet's magnetic field
(65350), which names no manufacturer.

## Sources

The vendored canboat 9.2.0 database, whose layouts of manufacturer messages were worked out from observed devices. No NMEA standard or manufacturer's confidential document was read.

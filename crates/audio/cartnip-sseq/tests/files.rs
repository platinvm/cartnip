//! `music.sseq` was assembled by `tools/make_fixtures.py`, and `music.fields` is what ndspy 4.2.0
//! makes of it: the offset, length and meaning of every command it reaches. The same program read
//! the sequences of three DS games (4731 of them, never committed), see the pull request.

use cartnip_core::{Confidence, Probe};
use cartnip_sseq::{decode_event, Event, Prefix, Sseq, SseqExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/music.sseq");
const FIELDS: &str = include_str!("../../../../testdata/music.fields");

/// One line in the form of `music.fields`.
fn line(at: u64, next: u64, event: &Event) -> String {
    let what = match *event {
        Event::Note {
            pitch,
            velocity,
            duration,
        } => format!("note {pitch} {velocity} {duration}"),
        Event::Rest(d) => format!("rest {d}"),
        Event::Program { bank, instrument } => format!("program {bank} {instrument}"),
        Event::OpenTrack { track, offset } => format!("track {track} {offset}"),
        Event::Jump(o) => format!("jump {o}"),
        Event::Call(o) => format!("call {o}"),
        Event::Prefixed {
            prefix: Prefix::Random { .. },
            command,
            ..
        } => format!("prefixed 160 {command}"),
        Event::Prefixed {
            prefix: Prefix::Variable(_),
            command,
            ..
        } => format!("prefixed 161 {command}"),
        Event::If => "if".into(),
        Event::Variable {
            op,
            variable,
            value,
        } => format!("variable {op} {variable} {value}"),
        Event::LoopStart(n) => format!("loopstart {n}"),
        Event::LoopEnd => "loopend".into(),
        Event::Return => "return".into(),
        Event::AllocateTracks(bits) => format!("alloc {bits}"),
        Event::End => "end".into(),
        Event::Command { command, value } => format!("command {command} {value}"),
        _ => unreachable!("a command added later needs a line here"),
    };
    format!("{at} {} {what}", next - at)
}

#[test]
fn commands_match_what_ndspy_reads() {
    let sseq = FILE.as_sseq().unwrap();
    assert_eq!(FIELDS.lines().count(), 71);
    for expected in FIELDS.lines() {
        let at: u64 = expected.split(' ').next().unwrap().parse().unwrap();
        let (event, next) = sseq.event_at(at).unwrap();
        assert_eq!(line(at, next, &event), expected);
    }
}

#[test]
fn walking_from_the_start_finds_every_command_and_ignores_the_padding() {
    let sseq = FILE.as_sseq().unwrap();
    // ndspy reaches everything in the file, so the walk sees the same commands.
    let walked: Vec<String> = sseq
        .events()
        .map(|e| e.unwrap())
        .map(|(at, e)| line(at, sseq.event_at(at).unwrap().1, &e))
        .collect();
    let expected: Vec<&str> = FIELDS.lines().collect();
    assert_eq!(walked, expected);
    // The file is padded to four bytes, which are not commands.
    assert_eq!(FILE.len() % 4, 0);
}

#[test]
fn values_ndspy_does_not_show() {
    let sseq = FILE.as_sseq().unwrap();
    let at = |offset| sseq.event_at(offset).unwrap().0;
    // The velocity keeps the bit that ndspy calls a flag.
    assert_eq!(
        at(23),
        Event::Note {
            pitch: 0,
            velocity: 0xFF,
            duration: 300
        }
    );
    assert_eq!(
        at(148),
        Event::Prefixed {
            prefix: Prefix::Random { min: -3, max: 20 },
            command: 62,
            first: Some(80)
        }
    );
    assert_eq!(
        at(173),
        Event::Prefixed {
            prefix: Prefix::Variable(3),
            command: 0xB3,
            first: Some(2)
        }
    );
    assert_eq!(
        at(181),
        Event::Prefixed {
            prefix: Prefix::Variable(7),
            command: 0x80,
            first: None
        }
    );
    assert_eq!(
        at(11),
        Event::Command {
            command: 0xE3,
            value: 0xFFF0
        }
    );
}

#[test]
fn modulation_delay_has_two_bytes() {
    // ndspy reads one, NitroStudio2 and SSEQPlayer two, and the sequences of three games only
    // decode to the end with two.
    let (event, next) = decode_event(&&[0xE0, 0x34, 0x12, 0xFF][..], 0).unwrap();
    assert_eq!(
        (event, next),
        (
            Event::Command {
                command: 0xE0,
                value: 0x1234
            },
            3
        )
    );
}

#[test]
fn numbers_may_be_padded_and_are_at_most_four_bytes() {
    // ndspy counts a padded 48 as one byte long, and the games have such numbers.
    let (event, next) = decode_event(&&[0x3C, 0x40, 0x80, 0x30][..], 0).unwrap();
    assert_eq!(next, 4);
    assert_eq!(
        event,
        Event::Note {
            pitch: 0x3C,
            velocity: 0x40,
            duration: 48
        }
    );
    let four = decode_event(&&[0x80, 0xFF, 0xFF, 0xFF, 0x7F][..], 0).unwrap();
    assert_eq!(four, (Event::Rest(0x0FFF_FFFF), 5));
    assert!(decode_event(&&[0x80, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F][..], 0).is_err());
}

#[test]
fn unknown_and_cut_commands_are_errors() {
    for command in [0x82, 0x90, 0x96, 0xA3, 0xAE, 0xBE, 0xD7, 0xE2, 0xE4, 0xFB] {
        assert!(decode_event(&&[command, 0, 0, 0, 0, 0][..], 0).is_err());
    }
    // A prefix needs a command with a value behind it.
    for command in [0x93, 0x94, 0xA0, 0xA2, 0xD4, 0xFC, 0xFF] {
        assert!(decode_event(&&[0xA1, command, 0, 0, 0, 0][..], 0).is_err());
    }
    assert!(decode_event(&&[][..], 0).is_err());
    assert!(decode_event(&&[0x3C][..], 1).is_err());
    assert!(decode_event(&&[0x3C][..], u64::MAX).is_err());
}

#[test]
fn every_command_cut_short_is_an_error() {
    let sseq = FILE.as_sseq().unwrap();
    let data = sseq.data().to_vec();
    for expected in FIELDS.lines() {
        let mut f = expected.split(' ');
        let (at, len): (usize, usize) = (
            f.next().unwrap().parse().unwrap(),
            f.next().unwrap().parse().unwrap(),
        );
        for cut in at + 1..at + len {
            assert!(
                decode_event(&&data[..cut][..], at as u64).is_err(),
                "{expected} cut at {cut}"
            );
        }
    }
}

#[test]
fn probe_knows_the_file() {
    assert_eq!(Sseq::probe(&FILE), Confidence::Certain);
    assert_eq!(Sseq::probe(&&FILE[4..]), Confidence::No);
}

/// Every way in that does not panic or allocate much.
fn walk(data: &[u8]) {
    let Ok(sseq) = data.as_sseq() else { return };
    assert!(sseq.data().len() <= data.len());
    let mut count = 0;
    for event in sseq.events() {
        count += 1;
        // Every command takes at least a byte, so a walk cannot be longer than the data.
        assert!(count <= data.len());
        if event.is_err() {
            break;
        }
    }
    for at in 0..data.len() as u64 {
        let _ = sseq.event_at(at);
    }
}

#[test]
fn damaged_and_cut_sequences_never_panic() {
    // The header is checked as a whole: the size in it says where the commands end.
    for end in 0..FILE.len() {
        assert!(FILE[..end].as_sseq().is_err(), "cut at {end}");
    }
    let mut data = FILE.to_vec();
    for at in 0..data.len() {
        for value in [0, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
            let original = std::mem::replace(&mut data[at], value);
            walk(&data);
            data[at] = original;
        }
    }
    // A size that says more than the file holds, and a start past the size.
    for (at, value) in [(8, u32::MAX), (8, 0x10), (0x18, 0), (0x18, u32::MAX)] {
        let mut data = FILE.to_vec();
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        assert!(data.as_sseq().is_err());
    }
}

#[test]
fn several_extreme_header_fields_at_once_are_errors() {
    let mut data = FILE.to_vec();
    for at in [8, 0x14, 0x18] {
        data[at..at + 4].fill(0xFF);
    }
    assert!(data.as_sseq().is_err());
    assert!(decode_event(&&data[..], u64::MAX - 1).is_err());
}

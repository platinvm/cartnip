//! `effects.ssar` was assembled by `tools/make_fixtures.py`, and `effects.fields` is what ndspy
//! 4.2.0 reads from it: the table, and the offset, length and meaning of every command it reaches
//! from the start of the sequences. No real game archive was available to try.

use cartnip_core::{Confidence, Probe};
use cartnip_ssar::{Event, Prefix, Sequence, Ssar, SsarExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/effects.ssar");
const FIELDS: &str = include_str!("../../../../testdata/effects.fields");

/// One command in the form of `effects.fields`.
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
    format!("event {at} {} {what}", next - at)
}

fn numbers(line: &str) -> Vec<i64> {
    line.split(' ')
        .skip(1)
        .map(|n| n.parse().unwrap())
        .collect()
}

#[test]
fn sequences_and_commands_match_what_ndspy_reads() {
    let ssar = FILE.as_ssar().unwrap();
    let sequences = FIELDS.lines().filter(|l| l.starts_with("sequence")).count();
    assert_eq!(ssar.len(), sequences);
    assert!(!ssar.is_empty());
    for (i, expected) in FIELDS.lines().take(sequences).enumerate() {
        let f = numbers(expected);
        assert_eq!(f[0] as usize, i);
        let got = ssar.get(i).unwrap();
        let start = if f[1] == -1 { None } else { Some(f[1] as u32) };
        let want = Sequence {
            start,
            bank: f[2] as u16,
            volume: f[3] as u8,
            channel_pressure: f[4] as u8,
            polyphonic_pressure: f[5] as u8,
            player: f[6] as u8,
        };
        assert_eq!(got, want, "{expected}");
    }
    assert!(ssar.get(ssar.len()).is_err());
    assert!(ssar.get(usize::MAX).is_err());
    for expected in FIELDS.lines().skip(sequences) {
        let at: u64 = expected.split(' ').nth(1).unwrap().parse().unwrap();
        let (event, next) = ssar.event_at(at).unwrap();
        assert_eq!(line(at, next, &event), expected);
    }
}

#[test]
fn a_sequence_can_be_followed_from_its_start() {
    let ssar = FILE.as_ssar().unwrap();
    let start = ssar.get(0).unwrap().start.unwrap().into();
    let events: Vec<Event> = ssar
        .events(start)
        .map(|e| e.unwrap().1)
        .take_while(|e| *e != Event::End)
        .collect();
    assert_eq!(events.len(), 4);
    assert_eq!(
        events[0],
        Event::Program {
            bank: 0,
            instrument: 3
        }
    );
    // The walk runs on into the next sequence, which is why callers stop at the end.
    assert!(ssar.events(start).count() > 5);
    // Past the end is nothing, not an error.
    assert_eq!(ssar.events(ssar.data().len() as u64).count(), 0);
    assert_eq!(ssar.events(u64::MAX).count(), 0);
}

#[test]
fn probe_knows_the_archive() {
    assert_eq!(Ssar::probe(&FILE), Confidence::Certain);
    assert_eq!(Ssar::probe(&&FILE[4..]), Confidence::No);
}

#[test]
fn impossible_tables_are_rejected() {
    let set = |at: usize, value: u32| {
        let mut data = FILE.to_vec();
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        data
    };
    // A count that the file cannot hold, and commands that start inside the table or after the end.
    assert!(set(0x1C, u32::MAX).as_ssar().is_err());
    assert!(set(0x1C, FILE.len() as u32 / 12).as_ssar().is_err());
    assert!(set(0x18, 0x20).as_ssar().is_err());
    assert!(set(0x18, FILE.len() as u32 + 1).as_ssar().is_err());
    assert!(set(8, FILE.len() as u32 + 1).as_ssar().is_err());
    // A negative offset other than -1 is not a slot that is not used.
    let mut data = set(0x20, (-2i32) as u32);
    assert!(data.as_ssar().unwrap().get(0).is_err());
    data[0x20..0x24].copy_from_slice(&(-1i32).to_le_bytes());
    assert_eq!(data.as_ssar().unwrap().get(0).unwrap().start, None);
}

/// Every way in that does not panic or allocate much.
fn walk(data: &[u8]) {
    let Ok(ssar) = data.as_ssar() else { return };
    // A damaged count cannot promise more sequences than the file has room for.
    assert!(ssar.len() * 12 + 0x20 <= data.len());
    for i in 0..ssar.len() {
        if let Ok(Sequence {
            start: Some(at), ..
        }) = ssar.get(i)
        {
            for (count, event) in ssar.events(at.into()).enumerate() {
                assert!(count <= data.len());
                if event.is_err() {
                    break;
                }
            }
        }
    }
}

#[test]
fn damaged_and_cut_archives_never_panic() {
    // The header says where the commands end, so any cut before that is refused.
    for end in 0..FILE.len() {
        assert!(FILE[..end].as_ssar().is_err(), "cut at {end}");
    }
    let mut data = FILE.to_vec();
    for at in 0..data.len() {
        for value in [0, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
            let original = std::mem::replace(&mut data[at], value);
            walk(&data);
            data[at] = original;
        }
    }
}

#[test]
fn several_extreme_fields_at_once_are_errors() {
    let mut data = FILE.to_vec();
    for at in [8, 0x18, 0x1C] {
        data[at..at + 4].fill(0xFF);
    }
    assert!(data.as_ssar().is_err());
    let mut data = FILE.to_vec();
    data[0x20..0x24].fill(0x7F);
    let ssar = data.as_ssar().unwrap();
    let start = ssar.get(0).unwrap().start.unwrap();
    assert_eq!(ssar.events(start.into()).count(), 0);
    assert!(ssar.event_at(start.into()).is_err());
}

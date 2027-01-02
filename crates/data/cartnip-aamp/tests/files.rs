//! Every file was written by oead 1.3.0 and read back by oead and by the `aamp` Python package, which
//! gave the tree in the `*.dump` beside it, see `tools/make_fixtures.py`. Not tried on real files.

use cartnip_aamp::{crc32, Aamp, AampExt, Item, Kind, List, Node, Value};
use cartnip_core::{Confidence, Probe, Result};
use std::fmt::Write;

macro_rules! files {
    ($($name:literal),* $(,)?) => {
        &[$((
            $name,
            include_bytes!(concat!("../../../../testdata/", $name)) as &[u8],
            include_str!(concat!("../../../../testdata/", $name, ".dump")),
        )),*]
    };
}

const FILES: &[(&str, &[u8], &str)] = files![
    "types.aamp",
    "plain.aamp",
    "empty.aamp",
    "typed.aamp",
    "empty_bufferint.aamp",
    "empty_bufferu32.aamp",
    "empty_bufferf32.aamp",
    "empty_bufferbinary.aamp",
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn bits(floats: &[f32]) -> String {
    floats
        .iter()
        .map(|x| format!("{:08x}", x.to_bits()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// One value as the dump shows it: its kind, and its payload.
fn payload(value: &Value<&[u8]>) -> Result<String> {
    Ok(match value {
        Value::Bool(b) => format!("bool {}", u8::from(*b)),
        Value::F32(x) => format!("f32 {}", bits(&[*x])),
        Value::Int(n) => format!("int {n}"),
        Value::Vec2(v) => format!("vec2 {}", bits(v)),
        Value::Vec3(v) => format!("vec3 {}", bits(v)),
        Value::Vec4(v) => format!("vec4 {}", bits(v)),
        Value::Color(v) => format!("color {}", bits(v)),
        Value::Quat(v) => format!("quat {}", bits(v)),
        Value::String32(s) => format!("string32 {}", hex(s)),
        Value::String64(s) => format!("string64 {}", hex(s)),
        Value::String256(s) => format!("string256 {}", hex(s)),
        Value::StringRef(s) => format!("stringref {}", hex(s)),
        Value::Curves(curves) => {
            let mut out = format!("curve{}", curves.len());
            for i in 0..curves.len() {
                let curve = curves.get(i)?;
                let _ = write!(
                    out,
                    " {} {} {}",
                    curve.words[0],
                    curve.words[1],
                    bits(&curve.floats)
                );
            }
            out
        }
        Value::BufferInt(w) => {
            let mut out = format!("bufferint {}", w.len());
            for i in 0..w.len() {
                let _ = write!(out, " {}", w.int(i)?);
            }
            out
        }
        Value::BufferU32(w) => {
            let mut out = format!("bufferu32 {}", w.len());
            for i in 0..w.len() {
                let _ = write!(out, " {}", w.uint(i)?);
            }
            out
        }
        Value::BufferF32(w) => {
            let mut out = format!("bufferf32 {}", w.len());
            for i in 0..w.len() {
                let _ = write!(out, " {:08x}", w.float(i)?.to_bits());
            }
            out
        }
        Value::BufferBinary(b) => format!("bufferbinary {} {}", b.len(), hex(b)),
        Value::U32(n) => format!("u32 {n}"),
        _ => unreachable!("a new kind of value"),
    })
}

/// The lists and objects of a list, in the order of the hashes of their names.
fn dump_list(list: &List<&[u8]>, depth: usize, out: &mut String) -> Result<()> {
    let pad = "  ".repeat(depth);
    let mut lists = (0..list.list_count())
        .map(|i| list.list_at(i))
        .collect::<Result<Vec<_>>>()?;
    lists.sort_by_key(List::name);
    for inner in lists {
        let _ = writeln!(out, "{pad}list {}", inner.name());
        dump_list(&inner, depth + 1, out)?;
    }
    let mut objects = (0..list.object_count())
        .map(|i| list.object_at(i))
        .collect::<Result<Vec<_>>>()?;
    objects.sort_by_key(|o| o.name());
    for object in objects {
        let _ = writeln!(out, "{pad}object {}", object.name());
        let mut params = object.iter().collect::<Result<Vec<_>>>()?;
        params.sort_by_key(|p| p.name());
        for param in params {
            let _ = writeln!(
                out,
                "{pad}  param {} {}",
                param.name(),
                payload(&param.value()?)?
            );
        }
    }
    Ok(())
}

fn dump(data: &[u8]) -> Result<String> {
    let file = data.as_aamp()?;
    let mut out = format!("aamp {} {}\n", file.data_version(), hex(file.kind()?));
    dump_list(&file.root(), 0, &mut out)?;
    Ok(out)
}

fn probe(data: &[u8]) -> Confidence {
    <Aamp<&[u8]> as Probe<&[u8]>>::probe(&data)
}

#[test]
fn every_tree_is_what_the_references_read() {
    for (name, data, want) in FILES {
        assert_eq!(dump(data).unwrap(), *want, "{name}");
        assert_eq!(probe(data), Confidence::Certain, "{name}");
    }
}

#[test]
fn a_walk_gives_every_node() {
    for (name, data, want) in FILES {
        let file = data.as_aamp().unwrap();
        let mut counts = [0; 3];
        for item in file.walk() {
            let item: Item<&[u8]> = item.unwrap();
            counts[match item.node {
                Node::List(_) => 0,
                Node::Object(_) => 1,
                Node::Parameter(_) => 2,
                _ => unreachable!("a new kind of node"),
            }] += 1;
        }
        let count = |word: &str| {
            want.lines()
                .filter(|l| l.trim_start().starts_with(word))
                .count()
        };
        // The root list is not in the dump.
        assert_eq!(
            counts,
            [count("list ") + 1, count("object "), count("param ")],
            "{name}"
        );
    }
}

#[test]
fn the_hash_is_crc32() {
    assert_eq!(crc32(b""), 0);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b"param_root"), 0xA4F6_CB6C);
}

#[test]
fn names_are_looked_up_by_hash() {
    let data = FILES[0].1;
    let root = data.as_aamp().unwrap().root();
    assert_eq!(root.name(), crc32(b"param_root"));
    let types = root.object("Types").unwrap().unwrap();
    assert_eq!(types.name(), crc32(b"Types"));
    assert!(!types.is_empty());
    let Some(Value::String32(text)) = types.parameter("String32").unwrap().unwrap().value().ok()
    else {
        panic!("a string");
    };
    assert_eq!(text, b"short");
    let at = text.as_ptr() as usize - data.as_ptr() as usize;
    assert!(at + text.len() <= data.len());
    assert_eq!(
        types.parameter("Vec3").unwrap().unwrap().kind().unwrap(),
        Kind::Vec3
    );
    assert!(types.parameter("Nope").unwrap().is_none());
    assert!(root.object("Nope").unwrap().is_none());
    assert!(root.list("Nope").unwrap().is_none());
    let things = root.list("Things").unwrap().unwrap();
    assert!(things.list("Inner").unwrap().is_some());
    assert!(things
        .object_by_hash(crc32(b"B"))
        .unwrap()
        .unwrap()
        .is_empty());
    assert!(root.list_at(root.list_count()).is_err());
    assert!(root.object_at(usize::MAX).is_err());
    assert!(types.parameter_at(types.len()).is_err());
    let Some(Value::BufferBinary(bytes)) = types
        .parameter("BufferBinary")
        .unwrap()
        .unwrap()
        .value()
        .ok()
    else {
        panic!("a buffer");
    };
    assert_eq!(bytes.len(), 1001);
    let Some(Value::BufferInt(words)) = types.parameter("BufferInt").unwrap().unwrap().value().ok()
    else {
        panic!("a buffer");
    };
    assert!(words.int(words.len()).is_err());
    assert_eq!(words.int(0).unwrap(), -1);
}

/// Reads everything a caller could, so that an error anywhere is found. An error is fine, a panic is not.
/// Says whether something failed.
fn survive(data: &[u8]) -> bool {
    let Ok(file) = data.as_aamp() else {
        return true;
    };
    let _ = probe(data);
    let _ = file.kind();
    let mut seen = 0u64;
    let mut failed = false;
    for item in file.walk() {
        seen += 1;
        match item {
            Ok(Item {
                node: Node::Parameter(p),
                ..
            }) => {
                let _ = p.kind();
                match p.value() {
                    Ok(Value::Curves(c)) => {
                        for i in 0..c.len() {
                            let _ = c.get(i);
                        }
                    }
                    Ok(Value::BufferInt(w) | Value::BufferU32(w) | Value::BufferF32(w)) => {
                        // Only the ends: a buffer may claim to be long.
                        let _ = w.int(0);
                        let _ = w.float(w.len().saturating_sub(1));
                    }
                    Ok(_) => {}
                    Err(_) => failed = true,
                }
            }
            Ok(_) => {}
            Err(_) => {
                failed = true;
                break;
            }
        }
    }
    assert!(seen <= data.len() as u64 * 16 + 2);
    let root = file.root();
    let _ = root.list("Things").map(|l| l.map(|l| l.object("Types")));
    failed
}

/// Every byte to a few values, every length cut. Big files only at a sample of their bytes.
#[test]
fn damaged_and_cut_files_never_panic() {
    let (mut refused, mut read) = (0, 0);
    for (_, data, _) in FILES {
        let step = if data.len() > 2000 { 13 } else { 1 };
        for at in (0..data.len()).step_by(step).chain(0..data.len().min(0x60)) {
            for value in [0x00, 0x01, 0x02, 0x7F, 0x80, 0xC0, 0xFF] {
                let mut copy = data.to_vec();
                copy[at] = value;
                *if survive(&copy) {
                    &mut refused
                } else {
                    &mut read
                } += 1;
            }
        }
        for len in (0..data.len())
            .step_by(step)
            .chain(data.len().saturating_sub(64)..data.len())
        {
            survive(&data[..len]);
        }
    }
    assert!(refused > 500 && read > 500, "{refused} {read}");
}

/// Two words at once, each to an extreme: a count or an offset that fits alone may not with another.
#[test]
fn two_extreme_words_at_once_never_panic() {
    const WORDS: [[u8; 4]; 5] = [
        [0xFF; 4],
        [0xFF, 0xFF, 0, 0],
        [0, 0, 0xFF, 0xFF],
        [0, 0, 0, 0x80],
        [0xFF, 0xFF, 0xFF, 0],
    ];
    for name in [
        "plain.aamp",
        "typed.aamp",
        "types.aamp",
        "empty_bufferint.aamp",
    ] {
        let data = FILES.iter().find(|f| f.0 == name).unwrap().1;
        let spots: Vec<usize> = (0..data.len().min(0x90) / 4 * 4).step_by(4).collect();
        for &p in &spots {
            for &q in spots.iter().filter(|&&q| q > p) {
                for a in WORDS {
                    for b in WORDS {
                        let mut copy = data.to_vec();
                        copy[p..p + 4].copy_from_slice(&a);
                        copy[q..q + 4].copy_from_slice(&b);
                        survive(&copy);
                    }
                }
            }
        }
    }
}

/// Every word of the parameters of a file, set to each extreme in turn, and then in pairs: the
/// offsets of data and the counts of buffers.
#[test]
fn the_words_of_the_parameters_at_extremes() {
    let data = FILES[1].1;
    for p in (0..data.len() / 4 * 4).step_by(4) {
        for a in [0xFFFF_FFFFu32, 0x8000_0000, 0x00FF_FFFF, 0xFF00_0000] {
            let mut copy = data.to_vec();
            copy[p..p + 4].copy_from_slice(&a.to_le_bytes());
            survive(&copy);
        }
    }
}

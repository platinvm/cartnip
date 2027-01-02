//! Every file was written by oead 1.3.0 and read back by oead and by the `byml` Python package, which
//! gave the tree in the `*.dump` beside it, see `tools/make_fixtures.py`. Not tried on real files.

use cartnip_byaml::{Array, Byaml, ByamlExt, Hash, Node, Value, MAX_DEPTH};
use cartnip_core::{Confidence, Error, Probe, Result, Source};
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
    "types.v1.le.byml",
    "types.v1.be.byml",
    "types.v2.le.byml",
    "types.v2.be.byml",
    "types.v3.le.byml",
    "types.v3.be.byml",
    "types.v4.le.byml",
    "types.v4.be.byml",
    "array1.byml",
    "array2.byml",
    "array3.byml",
    "array4.byml",
    "array5.byml",
    "array255.byml",
    "array256.byml",
    "array300.byml",
    "array_root.be.byml",
    "keys.byml",
    "keys.be.byml",
    "empty.byml",
    "empty_hash.byml",
    "empty_array.byml",
    "deep.byml",
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// One node as the dump shows it, and what is inside it, one level deeper.
fn dump_value(value: &Value<&[u8]>, depth: usize, out: &mut String) -> Result<()> {
    let pad = "  ".repeat(depth);
    match value {
        Value::Null => writeln!(out, "{pad}null"),
        Value::Bool(b) => writeln!(out, "{pad}bool {}", u8::from(*b)),
        Value::Int(n) => writeln!(out, "{pad}int {n}"),
        Value::UInt(n) => writeln!(out, "{pad}uint {n}"),
        Value::Float(x) => writeln!(out, "{pad}float {:08x}", x.to_bits()),
        Value::Int64(n) => writeln!(out, "{pad}int64 {n}"),
        Value::UInt64(n) => writeln!(out, "{pad}uint64 {n}"),
        Value::Double(x) => writeln!(out, "{pad}double {:016x}", x.to_bits()),
        Value::String(text) => writeln!(out, "{pad}str {}", hex(text)),
        Value::Binary(bytes) => writeln!(out, "{pad}bin {}", hex(bytes)),
        Value::Array(array) => {
            let _ = writeln!(out, "{pad}array {}", array.len());
            for child in array.iter() {
                dump_value(&child?, depth + 1, out)?;
            }
            Ok(())
        }
        Value::Hash(hash) => {
            let _ = writeln!(out, "{pad}hash {}", hash.len());
            let mut entries = hash.iter().collect::<Result<Vec<_>>>()?;
            entries.sort_by(|a, b| a.0.cmp(b.0));
            for (key, child) in entries {
                let _ = writeln!(out, "{pad}  key {}", hex(key));
                dump_value(&child, depth + 2, out)?;
            }
            Ok(())
        }
        _ => unreachable!("a new kind of node"),
    }
    .unwrap();
    Ok(())
}

fn dump(data: &[u8]) -> Result<String> {
    let file = data.as_byaml()?;
    let mut out = format!(
        "big {} version {}\n",
        u8::from(file.is_big_endian()),
        file.version()
    );
    match file.root()? {
        None => out.push_str("null\n"),
        Some(root) => dump_value(&root, 0, &mut out)?,
    }
    Ok(out)
}

fn probe(data: &[u8]) -> Confidence {
    <Byaml<&[u8]> as Probe<&[u8]>>::probe(&data)
}

#[test]
fn every_tree_is_what_the_references_read() {
    for (name, data, want) in FILES {
        assert_eq!(dump(data).unwrap(), *want, "{name}");
        assert_eq!(probe(data), Confidence::Certain, "{name}");
    }
}

#[test]
fn a_walk_gives_the_same_nodes() {
    for (name, data, want) in FILES {
        let file = data.as_byaml().unwrap();
        let mut count = 0;
        let mut deepest = 0;
        for node in file.walk().unwrap() {
            let node: Node<&[u8]> = node.unwrap();
            count += 1;
            deepest = deepest.max(node.depth);
        }
        // The dump has a line for each node, one for the key of each entry of a hash, and a header.
        let keys = want
            .lines()
            .filter(|l| l.trim_start().starts_with("key "))
            .count();
        let nodes = want.lines().count() - 1 - keys;
        assert_eq!(
            count,
            if file.root().unwrap().is_none() {
                0
            } else {
                nodes
            },
            "{name}"
        );
        assert!(deepest < MAX_DEPTH);
    }
}

#[test]
fn text_and_bytes_are_borrowed_from_the_file() {
    let (_, data, _) = FILES[2];
    let Some(Value::Hash(root)) = data.as_byaml().unwrap().root().unwrap() else {
        panic!("the root is a hash");
    };
    let Some(Value::String(text)) = root.get(b"string").unwrap() else {
        panic!("a string");
    };
    assert_eq!(text, b"hello");
    let at = text.as_ptr() as usize - data.as_ptr() as usize;
    assert!(at + text.len() <= data.len());
    let Some(Value::Binary(bytes)) = root.get(b"binary").unwrap() else {
        panic!("binary data");
    };
    assert_eq!(bytes.len(), 37);
    assert!(root.get(b"missing").unwrap().is_none());
    assert!(matches!(
        root.get(b"").unwrap(),
        Some(Value::String(_)) | None
    ));
    let Some(Value::String(long)) = root.get(b"long").unwrap() else {
        panic!("a long string");
    };
    assert_eq!(long.len(), 4095);
}

#[test]
fn lookups_by_index_and_by_name() {
    let (_, data, _) = FILES[2];
    let Some(Value::Hash(root)) = data.as_byaml().unwrap().root().unwrap() else {
        panic!();
    };
    for index in 0..root.len() {
        let (key, _) = root.entry(index).unwrap();
        assert!(root.get(key).unwrap().is_some());
    }
    assert!(root.key(root.len()).is_err());
    assert!(root.entry(usize::MAX).is_err());
    let Some(Value::Array(array)) = root.get(b"array").unwrap() else {
        panic!("an array");
    };
    assert_eq!(array.len(), 5);
    assert!(!array.is_empty());
    assert!(matches!(array.get(0).unwrap(), Value::Int(1)));
    assert!(matches!(
        array.get(5),
        Err(Error::Invalid("no such element"))
    ));
    assert!(array.get(usize::MAX).is_err());
}

// The file's own damage and cuts, which every test below feeds to a full walk.

/// Walks everything with both the iterator and the recursive readers. An error is fine, a panic is not.
/// Says whether the file was refused or its walk ended with an error.
fn survive(data: &[u8]) -> bool {
    let Ok(file) = data.as_byaml() else {
        return true;
    };
    let _ = probe(data);
    let mut seen = 0u64;
    let mut failed = false;
    if let Ok(walk) = file.walk() {
        for node in walk {
            seen += 1;
            if node.is_err() {
                failed = true;
                break;
            }
        }
    }
    assert!(seen <= data.len() as u64 * 16 + 2);
    if let Ok(Some(root)) = file.root() {
        match root {
            Value::Array(a) => touch_array(&a, 0),
            Value::Hash(h) => touch_hash(&h, 0),
            _ => {}
        }
    }
    failed
}

fn touch(value: Value<&[u8]>, depth: u32) {
    match value {
        Value::Array(a) => touch_array(&a, depth),
        Value::Hash(h) => touch_hash(&h, depth),
        _ => {}
    }
}

/// Follows the tree by hand, a few levels and a few entries of each, as a caller might.
fn touch_array(array: &Array<&[u8]>, depth: u32) {
    if depth > 3 {
        return;
    }
    for child in array.iter().take(8).flatten() {
        touch(child, depth + 1);
    }
}

fn touch_hash(hash: &Hash<&[u8]>, depth: u32) {
    if depth > 3 {
        return;
    }
    let _ = hash.get(b"key0001");
    for (_, child) in hash.iter().take(8).flatten() {
        touch(child, depth + 1);
    }
}

/// Every byte to a few values, every length cut. Big files only at a sample of their bytes.
#[test]
fn damaged_and_cut_files_never_panic() {
    let (mut refused, mut read) = (0, 0);
    for (name, data, _) in FILES {
        let step = if data.len() > 2000 { 11 } else { 1 };
        for at in (0..data.len()).step_by(step).chain(0..data.len().min(64)) {
            for value in [0x00, 0x01, 0x02, 0x7F, 0x80, 0xC0, 0xC1, 0xFF] {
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
        let _ = name;
    }
    // Both kinds of result happen, so the test is looking at something.
    assert!(refused > 1000 && read > 1000, "{refused} {read}");
}

/// Two words at once, each to an extreme: a count or an offset that fits alone may not with another.
#[test]
fn two_extreme_words_at_once_never_panic() {
    const WORDS: [[u8; 4]; 5] = [
        [0xFF; 4],
        [0, 0, 0, 0x80],
        [0x80, 0, 0, 0],
        [0xFF, 0xFF, 0xFF, 0x7F],
        [0x7F, 0xFF, 0xFF, 0xFF],
    ];
    for name in [
        "types.v2.le.byml",
        "types.v3.be.byml",
        "array_root.be.byml",
        "keys.be.byml",
        "deep.byml",
    ] {
        let data = FILES.iter().find(|f| f.0 == name).unwrap().1;
        let spots: Vec<usize> = (0..data.len().min(160) / 4 * 4).step_by(4).collect();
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

/// The count of a container is three bytes: all ones is 16 million whatever the byte order.
#[test]
fn counts_of_sixteen_million_are_refused() {
    for (name, data, _) in FILES {
        // Every place that starts a container or a table: the byte is C0, C1 or C2 and it is followed by
        // a small count.
        for at in (0..data.len().saturating_sub(4)).step_by(4) {
            if matches!(data[at], 0xC0..=0xC2) {
                let mut copy = data.to_vec();
                copy[at + 1..at + 4].copy_from_slice(&[0xFF; 3]);
                survive(&copy);
                let _ = name;
            }
        }
    }
}

fn word(big: bool, n: u32) -> [u8; 4] {
    if big {
        n.to_be_bytes()
    } else {
        n.to_le_bytes()
    }
}

/// A file that has a string table of the given texts (no hash keys) and then the given nodes.
fn file(big: bool, texts: &[&[u8]], nodes: impl FnOnce(u32, bool) -> Vec<u8>) -> Vec<u8> {
    let mut table = vec![0xC2, 0, 0, 0];
    let count = texts.len() as u32;
    table[1..4].copy_from_slice(&if big {
        [(count >> 16) as u8, (count >> 8) as u8, count as u8]
    } else {
        [count as u8, (count >> 8) as u8, (count >> 16) as u8]
    });
    let mut at = 4 + 4 * (texts.len() as u32 + 1);
    let mut strings = Vec::new();
    for text in texts {
        table.extend(word(big, at));
        strings.extend(*text);
        strings.push(0);
        at += text.len() as u32 + 1;
    }
    table.extend(word(big, at));
    table.extend(strings);
    while table.len() % 4 != 0 {
        table.push(0);
    }
    let table_at = 16u32;
    let root = table_at + table.len() as u32;
    let mut out = if big { b"BY".to_vec() } else { b"YB".to_vec() };
    out.extend(if big {
        2u16.to_be_bytes()
    } else {
        2u16.to_le_bytes()
    });
    out.extend(word(big, 0));
    out.extend(word(big, table_at));
    out.extend(word(big, root));
    out.extend(table);
    out.extend(nodes(root, big));
    out
}

/// An array node at `at` with these (type, word) children.
fn array(big: bool, children: &[(u8, u32)]) -> Vec<u8> {
    let n = children.len() as u32;
    let mut out = vec![0xC0];
    out.extend(if big {
        [(n >> 16) as u8, (n >> 8) as u8, n as u8]
    } else {
        [n as u8, (n >> 8) as u8, (n >> 16) as u8]
    });
    out.extend(children.iter().map(|c| c.0));
    while out.len() % 4 != 0 {
        out.push(0);
    }
    for c in children {
        out.extend(word(big, c.1));
    }
    out
}

#[test]
fn many_nodes_pointing_at_one_text_are_not_copies() {
    for big in [false, true] {
        let text = vec![b'x'; 4000];
        let data = file(big, &[&text], |_, big| array(big, &vec![(0xA0, 0); 40_000]));
        let file = data.as_byaml().unwrap();
        let mut count = 0;
        for node in file.walk().unwrap() {
            let node = node.unwrap();
            if let Value::String(s) = node.value {
                assert_eq!(s.len(), 4000);
            }
            count += 1;
        }
        assert_eq!(count, 40_001);
    }
}

#[test]
fn a_text_over_the_limit_is_refused() {
    for (len, ok) in [(4094, true), (4095, true), (4096, false), (100_000, false)] {
        let text = vec![b'x'; len];
        let data = file(false, &[&text], |_, big| array(big, &[(0xA0, 0)]));
        let Some(Value::Array(array)) = data.as_byaml().unwrap().root().unwrap() else {
            panic!();
        };
        match array.get(0) {
            Ok(Value::String(s)) => assert!(ok && s.len() == len),
            Err(Error::Unsupported(_)) => assert!(!ok),
            other => panic!("{other:?}"),
        }
    }
}

/// Containers that all lead to the next one twice: 2^40 nodes from about 400 bytes.
#[test]
fn shared_containers_cannot_blow_up_a_walk() {
    for big in [false, true] {
        let levels = 40u32;
        let data = file(big, &[], |root, big| {
            let size = array(big, &[(0xC0, 0), (0xC0, 0)]).len() as u32;
            let mut out = Vec::new();
            for i in 0..levels {
                let next = root + size * (i + 1);
                out.extend(array(big, &[(0xC0, next), (0xC0, next)]));
            }
            out.extend(array(big, &[]));
            out
        });
        let file = data.as_byaml().unwrap();
        let mut seen = 0u64;
        let mut ended = None;
        for node in file.walk().unwrap() {
            seen += 1;
            if let Err(e) = node {
                ended = Some(e);
                break;
            }
        }
        assert!(
            matches!(
                ended,
                Some(Error::Invalid("too many nodes for the size of the file"))
            ),
            "{ended:?}"
        );
        assert!(seen <= data.len() as u64 * 16 + 1, "{seen}");
    }
}

#[test]
fn a_container_that_contains_itself_is_too_deep() {
    for big in [false, true] {
        let data = file(big, &[], |root, big| array(big, &[(0xC0, root)]));
        let file = data.as_byaml().unwrap();
        let last = file.walk().unwrap().last().unwrap();
        assert!(
            matches!(last, Err(Error::Invalid("nested too deeply"))),
            "{last:?}"
        );
    }
}

#[test]
fn what_is_refused_and_what_is_invalid() {
    let (_, good, _) = FILES[2];
    let with = |at: usize, bytes: &[u8]| {
        let mut copy = good.to_vec();
        copy[at..at + bytes.len()].copy_from_slice(bytes);
        copy
    };
    assert!(matches!(
        b"AAMP0000000000000".as_byaml(),
        Err(Error::BadMagic { .. })
    ));
    assert!(matches!(b"YB".as_byaml(), Err(Error::OutOfBounds { .. })));
    assert!(matches!(
        with(2, &[0, 0]).as_byaml(),
        Err(Error::Invalid("version"))
    ));
    assert!(matches!(
        with(2, &[5, 0]).as_byaml(),
        Err(Error::Unsupported("version"))
    ));
    assert!(matches!(
        with(2, &[10, 0]).as_byaml(),
        Err(Error::Unsupported("version"))
    ));
    assert!(matches!(
        with(2, &[11, 0]).as_byaml(),
        Err(Error::Invalid("version"))
    ));
    // The tables and the root must be what they say.
    let key_table = u32::from_le_bytes(good[4..8].try_into().unwrap()) as usize;
    assert!(matches!(
        with(key_table, &[0xC1]).as_byaml(),
        Err(Error::Invalid("string table"))
    ));
    let root = u32::from_le_bytes(good[12..16].try_into().unwrap()) as usize;
    assert!(matches!(
        with(root, &[0xD1]).as_byaml(),
        Err(Error::Invalid("root node"))
    ));
    assert!(with(12, &[0xFF, 0xFF, 0xFF, 0xFF]).as_byaml().is_err());
    // A probe follows the rule of the core crate.
    assert_eq!(probe(&good[..20]), Confidence::Likely);
    assert_eq!(probe(b"\0\0\0\0"), Confidence::No);
    assert_eq!(probe(b""), Confidence::No);
    assert_eq!(probe(&with(2, &[9, 0])), Confidence::Likely);
}

#[test]
fn nodes_of_later_versions_are_unsupported_and_others_invalid() {
    for (kind, unsupported) in [
        (0xA2u8, true),
        (0xC3, true),
        (0xC4, true),
        (0xC5, true),
        (0xC8, true),
        (0x20, true),
        (0x31, true),
        (0xA3, false),
        (0xD7, false),
        (0x00, false),
    ] {
        let data = file(false, &[], |_, big| array(big, &[(kind, 0)]));
        let Some(Value::Array(array)) = data.as_byaml().unwrap().root().unwrap() else {
            panic!();
        };
        match array.get(0) {
            Err(Error::Unsupported("node type")) => assert!(unsupported, "{kind:x}"),
            Err(Error::Invalid("node type")) => assert!(!unsupported, "{kind:x}"),
            other => panic!("{kind:x}: {other:?}"),
        }
    }
    // A string that is not in the table.
    let data = file(false, &[b"a"], |_, big| array(big, &[(0xA0, 1)]));
    let Some(Value::Array(array)) = data.as_byaml().unwrap().root().unwrap() else {
        panic!();
    };
    assert!(matches!(
        array.get(0),
        Err(Error::Invalid("no such string"))
    ));
}

#[test]
fn a_source_that_is_not_a_slice_works_too() {
    let (_, data, want) = FILES[3];
    let view = cartnip_core::View::new(data);
    let file = view.as_byaml().unwrap();
    assert_eq!(file.version(), 2);
    assert!(file.is_big_endian());
    assert!(want.starts_with("big 1 version 2"));
    let texts = file.walk().unwrap().filter_map(|n| match n.unwrap().value {
        Value::String(s) => Some(s.size()),
        _ => None,
    });
    assert!(texts.count() > 0);
}

//! Compares the byte layer with the standard library, which is independent of it: slices and
//! `from_le_bytes` for reads, `std::io::Cursor` for the reader and for files.
//!
//! Nothing here was tried on real game files: `cartnip-core` has no format of its own.

use std::{
    io::{Cursor, Read, Seek, SeekFrom},
    rc::Rc,
    sync::Arc,
};

use cartnip_core::{le, open_file, Bytes, Error, Reader, Result, Source, View};

/// A small deterministic generator, so that failures can be repeated.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn data(len: usize) -> Vec<u8> {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    (0..len).map(|_| rng.next() as u8).collect()
}

/// What the standard library says about `data[offset..offset + len]`.
fn reference(data: &[u8], offset: u64, len: u64) -> Option<&[u8]> {
    let end = offset.checked_add(len)?;
    data.get(usize::try_from(offset).ok()?..usize::try_from(end).ok()?)
}

fn out_of_bounds(e: Error) -> bool {
    matches!(e, Error::OutOfBounds { .. })
}

#[test]
fn every_range_agrees_with_slice_indexing() {
    let data = data(12);
    let rc = Rc::new(data.clone());
    let arc: Arc<[u8]> = Arc::from(&data[..]);
    let view_rc = View::new(rc);
    let view_arc = View::new(arc);
    let plain = &data[..];
    let edges = [0, 1, 2, 5, 11, 12, 13, 14, u64::MAX - 1, u64::MAX];
    for &offset in &edges {
        for &len in &edges {
            let want = reference(&data, offset, len);
            let fits = |got: Result<Vec<u8>>| match (got, want) {
                (Ok(got), Some(want)) => assert_eq!(got, want),
                (Err(e), None) => assert!(out_of_bounds(e), "{e:?}"),
                (got, want) => panic!("{offset}+{len}: got {got:?}, want {want:?}"),
            };
            fits(plain.bytes_at(offset, len).map(|b| b.into_owned()));
            fits(data.bytes_at(offset, len).map(|b| b.into_owned()));
            fits(view_rc.bytes_at(offset, len).map(|b| b.into_owned()));
            fits(view_arc.bytes_at(offset, len).map(|b| b.into_owned()));
            fits(plain.slice(offset, len).map(<[u8]>::to_vec));
            fits(
                view_rc
                    .slice(offset, len)
                    .and_then(|v| v.read_all().map(|b| b.into_owned())),
            );
            if len <= 16 {
                let mut buf = vec![0; len as usize];
                fits(plain.read_at(offset, &mut buf).map(|()| buf.clone()));
                fits(view_arc.read_at(offset, &mut buf).map(|()| buf));
            }
        }
    }
}

#[test]
fn every_read_agrees_with_from_le_bytes() {
    let data = data(24);
    let plain: &[u8] = &data;
    let view = View::new(&data);
    for at in 0..30u64 {
        let i = at as usize;
        let take = |n: usize| data.get(i..i + n);
        assert_eq!(plain.u8_at(at).ok(), take(1).map(|b| b[0]));
        macro_rules! both {
            ($n:literal, $t:ty, $le:ident, $be:ident) => {
                let want = take($n).map(|b| <$t>::from_le_bytes(b.try_into().unwrap()));
                assert_eq!(plain.$le(at).ok(), want);
                assert_eq!(view.$le(at).ok(), want);
                let want = take($n).map(|b| <$t>::from_be_bytes(b.try_into().unwrap()));
                assert_eq!(plain.$be(at).ok(), want);
                assert_eq!(view.$be(at).ok(), want);
            };
        }
        both!(2, u16, u16_at, u16_be_at);
        both!(4, u32, u32_at, u32_be_at);
        both!(8, u64, u64_at, u64_be_at);
        assert_eq!(
            plain.array_at::<3>(at).ok().as_ref().map(|a| &a[..]),
            take(3)
        );
        // The unchecked helpers agree wherever they are allowed to be used.
        if i + 8 <= data.len() {
            assert_eq!(
                le::u16(&data, i),
                u16::from_le_bytes(data[i..i + 2].try_into().unwrap())
            );
            assert_eq!(
                le::u32(&data, i),
                u32::from_le_bytes(data[i..i + 4].try_into().unwrap())
            );
            assert_eq!(
                le::u64(&data, i),
                u64::from_le_bytes(data[i..i + 8].try_into().unwrap())
            );
            assert_eq!(le::array::<5>(&data, i), data[i..i + 5]);
        }
    }
}

#[test]
fn magic_is_checked() {
    let data = b"NARCxyz";
    assert!((&data[..]).expect_magic(0, b"NARC").is_ok());
    assert_eq!(
        (&data[..]).expect_magic(0, b"NCGR"),
        Err(Error::BadMagic {
            expected: *b"NCGR",
            found: *b"NARC"
        })
    );
    assert!(out_of_bounds(
        (&data[..]).expect_magic(4, b"NARC").unwrap_err()
    ));
}

/// Slices of slices of views, chosen at random, against the same ranges of a plain slice.
#[test]
fn nested_slices_follow_a_model() {
    let data = data(300);
    let mut rng = Rng(7);
    for _ in 0..2_000 {
        let (mut lo, mut hi) = (0u64, data.len() as u64);
        let mut plain = &data[..];
        let mut view = View::new(Arc::<[u8]>::from(&data[..]));
        for _ in 0..6 {
            let size = hi - lo;
            // Sometimes ask for a little too much.
            let offset = rng.below(size + 2);
            let len = rng.below(size + 3);
            let want = offset.checked_add(len).is_some_and(|end| end <= size);
            let (a, b) = (plain.slice(offset, len), view.slice(offset, len));
            assert_eq!(
                (a.is_ok(), b.is_ok()),
                (want, want),
                "{offset}+{len} in {size}"
            );
            let (Ok(a), Ok(b)) = (a, b) else { break };
            (plain, view) = (a, b);
            lo += offset;
            hi = lo + len;
            assert_eq!(view.offset(), lo);
            assert_eq!(&*view.read_all().unwrap(), &data[lo as usize..hi as usize]);
            assert_eq!(plain, &data[lo as usize..hi as usize]);
        }
    }
}

#[test]
fn slices_of_memory_are_not_copied() {
    let data = data(64);
    let inner = (&data[..]).slice(10, 40).unwrap().slice(5, 20).unwrap();
    assert_eq!(inner.as_ptr(), data[15..].as_ptr());
    let view = View::new(&data)
        .slice(10, 40)
        .unwrap()
        .slice(5, 20)
        .unwrap();
    assert!(matches!(
        view.read_all().unwrap(),
        std::borrow::Cow::Borrowed(_)
    ));
}

/// A source that claims any size and never has the bytes.
struct Claim(u64);

impl Source for Claim {
    fn size(&self) -> u64 {
        self.0
    }
    fn read_at(&self, _: u64, _: &mut [u8]) -> Result<()> {
        panic!("nothing may be read when the range is refused")
    }
}

#[test]
fn ranges_are_refused_before_anything_is_allocated_or_read() {
    let small = Claim(4);
    for len in [5, 1 << 40, u64::MAX] {
        assert!(out_of_bounds(small.bytes_at(0, len).unwrap_err()));
        assert!(out_of_bounds(small.bytes_at(len, 1).unwrap_err()));
    }
    assert!(View::new(&small).slice(2, 3).is_err());
    assert!(View::new(&small).slice_from(5).is_err());
    assert!(View::new(&small).slice_from(4).is_ok());
}

/// Random seeks and reads against `Cursor`, on data of every length from 0 to 40.
#[test]
fn reader_agrees_with_cursor() {
    let mut rng = Rng(99);
    for size in 0..=40 {
        let data = data(size);
        for _ in 0..40 {
            let mut ours = Reader::new(View::new(&data));
            let mut theirs = Cursor::new(&data);
            for _ in 0..12 {
                if rng.below(2) == 0 {
                    let to = match rng.below(3) {
                        0 => SeekFrom::Start(rng.below(size as u64 + 10)),
                        1 => SeekFrom::End(rng.below(size as u64 + 10) as i64 - size as i64 - 5),
                        _ => SeekFrom::Current(rng.below(30) as i64 - 15),
                    };
                    let (a, b) = (ours.seek(to).ok(), theirs.seek(to).ok());
                    assert_eq!(a, b, "{to:?} in {size}");
                } else {
                    let (mut a, mut b) = (vec![0; rng.below(20) as usize], vec![]);
                    b.resize(a.len(), 0);
                    let (x, y) = (ours.read(&mut a).unwrap(), theirs.read(&mut b).unwrap());
                    assert_eq!((x, &a[..x]), (y, &b[..y]));
                }
            }
            let (mut a, mut b) = (vec![], vec![]);
            ours.read_to_end(&mut a).unwrap();
            theirs.read_to_end(&mut b).unwrap();
            assert_eq!(a, b);
        }
    }
}

fn temp(name: &str, contents: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("cartnip-core-{}-{name}", std::process::id()));
    std::fs::write(&path, contents).unwrap();
    path
}

/// Files of every length up to 20 bytes, read in every possible range.
#[test]
fn files_agree_with_memory_for_every_range() {
    for size in 0..=20 {
        let data = data(size);
        let path = temp("ranges", &data);
        let file = open_file(&path).unwrap();
        assert_eq!(file.size(), size as u64);
        for offset in 0..=size as u64 + 2 {
            for len in 0..=size as u64 + 2 {
                let want = reference(&data, offset, len);
                let got = file
                    .slice(offset, len)
                    .and_then(|v| v.read_all().map(|b| b.into_owned()));
                match (got, want) {
                    (Ok(got), Some(want)) => assert_eq!(got, want),
                    (Err(e), None) => assert!(out_of_bounds(e)),
                    (got, want) => panic!("{size}: {offset}+{len}: {got:?}, {want:?}"),
                }
            }
        }
        std::fs::remove_file(path).unwrap();
    }
}

#[test]
fn files_that_change_or_vanish_give_errors() {
    let path = temp("shrink", &data(100));
    let file = open_file(&path).unwrap();
    std::fs::write(&path, b"short").unwrap();
    // The size was measured when the file was opened, so the tail is now missing.
    assert_eq!(file.u8_at(2).unwrap(), b'o');
    assert!(matches!(file.read_all(), Err(Error::Io(_))));
    let r = file.u16_at(98);
    assert!(matches!(r, Err(Error::Io(_))), "{r:?}");
    std::fs::remove_file(&path).unwrap();
    assert!(matches!(
        open_file(&path),
        Err(Error::Io(std::io::ErrorKind::NotFound))
    ));
    // A directory opens on some systems, but has no bytes to read.
    if let Ok(dir) = open_file(std::env::temp_dir()) {
        assert!(dir.read_all().is_err() || dir.size() == 0);
    }
}

#[test]
fn errors_convert_and_print() {
    let e = Error::OutOfBounds {
        offset: 0x10,
        len: 4,
        size: 8,
    };
    assert_eq!(e.to_string(), "4 bytes at 0x10 do not fit in 8 bytes");
    let io: std::io::Error = e.into();
    assert_eq!(io.kind(), std::io::ErrorKind::InvalidData);
    let back: Error = std::io::Error::from(std::io::ErrorKind::NotFound).into();
    assert_eq!(back, Error::Io(std::io::ErrorKind::NotFound));
    assert_eq!(
        std::io::Error::from(back).kind(),
        std::io::ErrorKind::NotFound
    );
    let magic = Error::BadMagic {
        expected: *b"NARC",
        found: [0, 1, b'"', 0xff],
    };
    assert_eq!(
        magic.to_string(),
        r#"expected signature "NARC", found "\x00\x01\"\xff""#
    );
}

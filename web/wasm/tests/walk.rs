//! Goes through every file of the synthetic ROMs, and through damaged copies, as the page does.

use cartnip_web::{answer, tree::Rom, Cached};

const ROMS: [&str; 5] = [
    "test.nds",
    "nested.nds",
    "nested.cci",
    "gba.gba",
    "test.cia",
];

fn data(name: &str) -> Option<Vec<u8>> {
    std::fs::read(format!(
        "{}/../../testdata/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .ok()
}

fn rom(data: Vec<u8>) -> Rom {
    Rom::new(Cached::new(
        data.len() as u64,
        move |offset, buf: &mut [u8]| {
            buf.copy_from_slice(&data[offset as usize..][..buf.len()]);
            true
        },
    ))
}

fn keys(list: &str) -> Vec<String> {
    let starts = list.match_indices("{\"key\":\"");
    starts
        .map(|(at, m)| list[at + m.len()..].split('"').next().unwrap().to_owned())
        .collect()
}

/// Asks everything about a file and those inside. Gives how many there were, and the errors.
/// `tiles` is the path of an NCGR beside it, or nothing.
fn walk(rom: &Rom, path: &str, tiles: &str, depth: usize, errors: &mut Vec<String>) -> usize {
    let mut ask = |request: String| match answer(rom, &request) {
        Ok(out) => out,
        Err(e) => {
            errors.push(format!("{request:?}: {e}"));
            Vec::new()
        }
    };
    let info = String::from_utf8(ask(format!("info\n{path}"))).unwrap();
    if !info.contains("\"images\":[]") {
        // Without the tiles of another file, some have no picture.
        if !tiles.is_empty() || !(info.contains("\"ncer\"") || info.contains("\"nscr\"")) {
            for layout in ["", "rows", "sprite"] {
                ask(format!("image\n{path}\n0\n\n{tiles}\n{layout}\n3"));
            }
        }
    }
    if !info.contains("\"sounds\":0") {
        ask(format!("audio\n{path}\n0"));
    }
    if info.contains("\"text\":true") {
        ask(format!("text\n{path}"));
    }
    ask(format!("bytes\n{path}\n0\n256"));
    let mut count = 1;
    if info.contains("\"holds\":true") && depth < 8 {
        let list = String::from_utf8(ask(format!("list\n{path}"))).unwrap();
        let tiles = list
            .split('}')
            .find(|e| e.contains("\"kind\":\"ncgr\""))
            .map(|e| keys(&format!("{e}}}"))[0].clone());
        let within = |key: String| {
            if path.is_empty() {
                key
            } else {
                format!("{path}/{key}")
            }
        };
        let tiles = tiles.map(within).unwrap_or_default();
        for key in keys(&list) {
            let inside = within(key);
            count += walk(rom, &inside, &tiles, depth + 1, errors);
        }
    }
    count
}

#[test]
fn every_file_opens() {
    for name in ROMS {
        let Some(data) = data(name) else {
            panic!("{name} is missing")
        };
        let mut errors = Vec::new();
        let count = walk(&rom(data), "", "", 0, &mut errors);
        println!("{name}: {count} files");
        assert!(count > 1, "{name}");
        assert!(errors.is_empty(), "{name}: {errors:#?}");
    }
}

#[test]
fn damaged_roms_give_errors_only() {
    for name in ROMS {
        let good = data(name).unwrap();
        for seed in 0..60usize {
            let mut bad = good.clone();
            for i in 0..8 {
                let at = (seed * 7919 + i * 104_729 + seed * seed * 31)
                    % bad.len().min(1 << (9 + seed % 12));
                bad[at] ^= 1 << (seed % 8);
            }
            bad.truncate(good.len() - seed * good.len() / 200);
            walk(&rom(bad), "", "", 0, &mut Vec::new());
        }
    }
}

#[test]
fn a_file_that_cannot_be_read_is_an_error() {
    let rom = Rom::new(Cached::new(1 << 20, |_, _: &mut [u8]| false));
    assert!(answer(&rom, "bytes\n\n0\n16").is_err());
}

/// On the games in the folder that `CARTNIP_ROMS` names. Without it there is nothing to do.
#[cfg(unix)]
#[test]
fn real_games_open() {
    use std::{os::unix::fs::FileExt, time::Instant};
    let Ok(folder) = std::env::var("CARTNIP_ROMS") else {
        return println!("skipped: CARTNIP_ROMS is not set");
    };
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    for path in paths.into_iter().filter(|p| p.is_file()) {
        let file = std::fs::File::open(&path).unwrap();
        let size = file.metadata().unwrap().len();
        let rom = Rom::new(Cached::new(size, move |at, buf: &mut [u8]| {
            file.read_exact_at(buf, at).is_ok()
        }));
        let start = Instant::now();
        let top = answer(&rom, "list\n").unwrap().len();
        let first = start.elapsed();
        let mut errors = Vec::new();
        let count = walk(&rom, "", "", 0, &mut errors);
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        println!(
            "{name}: {count} files, {top} bytes of list in {first:?}, all in {:?}",
            start.elapsed()
        );
        println!(
            "  {} errors {:#?}",
            errors.len(),
            &errors[..errors.len().min(6)]
        );
    }
}

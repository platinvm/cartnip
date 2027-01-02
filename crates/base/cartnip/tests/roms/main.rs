//! Real games, for who has them. Nothing of a game is in the repository: `expected.txt` names each
//! ROM by its SHA-256, and has the SHA-256 of what ndspy and pyctr find in it
//! (`tools/rom_digests.py` writes it).
//!
//! The ROMs are looked for in the folder that `CARTNIP_ROMS` names, or else in `roms` at the root of
//! the repository, which git ignores. File names do not matter. The tests of a ROM that is not there
//! are skipped, which is not a failure: a test of the standard harness cannot do that while it runs,
//! so this file has its own.
//!
//! ```text
//! CARTNIP_ROMS=~/roms cargo test -p cartnip --features full --test roms
//! ```

mod listings;
mod sha256;

use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read},
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    process::ExitCode,
    thread,
};

const EXPECTED: &str = include_str!("expected.txt");

/// A ROM of `expected.txt`.
struct Rom {
    name: &'static str,
    platform: &'static str,
    size: u64,
    sha256: &'static str,
    /// The digest of each listing.
    listings: Vec<(&'static str, &'static str)>,
}

enum Outcome {
    Passed,
    Failed(String),
    Skipped(String),
}

fn expected() -> Vec<Rom> {
    let mut roms: Vec<Rom> = Vec::new();
    for line in EXPECTED.lines().filter(|l| !l.starts_with('#')) {
        match line.split_whitespace().collect::<Vec<_>>()[..] {
            [] => {}
            ["rom", name, platform, size, sha256] => roms.push(Rom {
                name,
                platform,
                size: size.parse().expect("a size"),
                sha256,
                listings: Vec::new(),
            }),
            [name, sha256] => {
                let rom = roms.last_mut().expect("a ROM before its listings");
                rom.listings.push((name, sha256));
            }
            _ => panic!("expected.txt: {line}"),
        }
    }
    roms
}

/// The folder with the ROMs, or why there is none.
fn folder() -> Result<PathBuf, String> {
    let default = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../roms");
    let folder = env::var_os("CARTNIP_ROMS").map_or(default, PathBuf::from);
    if folder.is_dir() {
        Ok(folder)
    } else {
        Err("no ROM folder, see CARTNIP_ROMS".into())
    }
}

/// The files in a folder and those below it, except in hidden ones, with their sizes.
fn walk(folder: &Path, depth: u32, found: &mut Vec<(PathBuf, u64)>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        match fs::metadata(&path) {
            Ok(meta) if meta.is_file() => found.push((path, meta.len())),
            Ok(meta) if meta.is_dir() && depth > 0 => walk(&path, depth - 1, found),
            _ => {}
        }
    }
}

fn digest_of_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let (mut hash, mut buffer) = (sha256::Sha256::new(), vec![0; 1 << 20]);
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(sha256::hex(&hash.finish())),
            n => hash.update(&buffer[..n]),
        }
    }
}

/// The digest of every file that is as large as one of the ROMs, and where it is.
fn find(folder: &Path, roms: &[Rom]) -> BTreeMap<String, PathBuf> {
    let mut files = Vec::new();
    walk(folder, 4, &mut files);
    files.retain(|(_, size)| roms.iter().any(|r| r.size == *size));
    thread::scope(|s| {
        let work: Vec<_> = files
            .iter()
            .map(|(path, _)| s.spawn(move || Some((digest_of_file(path).ok()?, path.clone()))))
            .collect();
        work.into_iter().filter_map(|w| w.join().unwrap()).collect()
    })
}

/// Runs the tests of one ROM.
fn run(rom: &Rom, path: &Path) -> Vec<Outcome> {
    let read = catch_unwind(AssertUnwindSafe(|| {
        listings::read(rom.platform, path).map(listings::Listings::finish)
    }));
    let found = match read {
        Ok(Ok(found)) => found,
        Ok(Err(e)) => return fail(rom, &e.to_string()),
        Err(_) => return fail(rom, "panicked"),
    };
    let check = |(name, digest): &(&'static str, &'static str)| {
        let text = found.get(name).map_or("", String::as_str);
        if sha256::sha256(text.as_bytes()) == *digest {
            return Outcome::Passed;
        }
        // The digest alone does not say what is wrong.
        let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{}.{name}.txt", rom.name));
        Outcome::Failed(match fs::write(&file, text) {
            Ok(()) => format!(
                "not what the reference found. Compare {} with the file of the same name that \
                 tools/rom_digests.py --listings writes",
                file.display()
            ),
            Err(e) => format!("not what the reference found ({}: {e})", file.display()),
        })
    };
    rom.listings.iter().map(check).collect()
}

fn fail(rom: &Rom, why: &str) -> Vec<Outcome> {
    let all = rom.listings.iter();
    all.map(|_| Outcome::Failed(why.into())).collect()
}

fn main() -> ExitCode {
    // As the standard harness: words are parts of names of tests, other options change nothing here.
    let args: Vec<String> = env::args().skip(1).collect();
    let wanted = |test: &str| {
        let mut words = args.iter().filter(|a| !a.starts_with('-')).peekable();
        words.peek().is_none() || words.any(|w| test.contains(w.as_str()))
    };
    let mut roms = expected();
    for rom in &mut roms {
        let name = rom.name;
        rom.listings
            .retain(|(l, _)| wanted(&format!("{name}::{l}")));
    }
    roms.retain(|r| !r.listings.is_empty());
    let own = wanted("sha256");
    if args.iter().any(|a| a == "--list") {
        if own {
            println!("sha256: test");
        }
        for rom in &roms {
            for (listing, _) in &rom.listings {
                println!("{}::{listing}: test", rom.name);
            }
        }
        return ExitCode::SUCCESS;
    }

    let mut results = Vec::new();
    if own {
        let outcome = sha256::check().map_or_else(Outcome::Failed, |()| Outcome::Passed);
        results.push(("sha256".to_owned(), outcome));
    }
    let found = folder().map(|f| find(&f, &roms));
    let outcomes: Vec<Vec<Outcome>> = thread::scope(|s| {
        let work: Vec<_> = roms
            .iter()
            .map(|rom| {
                let skip = |why: &str| {
                    let all = rom.listings.iter();
                    all.map(|_| Outcome::Skipped(why.into())).collect()
                };
                match found.as_ref().map(|f| f.get(rom.sha256)) {
                    Ok(Some(path)) => Ok(s.spawn(move || run(rom, path))),
                    Ok(None) => Err(skip("not in the ROM folder")),
                    Err(why) => Err(skip(why)),
                }
            })
            .collect();
        work.into_iter()
            .map(|w| w.map_or_else(|skipped| skipped, |w| w.join().unwrap()))
            .collect()
    });
    for (rom, outcomes) in roms.iter().zip(outcomes) {
        for ((listing, _), outcome) in rom.listings.iter().zip(outcomes) {
            results.push((format!("{}::{listing}", rom.name), outcome));
        }
    }

    println!("\nrunning {} tests", results.len());
    let (mut passed, mut failed, mut skipped) = (0, 0, 0);
    for (name, outcome) in &results {
        match outcome {
            Outcome::Passed => {
                passed += 1;
                println!("test {name} ... ok");
            }
            Outcome::Skipped(why) => {
                skipped += 1;
                println!("test {name} ... skipped, {why}");
            }
            Outcome::Failed(why) => {
                failed += 1;
                println!("test {name} ... FAILED\n    {why}");
            }
        }
    }
    let result = if failed == 0 { "ok" } else { "FAILED" };
    println!("\ntest result: {result}. {passed} passed; {failed} failed; {skipped} skipped\n");
    ExitCode::from(u8::from(failed != 0))
}

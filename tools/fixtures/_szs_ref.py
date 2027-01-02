"""Reference encoders of Yaz0 and Yay0, for the fixtures of both."""

import pathlib
import subprocess
import tempfile


# A small program built with cargo from the crates szs 0.3.7 (MIT, riidefi's RiiStudio, crates.io
# checksum in the pull request) and yaz0 0.3.0 (MIT). SZS_REF names a build of it, otherwise it is
# built here, which needs a C++ compiler. `szs_ref(command, input, *args)` gives its standard output.
SZS_REF_SOURCE = r'''
use std::io::Write;
fn algo(n: &str) -> szs::EncodeAlgo {
    match n {
        "worst" => szs::EncodeAlgo::WorstCaseEncoding_Rust,
        "mkw" => szs::EncodeAlgo::MKW_Rust,
        "mk8" => szs::EncodeAlgo::MK8,
        "libyaz0" => szs::EncodeAlgo::LibYaz0_ReferenceCVersion,
        "ctlib" => szs::EncodeAlgo::CTLib_ReferenceCVersion,
        "haroohie" => szs::EncodeAlgo::Haroohie_ReferenceCVersion,
        _ => panic!("unknown algorithm"),
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[2]).unwrap();
    let out: Vec<u8> = match a[1].as_str() {
        "szs-yaz0-enc" => szs::encode(&data, algo(&a[3])).unwrap(),
        "szs-yay0-enc" => szs::encode_yay0(&data, algo(&a[3])).unwrap(),
        "szs-yaz0-dec" => szs::decode(&data).unwrap(),
        "szs-yay0-dec" => szs::decode_yay0(&data).unwrap(),
        "crate-yaz0-enc" => {
            let level = match a[3].as_str() {
                "naive" => yaz0::deflate::CompressionLevel::Naive { quality: 10 },
                _ => yaz0::deflate::CompressionLevel::Lookahead { quality: 10 },
            };
            let mut out = Vec::new();
            yaz0::deflate::Yaz0Writer::new(&mut out).compress_and_write(&data, level).unwrap();
            out
        }
        "crate-yaz0-dec" => yaz0::Yaz0Archive::new(std::io::Cursor::new(data)).unwrap().decompress().unwrap(),
        _ => panic!("unknown command"),
    };
    std::io::stdout().write_all(&out).unwrap();
}
'''
SZS_REF_CARGO = '[package]\nname = "szsref"\nversion = "0.0.0"\nedition = "2021"\n[dependencies]\nszs = "=0.3.7"\nyaz0 = "=0.3.0"\n[workspace]\n'
_szs_ref_binary = []


def szs_ref(command, data, *args):
    import os

    if not _szs_ref_binary:
        if os.environ.get("SZS_REF"):
            _szs_ref_binary.append(os.environ["SZS_REF"])
        else:
            build = tempfile.mkdtemp()
            (pathlib.Path(build) / "src").mkdir()
            (pathlib.Path(build) / "Cargo.toml").write_text(SZS_REF_CARGO)
            (pathlib.Path(build) / "src" / "main.rs").write_text(SZS_REF_SOURCE)
            subprocess.run(["cargo", "build", "--release", "-q", "--manifest-path", str(pathlib.Path(build) / "Cargo.toml")],
                           check=True, capture_output=True)
            _szs_ref_binary.append(str(pathlib.Path(build) / "target" / "release" / "szsref"))
    with tempfile.TemporaryDirectory() as tmp:
        path = pathlib.Path(tmp) / "input"
        path.write_bytes(data)
        return subprocess.run([_szs_ref_binary[0], command, str(path), *args], check=True, capture_output=True).stdout

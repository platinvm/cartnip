//! Writes everything an NSBTA says as text, in the format of `tools/DumpAnim.java`, which writes
//! what Nds4j reads. Curves are sampled at every frame up to the last multiple of 4, because after
//! it the files store the frames one by one and Nds4j does not read them so. Nds4j blends the
//! angles of two rotations and we blend their sines and cosines, so rotations are only compared
//! where they are stored: at the multiples of 4.

use cartnip_core::Error;
use cartnip_nsbta::NsbtaExt;
use std::fmt::Write;

pub fn dump(data: &[u8]) -> Result<String, Error> {
    let mut out = String::new();
    for animation in data.as_nsbta()?.animations()? {
        let animation = animation?;
        let frames = animation.frames();
        let name = animation.name();
        let name = name.to_str().unwrap_or("?");
        writeln!(out, "animation {name} frames {frames}").unwrap();
        let last = frames.saturating_sub(1) & !3;
        for material in animation.materials() {
            let material = material?;
            let name = material.name;
            writeln!(out, "material {}", name.to_str().unwrap_or("?")).unwrap();
            for frame in (0..frames).take_while(|&frame| frame <= last) {
                let [sin, cos] = material.rotation.at(frame)?;
                write!(out, "c {frame}").unwrap();
                for curve in &material.scale {
                    write!(out, " {:.5}", curve.at(frame)?).unwrap();
                }
                match frame % 4 {
                    0 => write!(out, " {:.5}", sin.atan2(cos).to_degrees()).unwrap(),
                    _ => out.push_str(" -"),
                }
                for curve in &material.translation {
                    write!(out, " {:.5}", curve.at(frame)?).unwrap();
                }
                out.push('\n');
            }
        }
    }
    Ok(out)
}

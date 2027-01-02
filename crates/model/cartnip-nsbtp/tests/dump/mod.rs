//! Writes everything an NSBTP says as text, in the format of `tools/DumpAnim.java`, which writes
//! what Nds4j reads: the keyframes of every material with the names they stand for, and what
//! it shows at the first 40 frames, at every 16th one and at the last.

use cartnip_core::Error;
use cartnip_nsbtp::{Animation, Keyframe, NsbtpExt};
use std::fmt::Write;

fn names(animation: &Animation<&[u8]>, key: Keyframe) -> Result<String, Error> {
    let (texture, palette) = (
        animation.texture_name(key.texture)?,
        animation.palette_name(key.palette)?,
    );
    Ok(format!(
        "{} {}",
        texture.to_str().unwrap_or("?"),
        palette.to_str().unwrap_or("?")
    ))
}

pub fn dump(data: &[u8]) -> Result<String, Error> {
    let mut out = String::new();
    for animation in data.as_nsbtp()?.animations()? {
        let animation = animation?;
        let frames = animation.frames();
        let name = animation.name();
        let name = name.to_str().unwrap_or("?");
        writeln!(out, "animation {name} frames {frames}").unwrap();
        for material in animation.materials() {
            let material = material?;
            let name = material.name;
            writeln!(out, "material {}", name.to_str().unwrap_or("?")).unwrap();
            for key in material.keyframes() {
                let key = key?;
                writeln!(out, "k {} {}", key.frame, names(&animation, key)?).unwrap();
            }
            for frame in 0..frames {
                if frame >= 40 && frame % 16 != 0 && frame != frames - 1 {
                    continue;
                }
                match material.at(frame)? {
                    Some(key) => writeln!(out, "a {frame} {}", names(&animation, key)?).unwrap(),
                    None => writeln!(out, "a {frame} -").unwrap(),
                }
            }
        }
    }
    Ok(out)
}

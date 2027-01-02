//! Writes everything an NSBCA says as text, in the format of `tools/DumpAnim.java`, which writes
//! what Nds4j reads. Curves are sampled at every frame up to the last multiple of 4, because
//! after it the files store the frames one by one and Nds4j does not read them so.

use cartnip_core::Error;
use cartnip_nsbca::{Channel, Curve, NsbcaExt};
use std::fmt::Write;

/// A translation or a scale: Nds4j gives the neutral value for a part that is left out.
fn curves(
    out: &mut String,
    tag: &str,
    part: &Channel<[Curve<&[u8]>; 3]>,
    neutral: f32,
    frames: impl Iterator<Item = u16>,
) -> Result<(), Error> {
    if let Channel::Bind = part {
        writeln!(out, "{tag} bind").unwrap();
        return Ok(());
    }
    for frame in frames {
        match part {
            Channel::Animated(curves) => {
                write!(out, "{tag} {frame}").unwrap();
                for curve in curves {
                    write!(out, " {:.5}", curve.at(frame)?).unwrap();
                }
                out.push('\n');
            }
            Channel::Identity => {
                writeln!(out, "{tag} {frame} {neutral:.5} {neutral:.5} {neutral:.5}").unwrap();
            }
            _ => unreachable!(),
        }
    }
    Ok(())
}

pub fn dump(data: &[u8]) -> Result<String, Error> {
    let mut out = String::new();
    for animation in data.as_nsbca()?.animations()? {
        let animation = animation?;
        let frames = animation.frames();
        let name = animation.name();
        let name = name.to_str().unwrap_or("?");
        writeln!(out, "animation {name} frames {frames}").unwrap();
        let last = frames.saturating_sub(1) & !3;
        let sampled = || (0..frames).take_while(move |&frame| frame <= last);
        for (i, track) in animation.tracks().enumerate() {
            let track = track?;
            writeln!(out, "track {i}").unwrap();
            curves(&mut out, "t", &track.translation, 0.0, sampled())?;
            if let Channel::Bind = track.rotation {
                writeln!(out, "r bind").unwrap();
            }
            for frame in sampled() {
                let matrix = match &track.rotation {
                    Channel::Animated(rotation) => rotation.at(frame)?,
                    Channel::Identity => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                    _ => break,
                };
                write!(out, "r {frame}").unwrap();
                for value in matrix.into_iter().flatten() {
                    write!(out, " {value:.5}").unwrap();
                }
                out.push('\n');
            }
            curves(&mut out, "s", &track.scale, 1.0, sampled())?;
        }
    }
    Ok(out)
}

//! Writes everything an NSBMA says as text, in the format of `tools/DumpAnim.java`, which writes
//! what Nds4j reads: for each material and channel, the constant or the value at every frame.

use cartnip_core::Error;
use cartnip_nsbma::NsbmaExt;
use std::fmt::Write;

pub fn dump(data: &[u8]) -> Result<String, Error> {
    let mut out = String::new();
    for animation in data.as_nsbma()?.animations()? {
        let animation = animation?;
        let frames = animation.frames();
        let name = animation.name();
        let name = name.to_str().unwrap_or("?");
        writeln!(out, "animation {name} frames {frames}").unwrap();
        for material in animation.materials() {
            let material = material?;
            let name = material.name;
            writeln!(out, "material {}", name.to_str().unwrap_or("?")).unwrap();
            for (tag, channel) in [
                ("diffuse", &material.diffuse),
                ("ambient", &material.ambient),
                ("specular", &material.specular),
                ("emission", &material.emission),
                ("alpha", &material.alpha),
            ] {
                match channel.constant() {
                    Some(value) => write!(out, "{tag} constant {value}").unwrap(),
                    None => {
                        write!(out, "{tag} frames").unwrap();
                        for frame in 0..frames {
                            write!(out, " {}", channel.at(frame)?).unwrap();
                        }
                    }
                }
                out.push('\n');
            }
        }
    }
    Ok(out)
}

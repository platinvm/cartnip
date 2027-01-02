//! Writes everything an NSBVA says as text, in the format of `tools/DumpAnim.java`, which writes
//! what Nds4j reads: for each frame, a 1 or 0 for each node.

use cartnip_core::Error;
use cartnip_nsbva::NsbvaExt;
use std::fmt::Write;

pub fn dump(data: &[u8]) -> Result<String, Error> {
    let mut out = String::new();
    for animation in data.as_nsbva()?.animations()? {
        let animation = animation?;
        let name = animation.name();
        let name = name.to_str().unwrap_or("?");
        let (frames, nodes) = (animation.frames(), animation.nodes());
        writeln!(out, "animation {name} frames {frames} nodes {nodes}").unwrap();
        for frame in 0..frames {
            write!(out, "f {frame} ").unwrap();
            for node in 0..nodes {
                out.push(if animation.is_visible(node, frame)? {
                    '1'
                } else {
                    '0'
                });
            }
            out.push('\n');
        }
    }
    Ok(out)
}

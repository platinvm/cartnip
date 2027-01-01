//! `model.nsbmd` is synthetic, written by `tools/make_fixtures.py`, and its texture block is the
//! one ndspy 4.2.0 wrote for `textures.nsbtx`. `model.vertices` is what romkit's renderer made
//! of it, position, normal, uv, colour and material of every corner. It does not come from our
//! code or from the script, and we match it bit for bit.
//!
//! Not compared with anything independent: the skeleton, the materials and the bounding box
//! (checked against the values the script put in), texture names (ndspy wrote only the TEX0
//! block), and real files: none were tried.

use cartnip_nsbmd::NsbmdExt;

const FILE: &[u8] = include_bytes!("../../../../testdata/model.nsbmd");

#[test]
fn mesh_matches_the_reference_bit_for_bit() {
    let file = FILE.as_nsbmd().unwrap();
    let model = file.models().unwrap().next().unwrap().unwrap();
    let mut bytes = Vec::new();
    for group in model.mesh().unwrap().groups {
        for v in group.vertices {
            for value in v.position.into_iter().chain(v.normal).chain(v.uv) {
                bytes.extend(value.to_bits().to_le_bytes());
            }
            bytes.extend(v.color);
            bytes.push(group.material.unwrap() as u8);
        }
    }
    assert!(bytes == include_bytes!("../../../../testdata/model.vertices"));
}

#[test]
fn parts_of_a_model() {
    let file = FILE.as_nsbmd().unwrap();
    let models: Vec<_> = file.models().unwrap().map(Result::unwrap).collect();
    assert_eq!(models.len(), 1);
    let model = &models[0];
    assert_eq!(
        (model.name().to_str(), model.scale()),
        (Some("figure"), 4.0)
    );
    assert_eq!(model.bounding_box(), ([-2.0, -4.0, -6.0], [4.0, 8.0, 12.0]));
    let nodes: Vec<_> = model.nodes().unwrap().iter().map(|n| n.name).collect();
    assert_eq!(
        nodes
            .iter()
            .map(|n| n.to_str().unwrap())
            .collect::<Vec<_>>(),
        ["root", "arm", "hand"]
    );

    let materials = model.materials().unwrap();
    assert_eq!(materials[0].texture.unwrap().to_str(), Some("sixteen"));
    assert_eq!(materials[1].texture, None);
    // Nothing is assigned, so the material's own name is the best guess.
    assert_eq!(materials[1].texture_name().to_str(), Some("photo"));
    assert_eq!((materials[1].alpha, materials[1].lights), (20, 3));
    let textures = file.textures().unwrap();
    assert!(textures
        .find_texture(materials[1].texture_name().as_bytes())
        .unwrap()
        .is_some());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    let Ok(file) = data.as_nsbmd() else { return };
    if let Some(tex0) = file.textures() {
        assert!(tex0.len() <= 255);
    }
    let Ok(models) = file.models() else { return };
    for model in models.filter_map(Result::ok) {
        let _ = (model.bounding_box(), model.scale(), model.nodes());
        let _ = (model.materials(), model.shapes());
        if let Ok(mesh) = model.mesh() {
            for group in mesh.groups {
                assert_eq!(group.vertices.len() % 3, 0);
            }
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for i in 0..FILE.len() {
        for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, FILE[i] ^ 0x55] {
            let mut damaged = FILE.to_vec();
            damaged[i] = value;
            use_it(&damaged);
        }
    }
    for len in 0..=FILE.len() {
        use_it(&FILE[..len]);
    }
}

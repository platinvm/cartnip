//! Matrix commands inside a shape: the ones that would move the model are refused, the rest is
//! skipped. Only the triangles are compared, with the synthetic `model.nsbmd` as the start.

use cartnip_core::Error;
use cartnip_nsbmd::NsbmdExt;

fn word(data: &[u8], at: usize) -> usize {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize
}

fn set_word(data: &mut [u8], at: usize, value: usize) {
    data[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
}

/// What the first entry of the dictionary at `at` leads to, relative to its section.
fn first_entry(data: &[u8], at: usize) -> usize {
    let entries = at + usize::from(data[at + 6]) + usize::from(data[at + 7]) * 256;
    word(data, entries + 4)
}

/// The model with the commands of its first shape replaced by `commands`, which are put at the
/// end of the file.
fn with_commands(commands: &[u8]) -> Vec<u8> {
    let mut file = include_bytes!("../../../../testdata/model.nsbmd").to_vec();
    let models = word(&file, 16);
    let model = models + first_entry(&file, models + 8);
    let shapes = model + word(&file, model + 0xC);
    let shape = shapes + first_entry(&file, shapes);
    file.resize(file.len().next_multiple_of(4), 0);
    let start = file.len();
    file.extend_from_slice(commands);
    let end = file.len();
    set_word(&mut file, shape + 8, start - shape);
    set_word(&mut file, shape + 12, end - start);
    set_word(&mut file, model, end - model);
    set_word(&mut file, models + 4, end - models);
    file
}

/// Four commands with their parameters: `[opcode, parameters...]` each, padded with NOPs.
fn list(commands: &[(u8, &[u32])]) -> Vec<u8> {
    let mut out = Vec::new();
    for group in commands.chunks(4) {
        let mut ops = [0u8; 4];
        for (op, (code, _)) in ops.iter_mut().zip(group) {
            *op = *code;
        }
        out.extend(ops);
        for (_, params) in group {
            out.extend(params.iter().flat_map(|p| p.to_le_bytes()));
        }
    }
    out
}

type Command<'a> = (u8, &'a [u32]);

fn mesh(commands: &[(u8, &[u32])]) -> Result<Vec<[f32; 3]>, Error> {
    let file = with_commands(&list(commands));
    let nsbmd = file.as_nsbmd().unwrap();
    let model = nsbmd.models().unwrap().next().unwrap().unwrap();
    let mesh = model.mesh()?;
    Ok(mesh
        .groups
        .iter()
        .flat_map(|g| g.vertices.iter().map(|v| v.position))
        .collect())
}

/// A triangle of three 10-bit packed vertices (1/64 units).
const TRIANGLE: [(u8, &[u32]); 5] = [
    (0x40, &[0]),
    (0x24, &[0x0000_0000]),
    (0x24, &[0x0000_0040]),
    (0x24, &[0x0001_0000]),
    (0x41, &[]),
];

fn with(before: &[(u8, &[u32])]) -> Result<Vec<[f32; 3]>, Error> {
    let all: Vec<(u8, &[u32])> = before.iter().copied().chain(TRIANGLE).collect();
    mesh(&all)
}

#[test]
fn harmless_commands_are_skipped() {
    let plain = with(&[]).unwrap();
    assert!(!plain.is_empty());
    // Position (1) and position-vector (2) modes, the matrix the others work on; material
    // and polygon settings that do not move anything.
    for mode in [1, 2, 5, 6] {
        assert_eq!(with(&[(0x10, &[mode])]).unwrap(), plain, "mode {mode}");
    }
    assert_eq!(
        with(&[(0x29, &[0]), (0x2A, &[0]), (0x2B, &[0])]).unwrap(),
        plain
    );
    // Identity is applied, not skipped: the first triangle is then drawn as it is stored.
    let drawn = with(&[(0x15, &[])]).unwrap();
    assert_eq!(
        drawn[..3],
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
    );
    assert_ne!(drawn, plain);
}

#[test]
fn commands_that_would_move_the_model_are_refused() {
    let matrix = [0u32; 16];
    let refused: [(&str, Vec<Command>); 10] = [
        ("projection mode", vec![(0x10, &[0])]),
        ("texture mode", vec![(0x10, &[3])]),
        ("push", vec![(0x11, &[])]),
        ("pop", vec![(0x12, &[1])]),
        ("store", vec![(0x13, &[1])]),
        ("load 4x4", vec![(0x16, &matrix)]),
        ("load 4x3", vec![(0x17, &matrix[..12])]),
        ("mult 4x4", vec![(0x18, &matrix)]),
        ("mult 4x3", vec![(0x19, &matrix[..12])]),
        ("mult 3x3", vec![(0x1A, &matrix[..9])]),
    ];
    for (name, commands) in refused {
        let error = with(&commands).unwrap_err();
        assert!(matches!(error, Error::Unsupported(_)), "{name}: {error}");
    }
}

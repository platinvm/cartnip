//! CRO (`CRO0`), the relocatable module of the 3DS: code and data that the system links into a running
//! program, with the symbols it exports, the symbols it imports from other modules, and the patches that
//! fix up its addresses.
//!
//! A file starts with 0x80 bytes of hashes, then a header of 0xB8 bytes (`CRO0` at 0x80) with the offset
//! and the number of entries of each table. The tables are the segments (code, read-only data, data and
//! zeroed data), exports by name and by index, the modules it imports from (each with indexed and
//! anonymous symbols), imports by name, and patches: *internal* (an address in the module that points
//! inside the module), *external* (an address to fill in with a symbol from elsewhere, in batches that
//! one symbol points at) and *static* (for the module that is linked into the program itself).
//! An address is a [`Tag`]: the segment in the low 4 bits and the offset in that segment in the rest.
//!
//! This reads the file as it is on disk, before the system has linked it: the pointers to the next and
//! previous module are zero, and the patches have not been applied. What a patch does is given
//! ([`Patch::kind`] is the number in the file, 2 is an absolute address and 3 a relative one, the
//! only two that the reference reads); applying them is not done here.
//!
//! Compared with the loader that wwylele wrote for IDA (`IDA_plugin_CRO`, Python): the segments,
//! every internal patch (the address and the value it patches in), every import batch with the symbol
//! it belongs to, and the named and indexed exports, on files written by our own script and on all 134
//! modules of one game (see the pull request). Not compared with anything independent: the export
//! tree and the static tables (only their bounds are checked, and no real file has static patches or
//! static anonymous symbols), named and indexed imports (no real file has them, and only the loader
//! reads them), and the patch kinds other than 2 and 3. The hashes are not checked. Damaged and cut
//! files give errors, and nothing is allocated for them.
#![no_std]

use cartnip_core::{le, Bytes, Error, Format, Result};

/// An address in a module: a segment and an offset in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tag(pub u32);

impl Tag {
    /// The number of the segment.
    #[must_use]
    pub const fn segment(self) -> u8 {
        (self.0 & 0xF) as u8
    }

    /// The offset in the segment.
    #[must_use]
    pub const fn offset(self) -> u32 {
        self.0 >> 4
    }
}

/// What a segment holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SegmentKind {
    /// Code.
    Text,
    /// Read-only data.
    Rodata,
    /// Data.
    Data,
    /// Zeroed data, which the file does not contain.
    Bss,
}

/// A piece of the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Segment {
    /// Where it starts: in the file, or for the zeroed data and the segments of the static module, in memory.
    pub offset: u32,
    /// How long it is.
    pub size: u32,
    /// What it holds.
    pub kind: SegmentKind,
}

/// A name and an address that this module offers to others.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct NamedExport<B> {
    /// The name, without its zero.
    pub name: B,
    /// Where it is.
    pub target: Tag,
}

/// The patch kind for an absolute address: the address of the source, plus the shift.
pub const ABSOLUTE: u8 = 2;
/// The patch kind for an address relative to the patched word: the source minus the target, plus the shift.
pub const RELATIVE: u8 = 3;

/// One word to patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Patch {
    /// The word to change.
    pub target: Tag,
    /// How: see [`ABSOLUTE`] and [`RELATIVE`]; the others are given as they are.
    pub kind: u8,
    /// For internal and static patches, the segment the value points into; for external ones, 1 on
    /// the last patch of a batch.
    pub source: u8,
    /// The second byte after the kind: in external patches, whether the symbol was resolved.
    pub resolved: u8,
    /// Added to the address of the source.
    pub shift: u32,
}

impl Patch {
    fn from_bytes(raw: [u8; 12]) -> Self {
        Patch {
            target: Tag(le::u32(&raw, 0)),
            kind: raw[4],
            source: raw[5],
            resolved: raw[6],
            shift: le::u32(&raw, 8),
        }
    }

    /// For an external patch: whether it is the last of its batch.
    #[must_use]
    pub fn is_last(&self) -> bool {
        self.source != 0
    }
}

/// A module that this one imports from.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ImportModule<B> {
    /// Its name.
    pub name: B,
    indexed: (u32, u32),
    anonymous: (u32, u32),
}

/// A symbol that is imported, with where its patches begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Import {
    /// The number of the symbol in its module, or for an anonymous one its tag; unused for named ones.
    pub key: u32,
    /// The offset in the file of the first of its patches: see [`Cro::batch`].
    pub batch: u32,
}

/// A module.
#[derive(Debug, Clone, Copy)]
pub struct Cro<B> {
    src: B,
    size: u32,
    /// The offset and size of the code and of the data, and the offset of the first table.
    code: (u32, u32),
    data: (u32, u32),
    /// The offsets and counts of the tables, in the order of the header from 0xC8 on.
    segments: (u32, u32),
    named_exports: (u32, u32),
    indexed_exports: (u32, u32),
    export_strings: (u32, u32),
    export_tree: (u32, u32),
    modules: (u32, u32),
    external: (u32, u32),
    named_imports: (u32, u32),
    indexed_imports: (u32, u32),
    anonymous_imports: (u32, u32),
    import_strings: (u32, u32),
    static_anonymous: (u32, u32),
    internal: (u32, u32),
    static_patches: (u32, u32),
}

const HEADER: u64 = 0x80;
const HEADER_END: u64 = 0x138;

impl<B: Bytes> Format<B> for Cro<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(HEADER, b"CRO0")?;
        let head: [u8; 0xB8] = src.array_at(HEADER)?;
        let size = le::u32(&head, 0x10);
        if u64::from(size) < HEADER_END {
            return Err(Error::Invalid("file size"));
        }
        // The module ends where it says.
        let src = src.slice(0, size.into())?;
        // Offset and count at a place of the header.
        let table = |at: usize, entry: u64| -> Result<(u32, u32)> {
            let (offset, count) = (le::u32(&head, at), le::u32(&head, at + 4));
            src.slice(offset.into(), u64::from(count) * entry)?;
            Ok((offset, count))
        };
        let strings = |at: usize| table(at, 1);
        let cro = Cro {
            size,
            code: (le::u32(&head, 0x30), le::u32(&head, 0x34)),
            data: (le::u32(&head, 0x38), le::u32(&head, 0x3C)),
            segments: table(0x48, 12)?,
            named_exports: table(0x50, 8)?,
            indexed_exports: table(0x58, 4)?,
            export_strings: strings(0x60)?,
            export_tree: table(0x68, 8)?,
            modules: table(0x70, 20)?,
            external: table(0x78, 12)?,
            named_imports: table(0x80, 8)?,
            indexed_imports: table(0x88, 8)?,
            anonymous_imports: table(0x90, 8)?,
            import_strings: strings(0x98)?,
            static_anonymous: table(0xA0, 8)?,
            internal: table(0xA8, 12)?,
            static_patches: table(0xB0, 12)?,
            src,
        };
        // The name must be in the file too. The segments need not be: in the static module they
        // are where the program is in memory, and the zeroed data is not in the file at all.
        cro.name()?;
        for i in 0..cro.segments.1 {
            cro.segment(i as usize)?;
        }
        Ok(cro)
    }
}

cartnip_core::probe_by_magic!(Cro, 0x80, b"CRO0");

impl<B: Bytes> Cro<B> {
    fn word(&self, at: u64) -> Result<u32> {
        self.src.u32_at(at)
    }

    /// The text ending at the first zero from `offset` on, in the file.
    fn text(&self, offset: u32) -> Result<B> {
        let rest = self.src.slice_from(offset.into())?;
        let mut len = 0;
        while len < rest.size() {
            if rest.u8_at(len)? == 0 {
                return rest.slice(0, len);
            }
            len += 1;
        }
        Err(Error::Invalid("text without an end"))
    }

    /// The name of the module, as in the header.
    pub fn name(&self) -> Result<B> {
        self.text(self.word(0x84)?)
    }

    /// The size of the file, as it says.
    #[must_use]
    pub fn file_size(&self) -> u32 {
        self.size
    }

    /// The address of the next module in the list the system keeps, 0 in a file.
    pub fn next_module(&self) -> Result<u32> {
        self.word(0x88)
    }

    /// The address of the previous module in the list the system keeps, 0 in a file.
    pub fn previous_module(&self) -> Result<u32> {
        self.word(0x8C)
    }

    /// The size of the zeroed data that the system adds.
    pub fn bss_size(&self) -> Result<u32> {
        self.word(0x94)
    }

    /// How many bytes of the module are fixed in place by the system.
    pub fn fixed_size(&self) -> Result<u32> {
        self.word(0x98)
    }

    /// The function to call when the module is loaded, if there is one.
    pub fn on_load(&self) -> Result<Option<Tag>> {
        self.hook(0xA4)
    }

    /// The function to call when the module is unloaded, if there is one.
    pub fn on_exit(&self) -> Result<Option<Tag>> {
        self.hook(0xA8)
    }

    /// The function to call for a symbol that is not resolved, if there is one.
    pub fn on_unresolved(&self) -> Result<Option<Tag>> {
        self.hook(0xAC)
    }

    fn hook(&self, at: u64) -> Result<Option<Tag>> {
        let tag = self.word(at)?;
        Ok((tag != 0 && tag != u32::MAX).then_some(Tag(tag)))
    }

    /// Where the code is in the file and how long it is.
    #[must_use]
    pub fn code(&self) -> (u32, u32) {
        self.code
    }

    /// Where the data is in the file and how long it is.
    #[must_use]
    pub fn data(&self) -> (u32, u32) {
        self.data
    }

    /// Where the table of segments is in the file.
    #[must_use]
    pub fn segment_table(&self) -> u32 {
        self.segments.0
    }

    /// The number of segments.
    #[must_use]
    pub fn segment_count(&self) -> usize {
        self.segments.1 as usize
    }

    /// One segment.
    pub fn segment(&self, index: usize) -> Result<Segment> {
        if index >= self.segment_count() {
            return Err(Error::Invalid("no such segment"));
        }
        let raw: [u8; 12] = self
            .src
            .array_at(u64::from(self.segments.0) + index as u64 * 12)?;
        let kind = match le::u32(&raw, 8) {
            0 => SegmentKind::Text,
            1 => SegmentKind::Rodata,
            2 => SegmentKind::Data,
            3 => SegmentKind::Bss,
            _ => return Err(Error::Invalid("segment kind")),
        };
        Ok(Segment {
            offset: le::u32(&raw, 0),
            size: le::u32(&raw, 4),
            kind,
        })
    }

    /// The offset of the address in a segment: where the segment starts plus the offset of the tag. That
    /// is a place in the file for all segments but the zeroed one.
    pub fn resolve(&self, tag: Tag) -> Result<u32> {
        let segment = self.segment(tag.segment().into())?;
        segment
            .offset
            .checked_add(tag.offset())
            .ok_or(Error::Invalid("address"))
    }

    /// The number of exports by name.
    #[must_use]
    pub fn named_export_count(&self) -> usize {
        self.named_exports.1 as usize
    }

    /// One export by name.
    pub fn named_export(&self, index: usize) -> Result<NamedExport<B>> {
        if index >= self.named_export_count() {
            return Err(Error::Invalid("no such export"));
        }
        let at = u64::from(self.named_exports.0) + index as u64 * 8;
        let name = self.word(at)?;
        self.inside(name, self.export_strings)?;
        Ok(NamedExport {
            name: self.text(name)?,
            target: Tag(self.word(at + 4)?),
        })
    }

    /// The number of exports by index.
    #[must_use]
    pub fn indexed_export_count(&self) -> usize {
        self.indexed_exports.1 as usize
    }

    /// One export by index: where symbol number `index` is.
    pub fn indexed_export(&self, index: usize) -> Result<Tag> {
        if index >= self.indexed_export_count() {
            return Err(Error::Invalid("no such export"));
        }
        Ok(Tag(self.word(
            u64::from(self.indexed_exports.0) + index as u64 * 4,
        )?))
    }

    /// The number of entries in the table of the export tree (which is not read).
    #[must_use]
    pub fn export_tree_count(&self) -> usize {
        self.export_tree.1 as usize
    }

    /// The number of modules imported from.
    #[must_use]
    pub fn module_count(&self) -> usize {
        self.modules.1 as usize
    }

    /// One module that this one imports from.
    pub fn module(&self, index: usize) -> Result<ImportModule<B>> {
        if index >= self.module_count() {
            return Err(Error::Invalid("no such module"));
        }
        let raw: [u8; 20] = self
            .src
            .array_at(u64::from(self.modules.0) + index as u64 * 20)?;
        let name = le::u32(&raw, 0);
        self.inside(name, self.import_strings)?;
        let (indexed, anonymous) = (
            (le::u32(&raw, 4), le::u32(&raw, 8)),
            (le::u32(&raw, 12), le::u32(&raw, 16)),
        );
        self.src.slice(indexed.0.into(), u64::from(indexed.1) * 8)?;
        self.src
            .slice(anonymous.0.into(), u64::from(anonymous.1) * 8)?;
        Ok(ImportModule {
            name: self.text(name)?,
            indexed,
            anonymous,
        })
    }

    /// The symbols of a module imported by index.
    pub fn indexed_imports<'a>(
        &'a self,
        module: &ImportModule<B>,
    ) -> impl Iterator<Item = Result<Import>> + 'a {
        self.imports(module.indexed)
    }

    /// The symbols of a module imported by address (without a name or an index).
    pub fn anonymous_imports<'a>(
        &'a self,
        module: &ImportModule<B>,
    ) -> impl Iterator<Item = Result<Import>> + 'a {
        self.imports(module.anonymous)
    }

    fn imports(&self, (offset, count): (u32, u32)) -> impl Iterator<Item = Result<Import>> + '_ {
        (0..u64::from(count)).map(move |i| {
            let raw: [u8; 8] = self.src.array_at(u64::from(offset) + i * 8)?;
            self.check_batch(le::u32(&raw, 4))?;
            Ok(Import {
                key: le::u32(&raw, 0),
                batch: le::u32(&raw, 4),
            })
        })
    }

    /// The number of imports by name.
    #[must_use]
    pub fn named_import_count(&self) -> usize {
        self.named_imports.1 as usize
    }

    /// One import by name: its name and where its patches begin.
    pub fn named_import(&self, index: usize) -> Result<(B, Import)> {
        if index >= self.named_import_count() {
            return Err(Error::Invalid("no such import"));
        }
        let raw: [u8; 8] = self
            .src
            .array_at(u64::from(self.named_imports.0) + index as u64 * 8)?;
        let name = le::u32(&raw, 0);
        self.inside(name, self.import_strings)?;
        self.check_batch(le::u32(&raw, 4))?;
        Ok((
            self.text(name)?,
            Import {
                key: 0,
                batch: le::u32(&raw, 4),
            },
        ))
    }

    /// The number of imports by index, in all modules together.
    #[must_use]
    pub fn indexed_import_count(&self) -> usize {
        self.indexed_imports.1 as usize
    }

    /// The number of imports by address, in all modules together.
    #[must_use]
    pub fn anonymous_import_count(&self) -> usize {
        self.anonymous_imports.1 as usize
    }

    /// The number of static anonymous symbols (which are not read).
    #[must_use]
    pub fn static_anonymous_count(&self) -> usize {
        self.static_anonymous.1 as usize
    }

    /// Whether `offset` is in the strings `(start, size)`.
    fn inside(&self, offset: u32, (start, size): (u32, u32)) -> Result<()> {
        if offset >= start && u64::from(offset) < u64::from(start) + u64::from(size) {
            Ok(())
        } else {
            Err(Error::Invalid("name offset"))
        }
    }

    /// A batch starts on a patch of the external table.
    fn check_batch(&self, at: u32) -> Result<()> {
        let (start, count) = self.external;
        let end = u64::from(start) + u64::from(count) * 12;
        if at < start || u64::from(at) >= end || (at - start) % 12 != 0 {
            return Err(Error::Invalid("patch batch"));
        }
        Ok(())
    }

    /// The external patches of the batch that starts at `offset` (from an [`Import`]): they end at the
    /// one marked as the last, or at the end of the table, which is an error.
    pub fn batch(&self, offset: u32) -> impl Iterator<Item = Result<Patch>> + '_ {
        let mut at = Some(offset);
        core::iter::from_fn(move || {
            let here = at.take()?;
            let patch = self
                .check_batch(here)
                .and_then(|()| self.src.array_at(here.into()))
                .map(Patch::from_bytes);
            match &patch {
                Ok(p) if !p.is_last() => at = here.checked_add(12),
                Ok(_) => {}
                Err(_) => {}
            }
            Some(patch)
        })
    }

    /// The number of external patches in the table.
    #[must_use]
    pub fn external_patch_count(&self) -> usize {
        self.external.1 as usize
    }

    /// One external patch of the table, whatever batch it is in.
    pub fn external_patch(&self, index: usize) -> Result<Patch> {
        Self::patch(&self.src, self.external, index)
    }

    /// The number of internal patches.
    #[must_use]
    pub fn internal_patch_count(&self) -> usize {
        self.internal.1 as usize
    }

    /// One internal patch.
    pub fn internal_patch(&self, index: usize) -> Result<Patch> {
        Self::patch(&self.src, self.internal, index)
    }

    /// The number of static patches.
    #[must_use]
    pub fn static_patch_count(&self) -> usize {
        self.static_patches.1 as usize
    }

    /// One static patch.
    pub fn static_patch(&self, index: usize) -> Result<Patch> {
        Self::patch(&self.src, self.static_patches, index)
    }

    fn patch(src: &B, (offset, count): (u32, u32), index: usize) -> Result<Patch> {
        if index >= count as usize {
            return Err(Error::Invalid("no such patch"));
        }
        let raw = src.array_at(u64::from(offset) + index as u64 * 12)?;
        Ok(Patch::from_bytes(raw))
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_cro`](CroExt::as_cro) to any bytes.
    pub trait CroExt {
        /// Interprets these bytes as a CRO module.
        fn as_cro -> Cro;
    }
}

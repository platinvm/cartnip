//! TMD, the title metadata of a 3DS title: which title it is, which version, and the list of its contents (id, index,
//! type, size and hash of each). It is in every CIA ([`cartnip-cia`]'s `tmd()` gives the bytes), in the CDN
//! download of a title (a file called `tmd`) and in an installed title.
//!
//! The file is a signature (a type, the signature and padding, so 0x140 bytes for the usual RSA-2048), a header of
//! 0xC4 bytes, 64 content info records of 0x24 bytes, and a content chunk record of 0x30 bytes for each content.
//! Numbers are big-endian, except the two save data sizes.
//!
//! Nothing here checks a hash or a signature: there is nothing to compute them with, and the hashes are given as
//! they are ([`Tmd::info_records_hash`], [`InfoRecord::hash`], [`Chunk::hash`]).
//!
//! There is no magic number, so [`Probe`] says at most `Likely`: the signature type is one of the six that exist, and
//! the content records fit.
//!
//! Compared with the TMD reader of pyctr 0.7.6 and with ctrtool 1.3.0 on the fixtures, which have every signature
//! type (see the pull request). Not tried on a real TMD. Not read: the reserved fields and the signature itself
//! (its bytes are given).
//!
//! [`cartnip-cia`]: https://docs.rs/cartnip-cia
#![no_std]

use cartnip_core::{be, trim_zero, Bytes, Confidence, Error, Format, Probe, Result};

/// The size of the header after the signature.
const HEADER: u64 = 0xC4;
/// The content info records: 64 of 0x24 bytes.
const INFO_SIZE: u64 = 0x24;
const INFO_COUNT: usize = 64;
/// The size of a content chunk record.
const CHUNK_SIZE: u64 = 0x30;

/// How the TMD is signed. The signature is never checked here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SignatureType {
    /// RSA-4096 with SHA-1.
    Rsa4096Sha1,
    /// RSA-2048 with SHA-1.
    Rsa2048Sha1,
    /// ECDSA with SHA-1.
    EcdsaSha1,
    /// RSA-4096 with SHA-256.
    Rsa4096Sha256,
    /// RSA-2048 with SHA-256, what titles have.
    Rsa2048Sha256,
    /// ECDSA with SHA-256.
    EcdsaSha256,
}

impl SignatureType {
    fn from_code(code: u32) -> Result<Self> {
        Ok(match code {
            0x10000 => SignatureType::Rsa4096Sha1,
            0x10001 => SignatureType::Rsa2048Sha1,
            0x10002 => SignatureType::EcdsaSha1,
            0x10003 => SignatureType::Rsa4096Sha256,
            0x10004 => SignatureType::Rsa2048Sha256,
            0x10005 => SignatureType::EcdsaSha256,
            _ => return Err(Error::Invalid("signature type")),
        })
    }

    /// The number the file starts with.
    #[must_use]
    pub fn code(self) -> u32 {
        match self {
            SignatureType::Rsa4096Sha1 => 0x10000,
            SignatureType::Rsa2048Sha1 => 0x10001,
            SignatureType::EcdsaSha1 => 0x10002,
            SignatureType::Rsa4096Sha256 => 0x10003,
            SignatureType::Rsa2048Sha256 => 0x10004,
            SignatureType::EcdsaSha256 => 0x10005,
        }
    }

    /// The size of the signature, and of the padding after it.
    #[must_use]
    pub fn sizes(self) -> (u64, u64) {
        match self {
            SignatureType::Rsa4096Sha1 | SignatureType::Rsa4096Sha256 => (0x200, 0x3C),
            SignatureType::Rsa2048Sha1 | SignatureType::Rsa2048Sha256 => (0x100, 0x3C),
            SignatureType::EcdsaSha1 | SignatureType::EcdsaSha256 => (0x3C, 0x40),
        }
    }
}

/// A title version, as it is shown: `major.minor.micro`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TitleVersion(pub u16);

impl TitleVersion {
    /// The first number (6 bits).
    #[must_use]
    pub fn major(self) -> u8 {
        (self.0 >> 10) as u8
    }

    /// The second number (6 bits).
    #[must_use]
    pub fn minor(self) -> u8 {
        ((self.0 >> 4) & 0x3F) as u8
    }

    /// The third number (4 bits).
    #[must_use]
    pub fn micro(self) -> u8 {
        (self.0 & 0xF) as u8
    }
}

/// A name in a fixed-size field, padded with zeros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Name<const N: usize>(pub [u8; N]);

impl<const N: usize> Name<N> {
    /// The name without the zeros after it.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        trim_zero(&self.0)
    }
}

/// Title metadata.
#[derive(Debug, Clone, Copy)]
pub struct Tmd<B> {
    src: B,
    signature: SignatureType,
    /// Where the header starts.
    at: u64,
    head: [u8; HEADER as usize],
}

impl<B: Bytes> Format<B> for Tmd<B> {
    fn parse(src: B) -> Result<Self> {
        let signature = SignatureType::from_code(src.u32_be_at(0)?)?;
        let (size, padding) = signature.sizes();
        let at = 4 + size + padding;
        let head: [u8; HEADER as usize] = src.array_at(at)?;
        let count = u64::from(be::u16(&head, 0x9E));
        let end = at + HEADER + INFO_SIZE * INFO_COUNT as u64 + count * CHUNK_SIZE;
        // The records must fit.
        src.slice(at, end - at)?;
        Ok(Tmd {
            src,
            signature,
            at,
            head,
        })
    }
}

impl<B: Bytes> Probe<B> for Tmd<B> {
    fn probe(src: &B) -> Confidence {
        Confidence::unmarked(Tmd::parse(src.clone()).is_ok())
    }
}

impl<B: Bytes> Tmd<B> {
    /// How it is signed.
    #[must_use]
    pub fn signature_type(&self) -> SignatureType {
        self.signature
    }

    /// The signature, as it is.
    pub fn signature(&self) -> Result<B> {
        self.src.slice(4, self.signature.sizes().0)
    }

    /// The name of what issued it, such as `Root-CA00000003-CP0000000b`.
    #[must_use]
    pub fn issuer(&self) -> Name<0x40> {
        Name(be::array(&self.head, 0))
    }

    /// The version of the format (1).
    #[must_use]
    pub fn version(&self) -> u8 {
        self.head[0x40]
    }

    /// The version of the list of revoked certificate authorities.
    #[must_use]
    pub fn ca_crl_version(&self) -> u8 {
        self.head[0x41]
    }

    /// The version of the list of revoked signers.
    #[must_use]
    pub fn signer_crl_version(&self) -> u8 {
        self.head[0x42]
    }

    /// The system version the title needs (0 for most).
    #[must_use]
    pub fn system_version(&self) -> u64 {
        be::u64(&self.head, 0x44)
    }

    /// The id of the title, such as `0x0004000000055D00`.
    #[must_use]
    pub fn title_id(&self) -> u64 {
        be::u64(&self.head, 0x4C)
    }

    /// The type of the title (flags).
    #[must_use]
    pub fn title_type(&self) -> u32 {
        be::u32(&self.head, 0x54)
    }

    /// The group the title is in.
    #[must_use]
    pub fn group_id(&self) -> u16 {
        be::u16(&self.head, 0x58)
    }

    /// The size of the save data, little-endian in the file.
    #[must_use]
    pub fn save_size(&self) -> u32 {
        u32::from_le_bytes(be::array(&self.head, 0x5A))
    }

    /// The size of the save data of the DS title inside (`SRL`), little-endian in the file.
    #[must_use]
    pub fn srl_save_size(&self) -> u32 {
        u32::from_le_bytes(be::array(&self.head, 0x5E))
    }

    /// The flags of the `SRL` (1 for a title that only runs on a 3DS).
    #[must_use]
    pub fn srl_flag(&self) -> u8 {
        self.head[0x66]
    }

    /// The access rights.
    #[must_use]
    pub fn access_rights(&self) -> u32 {
        be::u32(&self.head, 0x98)
    }

    /// The version of the title.
    #[must_use]
    pub fn title_version(&self) -> TitleVersion {
        TitleVersion(be::u16(&self.head, 0x9C))
    }

    /// The number of contents.
    #[must_use]
    pub fn content_count(&self) -> u16 {
        be::u16(&self.head, 0x9E)
    }

    /// The index of the content to start.
    #[must_use]
    pub fn boot_content(&self) -> u16 {
        be::u16(&self.head, 0xA0)
    }

    /// The SHA-256 of the content info records, as it is.
    #[must_use]
    pub fn info_records_hash(&self) -> [u8; 32] {
        be::array(&self.head, 0xA4)
    }

    fn records_at(&self) -> u64 {
        self.at + HEADER
    }

    /// The content info record at an index (0 to 63). Unused ones are all zeros, see
    /// [`is_empty`](InfoRecord::is_empty).
    pub fn info_record(&self, index: usize) -> Result<InfoRecord> {
        if index >= INFO_COUNT {
            return Err(Error::Invalid("no such info record"));
        }
        let raw: [u8; INFO_SIZE as usize] = self
            .src
            .array_at(self.records_at() + index as u64 * INFO_SIZE)?;
        Ok(InfoRecord {
            index_offset: be::u16(&raw, 0),
            command_count: be::u16(&raw, 2),
            hash: be::array(&raw, 4),
        })
    }

    /// The content chunk record at an index: the content with that place in the list (not its content index).
    pub fn content(&self, index: usize) -> Result<Chunk> {
        if index >= usize::from(self.content_count()) {
            return Err(Error::Invalid("no such content"));
        }
        let at = self.records_at() + INFO_SIZE * INFO_COUNT as u64 + index as u64 * CHUNK_SIZE;
        let raw: [u8; CHUNK_SIZE as usize] = self.src.array_at(at)?;
        Ok(Chunk {
            id: be::u32(&raw, 0),
            index: be::u16(&raw, 4),
            kind: be::u16(&raw, 6),
            size: be::u64(&raw, 8),
            hash: be::array(&raw, 16),
        })
    }

    /// The content chunk records in order.
    pub fn contents(&self) -> impl Iterator<Item = Result<Chunk>> + '_ {
        (0..usize::from(self.content_count())).map(|i| self.content(i))
    }
}

/// A content info record: a range of content chunk records and the hash of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct InfoRecord {
    /// The place of the first content chunk record it covers.
    pub index_offset: u16,
    /// How many content chunk records it covers.
    pub command_count: u16,
    /// The SHA-256 of those records, as it is.
    pub hash: [u8; 32],
}

impl InfoRecord {
    /// Whether the record is all zeros, which is how unused ones are.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.index_offset == 0 && self.command_count == 0 && self.hash == [0; 32]
    }
}

/// A content chunk record: one content of the title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Chunk {
    /// The id of the content, used in the name of its file.
    pub id: u32,
    /// The content index: 0 is the program, 1 the manual, 2 the download play child.
    pub index: u16,
    /// The type flags, see [`encrypted`](Chunk::encrypted) and the methods after it.
    pub kind: u16,
    /// The size of the content in bytes.
    pub size: u64,
    /// The SHA-256 of the content, as it is.
    pub hash: [u8; 32],
}

impl Chunk {
    /// Whether the content is encrypted with the key of the title.
    #[must_use]
    pub fn encrypted(&self) -> bool {
        self.kind & 1 != 0
    }

    /// Whether the content is on a game card.
    #[must_use]
    pub fn disc(&self) -> bool {
        self.kind & 2 != 0
    }

    /// Whether the content is hashed by the CFM.
    #[must_use]
    pub fn cfm(&self) -> bool {
        self.kind & 4 != 0
    }

    /// Whether the title works without the content.
    #[must_use]
    pub fn optional(&self) -> bool {
        self.kind & 0x4000 != 0
    }

    /// Whether the content is shared with other titles.
    #[must_use]
    pub fn shared(&self) -> bool {
        self.kind & 0x8000 != 0
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_tmd`](TmdExt::as_tmd) to any bytes.
    pub trait TmdExt {
        /// Interprets these bytes as a TMD.
        fn as_tmd -> Tmd;
    }
}

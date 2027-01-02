//! A ticket of a 3DS title: the right to use it, with the encrypted title key that decrypts its contents, the id of
//! the title, the console it is for, and which contents it enables. It is in every CIA ([`cartnip-cia`]'s `ticket()`
//! gives the bytes) and, as `cetk`, in the CDN download of a title.
//!
//! The file is a signature (a type, the signature and padding, so 0x140 bytes for the usual RSA-2048), a header of
//! 0x164 bytes, and then, in the tickets of the 3DS, a content index: a small header, section headers, and records
//! that hold a mask of 0x400 content indexes each. Numbers are big-endian, except the account id.
//!
//! Nothing here decrypts or checks a signature. [`Ticket::title_key`] is the key as it is in the file, encrypted
//! with a common key that this crate does not have.
//!
//! There is no magic number, so [`Probe`] says at most `Likely`: the signature type is one of the six that exist,
//! and the header fits.
//!
//! Compared with pyctr 0.7.6, which reads three fields (title key, title id, common key index), and with ctrtool
//! 1.3.0, which reads the rest that is named here except the issuer's key and the versions, on the fixtures (see the
//! pull request). Not tried on a real ticket. Fields that neither reads rest on 3dbrew only.
//!
//! [`cartnip-cia`]: https://docs.rs/cartnip-cia
#![no_std]

use cartnip_core::{be, trim_zero, Bytes, Confidence, Error, Format, Probe, Result};

/// The size of the header after the signature.
const HEADER: u64 = 0x164;
/// The size of the header of the content index.
const INDEX_HEADER: u64 = 0x14;
/// The size of a section header of the content index.
const SECTION: u64 = 0x14;
/// The size of a record of contents: an offset and a mask of 0x400 bits.
const RECORD: u64 = 0x84;
/// The kind of section that holds records of contents.
const CONTENT_SECTION: u16 = 3;
/// The limit that counts launches (of a demo).
const LAUNCH_COUNT: u32 = 4;

/// How the ticket is signed. The signature is never checked here.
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
    /// RSA-2048 with SHA-256, what tickets have.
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

/// A ticket.
#[derive(Debug, Clone, Copy)]
pub struct Ticket<B> {
    src: B,
    signature: SignatureType,
    /// Where the header starts.
    at: u64,
    head: [u8; HEADER as usize],
}

impl<B: Bytes> Format<B> for Ticket<B> {
    fn parse(src: B) -> Result<Self> {
        let signature = SignatureType::from_code(src.u32_be_at(0)?)?;
        let (size, padding) = signature.sizes();
        let at = 4 + size + padding;
        let head = src.array_at(at)?;
        Ok(Ticket {
            src,
            signature,
            at,
            head,
        })
    }
}

impl<B: Bytes> Probe<B> for Ticket<B> {
    fn probe(src: &B) -> Confidence {
        Confidence::unmarked(Ticket::parse(src.clone()).is_ok_and(|t| t.content_index().is_ok()))
    }
}

impl<B: Bytes> Ticket<B> {
    /// How it is signed.
    #[must_use]
    pub fn signature_type(&self) -> SignatureType {
        self.signature
    }

    /// The signature, as it is.
    pub fn signature(&self) -> Result<B> {
        self.src.slice(4, self.signature.sizes().0)
    }

    /// The name of what issued it, such as `Root-CA00000003-XS0000000c`.
    #[must_use]
    pub fn issuer(&self) -> Name<0x40> {
        Name(be::array(&self.head, 0))
    }

    /// The public key of the ticket server (an ECC key).
    #[must_use]
    pub fn ecc_public_key(&self) -> [u8; 0x3C] {
        be::array(&self.head, 0x40)
    }

    /// The version of the format (1).
    #[must_use]
    pub fn version(&self) -> u8 {
        self.head[0x7C]
    }

    /// The version of the list of revoked certificate authorities.
    #[must_use]
    pub fn ca_crl_version(&self) -> u8 {
        self.head[0x7D]
    }

    /// The version of the list of revoked signers.
    #[must_use]
    pub fn signer_crl_version(&self) -> u8 {
        self.head[0x7E]
    }

    /// The title key, encrypted, as it is in the file.
    #[must_use]
    pub fn title_key(&self) -> [u8; 16] {
        be::array(&self.head, 0x7F)
    }

    /// The id of the ticket.
    #[must_use]
    pub fn ticket_id(&self) -> u64 {
        be::u64(&self.head, 0x90)
    }

    /// The id of the console the ticket is for (0 for any).
    #[must_use]
    pub fn console_id(&self) -> u32 {
        be::u32(&self.head, 0x98)
    }

    /// The id of the title, such as `0x0004000000055D00`.
    #[must_use]
    pub fn title_id(&self) -> u64 {
        be::u64(&self.head, 0x9C)
    }

    /// The version of the title that the ticket is for: `major << 10 | minor << 4 | micro`, as in a TMD.
    #[must_use]
    pub fn title_version(&self) -> u16 {
        be::u16(&self.head, 0xA6)
    }

    /// The license type.
    #[must_use]
    pub fn license_type(&self) -> u8 {
        self.head[0xB0]
    }

    /// Which common key the title key is encrypted with (0 to 5).
    #[must_use]
    pub fn common_key_index(&self) -> u8 {
        self.head[0xB1]
    }

    /// The id of the account of the eShop that bought it. It is little-endian in the file, unlike the numbers around
    /// it.
    #[must_use]
    pub fn eshop_account_id(&self) -> u32 {
        u32::from_le_bytes(be::array(&self.head, 0xDC))
    }

    /// The audit field.
    #[must_use]
    pub fn audit(&self) -> u8 {
        self.head[0xE1]
    }

    /// The limit at an index (0 to 7): a code for what is limited, and the limit. Unused ones are zeros.
    pub fn limit(&self, index: usize) -> Result<(u32, u32)> {
        if index >= 8 {
            return Err(Error::Invalid("no such limit"));
        }
        let at = 0x124 + index * 8;
        Ok((be::u32(&self.head, at), be::u32(&self.head, at + 4)))
    }

    /// How many times a demo may be launched, if a limit says it (the last one that does).
    #[must_use]
    pub fn launch_count(&self) -> Option<u32> {
        (0..8)
            .filter_map(|i| self.limit(i).ok())
            .filter(|&(code, _)| code == LAUNCH_COUNT)
            .map(|(_, limit)| limit)
            .last()
    }

    /// The content index, if the ticket has one: what follows the header.
    pub fn content_index(&self) -> Result<Option<ContentIndex<B>>> {
        let at = self.at + HEADER;
        if at == self.src.size() {
            return Ok(None);
        }
        let head: [u8; INDEX_HEADER as usize] = self.src.array_at(at)?;
        if be::u16(&head, 0) != 1 || u64::from(be::u16(&head, 2)) != INDEX_HEADER {
            return Err(Error::Invalid("content index header"));
        }
        if u64::from(be::u32(&head, 8)) != INDEX_HEADER || u64::from(be::u16(&head, 0xE)) != SECTION
        {
            return Err(Error::Invalid("content index section headers"));
        }
        let data = self.src.slice(at, u64::from(be::u32(&head, 4)))?;
        let sections = be::u16(&head, 0xC);
        data.slice(INDEX_HEADER, u64::from(sections) * SECTION)?;
        let index = ContentIndex { data, sections };
        // Every section must hold its records.
        for i in 0..usize::from(sections) {
            index.section(i)?;
        }
        Ok(Some(index))
    }
}

/// The content index of a ticket: which contents it enables.
#[derive(Debug, Clone, Copy)]
pub struct ContentIndex<B> {
    /// The index, from its header on.
    data: B,
    sections: u16,
}

/// A section header of the content index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Section {
    /// Where the records start, from the start of the content index.
    pub offset: u32,
    /// The number of records.
    pub records: u32,
    /// The size of a record.
    pub record_size: u32,
    /// The kind of section: 3 for records of contents.
    pub kind: u16,
    /// The flags.
    pub flags: u16,
}

impl<B: Bytes> ContentIndex<B> {
    /// The number of sections.
    #[must_use]
    pub fn len(&self) -> usize {
        usize::from(self.sections)
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sections == 0
    }

    /// The header of the section at an index.
    pub fn section(&self, index: usize) -> Result<Section> {
        if index >= self.len() {
            return Err(Error::Invalid("no such section"));
        }
        let raw: [u8; SECTION as usize] =
            self.data.array_at(INDEX_HEADER + index as u64 * SECTION)?;
        let section = Section {
            offset: be::u32(&raw, 0),
            records: be::u32(&raw, 4),
            record_size: be::u32(&raw, 8),
            kind: be::u16(&raw, 0x10),
            flags: be::u16(&raw, 0x12),
        };
        if section.kind == CONTENT_SECTION && u64::from(section.record_size) != RECORD {
            return Err(Error::Invalid("size of content records"));
        }
        // The records must lie in the index.
        self.data.slice(
            u64::from(section.offset),
            u64::from(section.records) * u64::from(section.record_size),
        )?;
        Ok(section)
    }

    /// Whether the ticket enables the content with a content index (0 to 0xFFFF): a bit of a mask that a record
    /// of a section of contents gives for 0x400 indexes from its offset, starting from the lowest bit of the first
    /// byte. Records with an offset above 0xFC00 are not counted.
    pub fn enabled(&self, content: u16) -> Result<bool> {
        for s in 0..self.len() {
            let section = self.section(s)?;
            if section.kind != CONTENT_SECTION {
                continue;
            }
            for r in 0..u64::from(section.records) {
                let at = u64::from(section.offset) + r * RECORD;
                let first = self.data.u32_be_at(at)?;
                let Some(bit) = u32::from(content).checked_sub(first).filter(|&b| b < 0x400) else {
                    continue;
                };
                if first > 0xFC00 {
                    continue;
                }
                let byte = self.data.u8_at(at + 4 + u64::from(bit / 8))?;
                if byte >> (bit % 8) & 1 != 0 {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_ticket`](TicketExt::as_ticket) to any bytes.
    pub trait TicketExt {
        /// Interprets these bytes as a ticket.
        fn as_ticket -> Ticket;
    }
}

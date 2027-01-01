use core::fmt;

/// Result alias used by all format crates.
pub type Result<T, E = Error> = core::result::Result<T, E>;

/// Why some bytes could not be read or interpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A read or slice went past the end of the data.
    OutOfBounds {
        /// Where the access started, relative to the source it was made on.
        offset: u64,
        /// How many bytes were requested.
        len: u64,
        /// How many bytes the source has.
        size: u64,
    },
    /// The signature is not the one this format starts with.
    BadMagic {
        /// What the format requires.
        expected: [u8; 4],
        /// What was there instead.
        found: [u8; 4],
    },
    /// The data contradicts itself or the format.
    Invalid(&'static str),
    /// The data may be valid, but this variant is not implemented.
    Unsupported(&'static str),
    /// The underlying file could not be read.
    #[cfg(feature = "std")]
    Io(std::io::ErrorKind),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::OutOfBounds { offset, len, size } => {
                write!(f, "{len} bytes at {offset:#x} do not fit in {size} bytes")
            }
            Error::BadMagic { expected, found } => write!(
                f,
                "expected signature \"{}\", found \"{}\"",
                expected.escape_ascii(),
                found.escape_ascii()
            ),
            Error::Invalid(what) => write!(f, "invalid data: {what}"),
            Error::Unsupported(what) => write!(f, "unsupported: {what}"),
            #[cfg(feature = "std")]
            Error::Io(kind) => write!(f, "could not read: {kind}"),
        }
    }
}

impl core::error::Error for Error {}

#[cfg(feature = "std")]
impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::Io(error.kind())
    }
}

#[cfg(feature = "std")]
impl From<Error> for std::io::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Io(kind) => kind.into(),
            other => std::io::Error::new(std::io::ErrorKind::InvalidData, other),
        }
    }
}

//! Changing a Tibia client's memory so it logs in to another server.
//!
//! Everything here works through [`Memory`], so each patch can be tested against a synthetic image; the
//! real implementation over another process lives in `crate::win32`.

pub mod classic;
pub mod keys;
pub mod modern;
pub mod pe;
pub mod search;

#[cfg(test)]
pub(crate) mod fake;

/// Read and write access to a client's address space.
pub trait Memory {
    fn read(&self, address: u64, len: usize) -> Result<Vec<u8>, PatchError>;

    /// Writes `bytes`, including over read-only and executable pages.
    fn write(&self, address: u64, bytes: &[u8]) -> Result<(), PatchError>;
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatchError {
    #[error("Could not access the Tibia client's memory.")]
    Read { address: u64 },
    #[error("Could not access the Tibia client's memory.")]
    Write { address: u64 },
    #[error("This does not look like a Tibia client.")]
    NotAnImage,
    #[error("This does not look like a Tibia client.")]
    MissingSection(&'static str),
    #[error("This Tibia client is not supported.")]
    UnsupportedClient,
    #[error("The server address is too long for this client (at most {max} characters).")]
    HostTooLong { max: usize },
    #[error("The server address can only use plain ASCII characters.")]
    NonAsciiHost,
    #[error("The login URL is too long for this client (at most {max} characters).")]
    UrlTooLong { max: usize },
}

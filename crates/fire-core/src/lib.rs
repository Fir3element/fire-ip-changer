//! Core logic of Fire IP Changer.

#![deny(unsafe_code)]

pub mod address;
pub mod apply;
pub mod client;
pub mod link;
pub mod patch;
pub mod servers;
pub mod session;
pub mod settings;
pub mod status;
#[allow(unsafe_code)]
pub mod win32;

pub use address::{AddressError, ClientFamily, DEFAULT_PORT, ServerAddress, parse_server};

//! Shared types of Hearth 2.0: errors, data folders, the user's sandbox settings and small
//! text helpers. Every other crate depends on this one; it depends on none of them.

pub mod env;
pub mod error;
pub mod paths;
pub mod settings;
pub mod share;
pub mod text;

pub use error::{HearthError, HearthResult};

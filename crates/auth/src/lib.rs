//! Accounts and sign-in (spec 01): Device Code sign-in, pasted tokens, token storage in
//! the Windows Credential Manager, validation and refresh, capability gating (1.54).
//! No Tauri here; `app/src/auth` wires it up.

// V117-02 `println!` and `eprintln!` that never panic when the stream is closed (a launcher
// that went away): they shadow std's for the whole crate. See `cyex_core::stdio`.
#[allow(unused_macros)]
macro_rules! eprintln {
    () => { ::cyex_core::stdio::err_line(format_args!("")) };
    ($($t:tt)*) => { ::cyex_core::stdio::err_line(format_args!($($t)*)) };
}
#[allow(unused_macros)]
macro_rules! println {
    () => { ::cyex_core::stdio::out_line(format_args!("")) };
    ($($t:tt)*) => { ::cyex_core::stdio::out_line(format_args!($($t)*)) };
}

pub mod browser;
pub mod caps;
mod chat;
mod cyex;
pub mod cyextv;
pub mod device;
mod error;
pub mod inspect;
pub mod keeper;
mod kind;
pub mod oidc;
pub mod paste;
pub mod roster;
pub mod scopes;
pub mod secrets;
mod seventv;
mod vault;
mod view;

pub use caps::Feature;
pub use chat::{chat_token, chat_token_kind};
pub use cyex::{CyexSession, CyexSessions};
pub use cyextv::CyextvError;
pub use cyextv::sessions::CyextvSessions;
pub use error::AuthError;
pub use kind::TokenKind;
pub use secrets::Secret;
pub use seventv::{SevenTvToken, SevenTvTokens, date as seventv_date};
pub use vault::{TokenState, Vault};
pub use view::{AccountView, CyextvView, SevenTvView, TokenView, views};

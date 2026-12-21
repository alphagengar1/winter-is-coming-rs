//! Claude Code session status: Claude Code's HTTP hooks post to a small server inside the app, which
//! keeps one entry per session and answers permission requests with the user's decision.
//!
//! Everything here is plain Rust and runs on any platform; the app supplies the cards, the menu and
//! the jump to the session.

pub mod awake;
pub mod desktop;
pub mod hooks;
pub mod limits;
pub mod permission;
pub mod present;
pub mod pet;
pub mod server;
pub mod sessions;
pub mod settings_file;
pub mod summary;
pub mod tray;

pub use hooks::{tool_summary, Host, HookInput};
pub use permission::{permission_body, Decision, PendingRequest};
pub use server::{Server, ServerMsg};
pub use sessions::{Change, Session, SessionState, Sessions, Summary};

//! Reads the channels of a Labor Scope over USB. The window, the command line and the MCP
//! server all use this.

pub mod cli;
mod guide;
pub mod link;
pub mod mcp;
pub mod meters;
pub mod record;
pub mod settings;
pub mod timeline;
pub mod trace;
mod tui;
#[cfg(feature = "window")]
pub mod window;

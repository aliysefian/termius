//! Infrastructure intelligence, and the boundary that keeps AI away from everything else.
//!
//! "Give AI intelligence, not access." The application hands this crate **numbers about hosts** ([`rules::HostFacts`])
//! and nothing else. What may leave the computer is a [`contract::SafeContext`]: enums, rounded numbers and random
//! host references. There is no field in it that can hold a name, an address, a path or a line of output.
//!
//! * [`rules`]: deterministic findings and health scores. Works with AI switched off.
//! * [`contract`]: the only types an AI provider may receive.
//! * [`identity`]: random references for hosts, kept in memory and resolved on this computer only.
//! * [`screen`]: what a person types is checked before it may be sent.
//! * [`gateway`]: prepare, show, approve, send. The bytes shown are the bytes sent.
//! * [`providers`] and [`destination`]: request formats and where they may go.
//!
//! The crate has no tools, no command execution and no way to call back into the application: a model's answer is text.

pub mod audit;
pub mod contract;
pub mod destination;
pub mod gateway;
pub mod history;
pub mod identity;
pub mod providers;
pub mod rules;
pub mod screen;
pub mod secrets;
pub mod settings;

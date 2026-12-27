//! Verified domain decisions and state transitions for the i18n Oops backend API.

#[cfg(verus_only)]
mod verus_specs;

mod api_policy_spec;

pub mod api_policy;
pub mod react;
mod react_spec;
pub mod sql;
pub mod withdraw;
mod withdraw_spec;

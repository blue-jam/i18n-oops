//! Verified domain decisions and state transitions for the i18n Oops backend API.

#[cfg(verus_only)]
mod verus_specs;

mod api_policy_spec;

pub mod accounts;
mod accounts_spec;
pub mod api_policy;
pub mod community;
mod community_spec;
pub mod db;
pub mod images;
pub mod input;
pub mod models;
pub mod moderation;
mod moderation_spec;
pub mod posts;
mod posts_spec;
pub mod react;
mod react_spec;
pub mod sql;
mod state;
pub mod store;
pub mod translations;
mod translations_spec;
pub mod withdraw;
mod withdraw_spec;

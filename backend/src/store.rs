//! SQL for each domain. Only the operations in this crate can reach the writes.

pub(crate) mod accounts;
pub(crate) mod community;
pub(crate) mod moderation;
pub(crate) mod posts;
pub(crate) mod translations;

pub use moderation::expire_records;

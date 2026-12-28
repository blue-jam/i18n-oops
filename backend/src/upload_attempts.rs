//! Per-member upload intake, kept in memory. Image processing runs before a post is stored and is
//! shared by all members, so one member holds one upload at a time and only a few failed ones.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use i18n_oops_api::api_policy;

const WINDOW: Duration = Duration::from_secs(3600);

#[derive(Default)]
struct Member {
    uploading: bool,
    failures: Vec<Instant>,
}

#[derive(Default)]
pub struct UploadAttempts(Mutex<HashMap<String, Member>>);

pub enum Refusal {
    InProgress,
    TooManyFailures,
}

impl UploadAttempts {
    fn members(&self) -> MutexGuard<'_, HashMap<String, Member>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts one upload of the member. It counts as failed unless `succeeded` is called, so an
    /// abandoned request counts too.
    pub fn start(self: &Arc<Self>, uid: &str) -> Result<Attempt, Refusal> {
        let at = Instant::now();
        let mut members = self.members();
        members.retain(|_, member| {
            member
                .failures
                .retain(|time| at.duration_since(*time) < WINDOW);
            member.uploading || !member.failures.is_empty()
        });
        let member = members.entry(uid.to_owned()).or_default();
        if member.uploading {
            return Err(Refusal::InProgress);
        }
        if !api_policy::can_attempt_upload(member.failures.len()) {
            return Err(Refusal::TooManyFailures);
        }
        member.uploading = true;
        Ok(Attempt {
            attempts: self.clone(),
            uid: uid.to_owned(),
            failed: true,
        })
    }
}

/// Lasts as long as the upload's work, including image processing that outlives its request.
pub struct Attempt {
    attempts: Arc<UploadAttempts>,
    uid: String,
    failed: bool,
}

impl Attempt {
    pub fn succeeded(mut self) {
        self.failed = false;
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        if let Some(member) = self.attempts.members().get_mut(&self.uid) {
            member.uploading = false;
            if self.failed {
                member.failures.push(Instant::now());
            }
        }
    }
}

//! GraphQL inputs that resolvers translate into the arguments of the verified operations.

use async_graphql::{Enum, InputObject, OneofObject};
use i18n_oops_api::{community, react};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq, Enum)]
#[graphql(remote = "react::ReactionKind")]
pub enum ReactionKind {
    Like,
    Relate,
    Learn,
}

#[derive(Clone, Copy, PartialEq, Eq, Enum)]
pub enum TagCategory {
    Issue,
    Medium,
    Context,
    Region,
    Language,
}

impl TagCategory {
    pub fn key(self) -> &'static str {
        match self {
            Self::Issue => "issue",
            Self::Medium => "medium",
            Self::Context => "context",
            Self::Region => "region",
            Self::Language => "language",
        }
    }
}

#[derive(OneofObject)]
pub enum TagDecision {
    Approve(TagNames),
    Merge(Uuid),
    Reject(bool),
}

#[derive(InputObject)]
pub struct TagNames {
    name_ja: String,
    name_en: String,
}

impl From<TagDecision> for community::TagDecision {
    fn from(decision: TagDecision) -> Self {
        match decision {
            TagDecision::Approve(names) => Self::Approve(names.name_ja, names.name_en),
            TagDecision::Merge(tag) => Self::Merge(tag.as_u128()),
            TagDecision::Reject(confirmed) => Self::Reject(confirmed),
        }
    }
}

#[derive(InputObject)]
pub struct TranslationText {
    body: String,
    alts: Vec<String>,
    machine: bool,
}

impl From<TranslationText> for (String, Vec<String>, bool) {
    fn from(text: TranslationText) -> Self {
        (text.body, text.alts, text.machine)
    }
}

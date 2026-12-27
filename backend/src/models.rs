//! The rows of `i18n-oops-rows`, what verified code may read from them, and the page of posts.

use async_graphql::SimpleObject;
pub use i18n_oops_rows::*;
use vstd::prelude::*;

#[derive(SimpleObject)]
pub struct PostPage {
    #[graphql(complexity = "crate::api_policy::PAGE_LIMIT * child_complexity + 1")]
    pub items: Vec<Post>,
    pub next_cursor: Option<String>,
}

verus! {

pub uninterp spec fn profile_user_id(profile: &Profile) -> Seq<char>;

pub uninterp spec fn profile_name(profile: &Profile) -> Seq<char>;

pub uninterp spec fn post_hidden_spec(post: &Post) -> bool;

/// (並び替えの点数, 作成日時, ID)
pub uninterp spec fn post_key_spec(post: &Post) -> (i64, i128, u128);

pub uninterp spec fn post_author_spec(post: &Post) -> Option<Seq<char>>;

pub uninterp spec fn report_hidden_spec(report: &Report) -> bool;

pub uninterp spec fn report_reviewed_spec(report: &Report) -> bool;

pub uninterp spec fn inquiry_reviewed_spec(inquiry: &Inquiry) -> bool;

// TRUSTED: reads the hidden flag that the query selected.
#[verifier::external_body]
pub(crate) fn post_hidden(post: &Post) -> (hidden: bool)
    ensures
        hidden == post_hidden_spec(post),
{
    post.hidden
}

// TRUSTED: reads the sort key that the query selected.
#[verifier::external_body]
pub(crate) fn post_key(post: &Post) -> (key: (i64, i128, u128))
    ensures
        key == post_key_spec(post),
{
    (post.score, post.created_at.unix_timestamp_nanos(), post.id.as_u128())
}

// TRUSTED: reads the author's user ID that the query selected.
#[verifier::external_body]
pub(crate) fn post_author(post: &Post) -> (author: Option<&str>)
    ensures
        match author {
            Some(author) => post_author_spec(post) == Some(author@),
            None => post_author_spec(post) is None,
        },
{
    post.author.as_ref().map(|author| author.user_id.as_str())
}

// TRUSTED: reads the two flags that the query selected.
#[verifier::external_body]
pub(crate) fn report_flags(report: &Report) -> (flags: (bool, bool))
    ensures
        flags.0 == report_reviewed_spec(report),
        flags.1 == report_hidden_spec(report),
{
    (report.reviewed, report.hidden)
}

// TRUSTED: reads the reviewed flag that the query selected.
#[verifier::external_body]
pub(crate) fn inquiry_reviewed(inquiry: &Inquiry) -> (reviewed: bool)
    ensures
        reviewed == inquiry_reviewed_spec(inquiry),
{
    inquiry.reviewed
}

} // verus!

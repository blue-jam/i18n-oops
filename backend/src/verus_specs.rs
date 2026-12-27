//! The crate's one spec module, compiled only by the verifier: the specs of outside types and functions, and the spec
//! functions and lemmas several files share. Nothing here runs, and it defines no macro. Each spec here is an
//! assumption: give it a `// TRUSTED: <why>` comment directly above it. A plan reuses a spec declared here and never
//! declares one again.
use ::vstd::prelude::*;

verus! {} // verus!

verus! {

// TRUSTED: an opaque handle. Its state is described only by `react_spec::tx_view` and the assumptions
// in react_spec.rs, which assume that row locks keep the facts read there unchanged until commit and that
// dropping an uncommitted transaction discards its writes.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExReactTx(crate::react::ReactTx);

// TRUSTED: an opaque handle. Its state is described only by `withdraw_spec::world` and the assumptions
// in withdraw_spec.rs, which assume that the locks keep the facts read there unchanged until commit and
// that dropping an uncommitted transaction discards its writes.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExWithdrawWorld(crate::withdraw::WithdrawWorld);

} // verus!

verus! {

// TRUSTED: an opaque handle. Its state is described only by `db::world` and the assumptions on the functions
// that take it, which assume that row and advisory locks keep the facts read there unchanged until commit
// and that dropping an uncommitted transaction discards its writes.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExApiTx(crate::db::ApiTx);

} // verus!

verus! {

// TRUSTED: an opaque database record. Specs read it only through the uninterpreted functions in models.rs.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExProfile(i18n_oops_rows::Profile);

} // verus!

verus! {

// TRUSTED: an opaque database record. Specs read it only through the uninterpreted functions in models.rs.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExPost(i18n_oops_rows::Post);

} // verus!

verus! {

// TRUSTED: an opaque database record. Specs read it only through the uninterpreted functions in models.rs.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExReport(i18n_oops_rows::Report);

} // verus!

verus! {

// TRUSTED: an opaque database record. Specs read it only through the uninterpreted functions in models.rs.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExInquiry(i18n_oops_rows::Inquiry);

} // verus!

verus! {

// TRUSTED: an opaque database record. Specs read it only through the uninterpreted functions in models.rs.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExTag(i18n_oops_rows::Tag);

} // verus!

verus! {

// TRUSTED: an opaque database record. Specs read it only through the uninterpreted functions in models.rs.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExPendingTranslation(i18n_oops_rows::PendingTranslation);

} // verus!

verus! {

// TRUSTED: an opaque database record. Specs read it only through the uninterpreted functions in models.rs.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExTagRequest(i18n_oops_rows::TagRequest);

} // verus!

verus! {

// TRUSTED: an opaque encoded image that is only passed on to the insert.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExStoredImage(crate::images::StoredImage);

} // verus!

verus! {

// TRUSTED: an opaque value parsed from the request, passed back to the query unchanged.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExCursor(crate::posts::Cursor);

} // verus!

verus! {

// TRUSTED: the request's filters. Specs read only the author, through `posts::filter_author`.
#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExFilter<'a>(crate::posts::Filter<'a>);

} // verus!

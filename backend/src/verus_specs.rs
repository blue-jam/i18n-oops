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

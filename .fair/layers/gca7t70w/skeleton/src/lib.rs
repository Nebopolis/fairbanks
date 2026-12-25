//! The checkout that holds a folder, found as git finds it, and the job's
//! claim on its checkout, which git's writer takes as the proof that this
//! process is the checkout's one writer. The sessions reach git through
//! this crate alone.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

mod checkout;
mod claim;
mod error;

pub use checkout::Checkout;
pub use claim::{Claim, Claimed, mark_claim, take_claim};
pub use error::CheckoutError;

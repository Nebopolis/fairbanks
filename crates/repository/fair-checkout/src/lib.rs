#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

//! Finds the git checkout that holds a directory, and lets one holder at a time claim a checkout.
//!
//! [`Checkout`] answers where a directory's checkout is rooted, which repository it belongs to, and which other checkouts that repository has.
//!
//! [`take_claim`] locks a checkout and returns a [`Claim`], which holds the lock until it drops or the process ends. The claim keeps a record that names its process. [`mark_claim`] rewrites that record to say whether the holder is restarting. Other processes read it as [`Claimed`] without taking the lock.
//!
//! # Examples
//!
//! ```
//! use fair_checkout::{Claimed, take_claim};
//!
//! let dir = fair_os::Scratch::new()?;
//! let claim = take_claim(dir.path())?.expect("nobody holds a new directory");
//! assert!(take_claim(dir.path())?.is_none());
//! assert!(Claimed::held(dir.path()));
//!
//! drop(claim);
//! assert!(!Claimed::held(dir.path()));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod checkout;
mod claim;
mod error;

pub use checkout::Checkout;
pub use claim::{Claim, Claimed, mark_claim, take_claim};
pub use error::CheckoutError;

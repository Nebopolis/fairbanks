//! Small arithmetic.

mod math;

pub use math::double;

/// One more than `n`.
pub fn add_one(n: u32) -> u32 {
    n + 1
}

#[cfg(test)]
mod checks;

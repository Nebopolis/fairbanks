//! Arithmetic over alpha's.

/// Four times `n`.
pub fn quadruple(n: u32) -> u32 {
    alpha::double(alpha::double(n))
}

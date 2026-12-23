/// Twice `n`.
pub fn double(n: u32) -> u32 {
    times(n, 2)
}

fn times(n: u32, by: u32) -> u32 {
    n * by
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_multiplies() {
        assert_eq!(times(3, 2), 6);
    }
}

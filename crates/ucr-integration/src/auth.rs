//! Token comparison.

/// Whether `given` is the expected token.
///
/// The comparison takes the same time wherever the tokens differ, so that a Remote cannot find
/// the token byte by byte from the response times. The length is not hidden.
pub(crate) fn token_matches(expected: &str, given: &str) -> bool {
    let (expected, given) = (expected.as_bytes(), given.as_bytes());
    expected.len() == given.len()
        && expected
            .iter()
            .zip(given)
            .fold(0, |differences, (a, b)| differences | (a ^ b))
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_token_matches() {
        assert!(token_matches("s3cret", "s3cret"));
        assert!(token_matches("", ""));
        assert!(!token_matches("s3cret", "s3creT"));
        assert!(!token_matches("s3cret", "x3cret"));
        assert!(!token_matches("s3cret", "s3cret1"));
        assert!(!token_matches("s3cret", ""));
    }
}

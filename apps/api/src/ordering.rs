//! Reordering ordered lists: the client sends the complete list of ids.

use std::collections::HashSet;

use uuid::Uuid;

use crate::ApiError;

/// A reorder must name every current id exactly once.
///
/// # Errors
/// 422 `order_mismatch` unless `submitted` and `current` hold the same ids,
/// each once.
pub fn check_order(submitted: &[Uuid], current: &[Uuid]) -> Result<(), ApiError> {
    let wanted: HashSet<&Uuid> = current.iter().collect();
    let given: HashSet<&Uuid> = submitted.iter().collect();
    if submitted.len() == current.len() && given.len() == submitted.len() && given == wanted {
        Ok(())
    } else {
        Err(ApiError::Unprocessable("order_mismatch"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_any_permutation_and_nothing_else() {
        let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        assert!(check_order(&[c, a, b], &[a, b, c]).is_ok());
        assert!(check_order(&[], &[]).is_ok());
        assert!(check_order(&[a, b], &[a, b, c]).is_err());
        assert!(check_order(&[a, b, c, c], &[a, b, c]).is_err());
        assert!(check_order(&[a, a, b], &[a, b, c]).is_err());
        assert!(check_order(&[a, b, Uuid::new_v4()], &[a, b, c]).is_err());
    }
}

//! Bounded retry of model requests only, never tool side effects.
use std::time::Duration;

const RETRY_DELAYS_SECONDS: [u64; 11] = [2, 5, 10, 15, 20, 30, 45, 60, 60, 60, 60];
pub const MAX_MODEL_ATTEMPTS: usize = RETRY_DELAYS_SECONDS.len() + 1;

pub fn retry_delay(attempt: usize, retryable: bool) -> Option<Duration> {
    if !retryable || attempt == 0 || attempt >= MAX_MODEL_ATTEMPTS {
        return None;
    }
    Some(Duration::from_secs(RETRY_DELAYS_SECONDS[attempt - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_are_bounded_and_permanent_errors_fail_immediately() {
        let delays: Vec<_> = (1..=MAX_MODEL_ATTEMPTS)
            .filter_map(|attempt| retry_delay(attempt, true))
            .map(|delay| delay.as_secs())
            .collect();
        assert_eq!(delays, [2, 5, 10, 15, 20, 30, 45, 60, 60, 60, 60]);
        assert_eq!(delays.iter().sum::<u64>(), 367);
        for attempt in 0..=10 {
            assert_eq!(retry_delay(attempt, false), None);
        }
        assert_eq!(retry_delay(0, true), None);
        assert_eq!(retry_delay(100, true), None);
    }
}

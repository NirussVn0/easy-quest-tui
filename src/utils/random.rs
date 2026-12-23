//! Randomised utilities to make bot behaviour look human/natural
//! (mirrors `legacy-typescript/src/utils/random.ts`).

use rand::Rng;

/// Return a random integer in `[min, max]` inclusive.
pub fn rand_int(min: i64, max: i64) -> i64 {
    let mut rng = rand::thread_rng();
    rng.gen_range(min..=max)
}

/// Return a random float in `[min, max]`.
pub fn rand_float(min: f64, max: f64) -> f64 {
    let mut rng = rand::thread_rng();
    rng.gen_range(min..max)
}

/// Pick a random element from a slice.
pub fn pick<T>(items: &[T]) -> &T {
    let mut rng = rand::thread_rng();
    &items[rng.gen_range(0..items.len())]
}
/// Return a random delay in milliseconds within `[min, max]`.
pub fn delay_ms(min: i64, max: i64) -> i64 {
    rand_int(min, max)
}

/// Sleep for a given number of milliseconds (interruptible for prompt abort).
pub async fn sleep(ms: u64) {
    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
}

/// Sleep for a random duration in `[min, max]` milliseconds.
pub async fn random_sleep(min: i64, max: i64) {
    sleep(delay_ms(min, max) as u64).await;
}

/// Sleep in short slices so abort checks (which happen between slices) react
/// quickly even during long "human" pauses.
pub async fn sleep_interruptible(ms: u64, is_aborted: impl Fn() -> bool) -> bool {
    const SLICE_MS: u64 = 200;
    let mut remaining = ms;
    while remaining > 0 {
        if is_aborted() {
            return false;
        }
        let slice = remaining.min(SLICE_MS);
        sleep(slice).await;
        remaining -= slice;
    }
    !is_aborted()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rand_int_within_bounds() {
        for _ in 0..1000 {
            let v = rand_int(4, 9);
            assert!((4..=9).contains(&v));
        }
    }
    #[test]
    fn pick_returns_member() {
        let items = ["a", "b", "c"];
        for _ in 0..100 {
            assert!(items.contains(pick(&items)));
        }
    }

    #[tokio::test]
    async fn sleep_interruptible_respects_abort() {
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let f = flag.clone();
        assert!(
            !sleep_interruptible(100_000, move || f.load(std::sync::atomic::Ordering::Relaxed))
                .await
        );
        assert!(sleep_interruptible(10, || false).await);
    }
}

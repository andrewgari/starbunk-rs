//! Per-event lock: role-button clicks and the draw serialize on it.

use std::sync::Arc;
use tokio::sync::{Mutex, OwnedMutexGuard};

#[derive(Debug, Clone, Default)]
pub struct EventLock(Arc<Mutex<()>>);

impl EventLock {
    pub async fn acquire(&self) -> OwnedMutexGuard<()> {
        self.0.clone().lock_owned().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// A Leave click arriving mid-draw must wait for the draw to finish and then
    /// see the assigned state, never interleave with it.
    #[tokio::test]
    async fn leave_waits_for_assign_and_sees_assigned_state() {
        let lock = EventLock::default();
        let assigned = Arc::new(AtomicBool::new(false));

        let (l, a) = (lock.clone(), assigned.clone());
        let assign = tokio::spawn(async move {
            let _g = l.acquire().await;
            tokio::time::sleep(Duration::from_millis(50)).await;
            a.store(true, Ordering::SeqCst);
        });
        tokio::time::sleep(Duration::from_millis(10)).await;

        let (l, a) = (lock.clone(), assigned.clone());
        let leave = tokio::spawn(async move {
            let _g = l.acquire().await;
            a.load(Ordering::SeqCst)
        });

        assign.await.unwrap();
        assert!(leave.await.unwrap(), "leave must observe the finished draw");
    }
}

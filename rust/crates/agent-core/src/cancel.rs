use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

#[derive(Default)]
struct CancelState {
    cancelled: AtomicBool,
    wakers: Mutex<Vec<Waker>>,
}

/// 原子取消标志：既可在循环迭代边界与工具执行边界检查，
/// 也可通过 [`cancelled`](Self::cancelled) 在异步等待处通过 `tokio::select!` 立即打断。
///
/// `child()` 创建的子令牌会跟随父令牌取消，也可单独取消（用于单个工具超时/取消）。
#[derive(Clone)]
pub struct CancelToken {
    state: Arc<CancelState>,
    parent: Option<Box<CancelToken>>,
}

impl Default for CancelToken {
    fn default() -> Self {
        Self {
            state: Arc::new(CancelState::default()),
            parent: None,
        }
    }
}

impl fmt::Debug for CancelToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CancelToken")
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    /// 创建子令牌：父令牌取消时子令牌视为已取消；子令牌自身也可被独立取消。
    pub fn child(&self) -> Self {
        Self {
            state: Arc::new(CancelState::default()),
            parent: Some(Box::new(self.clone())),
        }
    }

    pub fn cancel(&self) {
        self.state.cancelled.store(true, Ordering::SeqCst);
        let mut wakers = self
            .state
            .wakers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for waker in wakers.drain(..) {
            waker.wake();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.state.cancelled.load(Ordering::SeqCst)
            || self
                .parent
                .as_deref()
                .is_some_and(CancelToken::is_cancelled)
    }

    /// 等待取消信号：未取消时挂起，`cancel()` 调用后立即就绪。
    pub fn cancelled(&self) -> CancelledFuture<'_> {
        CancelledFuture {
            state: &self.state,
        }
    }
}

/// [`CancelToken::cancelled`] 返回的 future，可安全地反复 poll。
pub struct CancelledFuture<'a> {
    state: &'a CancelState,
}

impl Future for CancelledFuture<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.state.cancelled.load(Ordering::SeqCst) {
            return Poll::Ready(());
        }
        {
            let mut wakers = self
                .state
                .wakers
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            // 拿到锁后再检查一次，避免与 cancel() 的置位竞争而丢失唤醒。
            if self.state.cancelled.load(Ordering::SeqCst) {
                return Poll::Ready(());
            }
            // 同一 future 可能被多次 poll（例如被 select! 反复驱动），去重避免无限增长。
            let waker = cx.waker();
            if !wakers.iter().any(|existing| existing.will_wake(waker)) {
                wakers.push(waker.clone());
            }
        }
        if self.state.cancelled.load(Ordering::SeqCst) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_future_becomes_ready_after_cancel() {
        let token = CancelToken::new();
        let mut future = Box::pin(token.cancelled());
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        assert!(future.as_mut().poll(&mut context).is_pending());
        token.cancel();
        assert!(token.is_cancelled());
        assert!(future.as_mut().poll(&mut context).is_ready());
    }

    #[test]
    fn child_follows_parent_and_can_cancel_independently() {
        let parent = CancelToken::new();
        let child = parent.child();
        let other = parent.child();
        assert!(!child.is_cancelled());
        child.cancel();
        assert!(child.is_cancelled());
        assert!(!other.is_cancelled());
        parent.cancel();
        assert!(other.is_cancelled());
    }
}

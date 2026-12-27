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
        let pending = std::mem::take(&mut *wakers);
        drop(wakers);
        for waker in pending {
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
        CancelledFuture { token: self }
    }
}

/// [`CancelToken::cancelled`] 返回的 future，可安全地反复 poll。
pub struct CancelledFuture<'a> {
    token: &'a CancelToken,
}

impl Future for CancelledFuture<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut current = Some(self.token);
        while let Some(token) = current {
            let mut wakers = token.state.wakers.lock().unwrap_or_else(|e| e.into_inner());
            if token.state.cancelled.load(Ordering::SeqCst) {
                return Poll::Ready(());
            }
            let waker = cx.waker();
            if !wakers.iter().any(|existing| existing.will_wake(waker)) {
                wakers.push(waker.clone());
            }
            current = token.parent.as_deref();
        }
        Poll::Pending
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
        let mut context = Context::from_waker(Waker::noop());
        assert!(
            Pin::new(&mut other.cancelled())
                .poll(&mut context)
                .is_ready()
        );
    }
}

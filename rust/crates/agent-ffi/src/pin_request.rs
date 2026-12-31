use crate::{CompactionReason, FfiSessionListener};
use agent_core::CancelToken;
use agent_protocol::{Message, Role};
use std::sync::{Arc, mpsc};
use std::time::Duration;

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPinChoice {
    pub id: i64,
    pub assistant: bool,
    pub text: String,
    pub pinned: bool,
}

/// 每次询问独立分配，过期的回复无法唤醒下一次压缩。
#[derive(uniffi::Object)]
pub struct FfiPinDecision {
    sender: mpsc::Sender<Option<Vec<i64>>>,
}

#[uniffi::export]
impl FfiPinDecision {
    pub fn submit(&self, selected: Option<Vec<i64>>) {
        let _ = self.sender.send(selected);
    }
}

/// 只在会话的 spawn_blocking 工作线程等待，Android 回调立即返回。
pub(super) fn select(
    listener: &dyn FfiSessionListener,
    reason: CompactionReason,
    choices: &[(usize, &Message)],
    cancel: &CancelToken,
) -> Option<Vec<usize>> {
    let (sender, receiver) = mpsc::channel();
    let items = choices
        .iter()
        .map(|(id, m)| FfiPinChoice {
            id: *id as i64,
            assistant: m.role == Role::Assistant,
            text: m.content.clone(),
            pinned: m.context.is_pinned(),
        })
        .collect();
    listener.on_pin_request(
        reason == CompactionReason::Manual,
        items,
        Arc::new(FfiPinDecision { sender }),
    );
    wait_for_selection(receiver, cancel)
}

fn wait_for_selection(
    receiver: mpsc::Receiver<Option<Vec<i64>>>,
    cancel: &CancelToken,
) -> Option<Vec<usize>> {
    while !cancel.is_cancelled() {
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(selected) => {
                return selected.map(|ids| {
                    ids.into_iter()
                        .filter_map(|id| usize::try_from(id).ok())
                        .collect()
                });
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_unblocks_pending_decision_and_late_reply_is_isolated() {
        let cancel = CancelToken::new();
        let worker = cancel.clone();
        let (sender, receiver) = mpsc::channel();
        let stale = FfiPinDecision { sender };
        let waiting = std::thread::spawn(move || wait_for_selection(receiver, &worker));
        cancel.cancel();
        assert_eq!(waiting.join().unwrap(), None);
        let (sender, receiver) = mpsc::channel();
        stale.submit(Some(vec![99]));
        FfiPinDecision { sender }.submit(Some(vec![1, 3]));
        assert_eq!(
            wait_for_selection(receiver, &CancelToken::new()),
            Some(vec![1, 3])
        );
    }
}

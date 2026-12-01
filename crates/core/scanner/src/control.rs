//! 扫描任务控制：取消 + 暂停/继续（Claude.md §2 F02「扫描状态」）。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// 克隆廉价：多份句柄共享同一控制状态（UI 侧控制，扫描线程侧检查）。
#[derive(Clone, Default)]
pub struct ScanControl {
    cancel: Arc<AtomicBool>,
    /// `true` = 暂停中。取消时必须 notify，让等待方立即退出。
    paused: Arc<(Mutex<bool>, Condvar)>,
}

impl ScanControl {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        // 唤醒可能正在 wait_if_paused 的扫描线程。
        let (lock, cv) = &*self.paused;
        let _g = lock.lock();
        cv.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// 请求暂停（已取消则忽略）。
    pub fn pause(&self) {
        if self.is_cancelled() {
            return;
        }
        let (lock, _cv) = &*self.paused;
        *lock.lock().unwrap() = true;
    }

    /// 继续。
    pub fn resume(&self) {
        let (lock, cv) = &*self.paused;
        *lock.lock().unwrap() = false;
        cv.notify_all();
    }

    pub fn is_paused(&self) -> bool {
        let (lock, _cv) = &*self.paused;
        *lock.lock().unwrap()
    }

    /// 扫描循环每处理一个条目调用一次。
    /// 返回 `false` 表示应立刻终止（已取消）；暂停时在此阻塞直到继续或取消。
    pub fn wait_if_paused(&self) -> bool {
        if self.is_cancelled() {
            return false;
        }
        let (lock, cv) = &*self.paused;
        let mut g = lock.lock().unwrap();
        while *g {
            if self.is_cancelled() {
                return false;
            }
            g = cv.wait(g).unwrap();
        }
        !self.is_cancelled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn cancel_releases_paused_wait() {
        let control = ScanControl::new();
        control.pause();
        let c = control.clone();
        let waiter = std::thread::spawn(move || c.wait_if_paused());
        std::thread::sleep(Duration::from_millis(50));
        control.cancel();
        assert!(!waiter.join().unwrap(), "cancel 应唤醒暂停等待并返回 false");
    }

    #[test]
    fn wait_blocks_until_resume() {
        let control = ScanControl::new();
        control.pause();
        let (tx, rx) = mpsc::channel();
        let c = control.clone();
        std::thread::spawn(move || {
            let ok = c.wait_if_paused();
            tx.send(ok).unwrap();
        });
        assert!(
            rx.recv_timeout(Duration::from_millis(50)).is_err(),
            "paused wait must block"
        );
        control.resume();
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)), Ok(true));
    }

    #[test]
    fn pause_ignored_after_cancel() {
        let control = ScanControl::new();
        control.cancel();
        control.pause();
        assert!(!control.is_paused());
    }
}

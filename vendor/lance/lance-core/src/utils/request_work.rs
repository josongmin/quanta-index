// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: Copyright The Lance Authors

//! Request-local custody for work that can outlive its result future.

use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use tokio::{sync::Notify, task::JoinHandle};

#[derive(Debug)]
struct Inner {
    active: AtomicUsize,
    stopped: AtomicBool,
    idle: Notify,
}

/// Retain this handle while the owning request waits for its work to settle.
#[derive(Debug)]
pub struct RequestWorkScope(Arc<Inner>);

/// A live parent can register children. A drained scope cannot create new work.
#[derive(Debug)]
pub struct RequestWork(Arc<Inner>);

tokio::task_local! {
    static CURRENT: RequestWork;
}

impl RequestWorkScope {
    /// Create the scope and its sole root registration.
    pub fn new() -> (Self, RequestWork) {
        let inner = Arc::new(Inner {
            active: AtomicUsize::new(1),
            stopped: AtomicBool::new(false),
            idle: Notify::new(),
        });
        (Self(inner.clone()), RequestWork(inner))
    }

    /// Signal cooperative stop. Running operations retain their registrations.
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::Release);
    }

    /// Wait after relinquishing the root and all caller-owned registrations.
    pub async fn wait_idle(&self) {
        loop {
            let idle = self.0.idle.notified();
            tokio::pin!(idle);
            let _ = idle.as_mut().enable();
            if self.0.active.load(Ordering::Acquire) == 0 {
                return;
            }
            idle.await;
        }
    }
}

impl RequestWork {
    /// Register before spawning or submitting the owned work.
    pub fn current_child() -> Option<Self> {
        CURRENT.try_with(Self::clone).ok()
    }

    pub fn is_stopped(&self) -> bool {
        self.0.stopped.load(Ordering::Acquire)
    }

    pub async fn enter<F: Future>(self, work: F) -> F::Output {
        CURRENT.scope(self, work).await
    }

    pub fn enter_blocking<R>(self, work: impl FnOnce() -> R) -> R {
        CURRENT.sync_scope(self, work)
    }

    pub fn reenter<R>(&self, work: impl FnOnce() -> R) -> R {
        self.clone().enter_blocking(work)
    }
}

impl Clone for RequestWork {
    fn clone(&self) -> Self {
        // This live registration keeps the count nonzero through child registration.
        let added = self
            .0
            .active
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |active| active.checked_add(1));
        assert!(added.is_ok(), "request work registration overflow");
        Self(self.0.clone())
    }
}

impl Drop for RequestWork {
    fn drop(&mut self) {
        if self.0.active.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.idle.notify_waiters();
        }
    }
}

/// Refuse new bounded work after the request has asked its children to stop.
pub fn ensure_running() -> crate::Result<()> {
    if CURRENT.try_with(RequestWork::is_stopped).unwrap_or(false) {
        return Err(crate::Error::execution("Lance request work stopped"));
    }
    Ok(())
}

/// Signal stop from a consumer which is already running inside the scope.
pub fn stop_current() {
    let _ = CURRENT.try_with(|work| work.0.stopped.store(true, Ordering::Release));
}

/// Preserve the current registration across Tokio's task-local boundary.
pub fn spawn_work<F>(work: F) -> JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let child = RequestWork::current_child();
    tokio::spawn(async move {
        match child {
            Some(child) => child.enter(work).await,
            None => work.await,
        }
    })
}

pub fn spawn_blocking_work<F, R>(work: F) -> JoinHandle<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    tokio::task::spawn_blocking(inherit_blocking(work))
}

/// Capture the registration before enqueueing on a distinct blocking runtime.
pub fn inherit_blocking<F, R>(work: F) -> impl FnOnce() -> R
where
    F: FnOnce() -> R,
{
    let child = RequestWork::current_child();
    move || match child {
        Some(child) => child.enter_blocking(work),
        None => work(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::Poll;
    use tokio::sync::oneshot;

    #[tokio::test]
    async fn detached_blocking_child_keeps_scope_live_after_root_and_async_parent() {
        let (scope, root) = RequestWorkScope::new();
        let (entered, started) = oneshot::channel();
        let (release, parked) = oneshot::channel();
        root.enter(async move {
            spawn_work(async move {
                spawn_blocking_work(move || {
                    entered.send(()).unwrap();
                    parked.blocking_recv().unwrap();
                });
            })
            .await
            .unwrap();
        })
        .await;
        started.await.unwrap();
        scope.stop();
        let idle = scope.wait_idle();
        tokio::pin!(idle);
        assert_eq!(futures::poll!(idle.as_mut()), Poll::Pending);
        release.send(()).unwrap();
        idle.await;
    }
}

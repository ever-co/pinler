// SPDX-License-Identifier: Apache-2.0
//! Gates that hold an answer until a test opens them, so a test sees the work while it waits for the model.

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

/// The gates of one fake. An opened gate stays open.
#[derive(Debug, Default)]
pub(crate) struct Gates(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    open: BTreeSet<String>,
    held: Vec<(String, Waker)>,
}

impl Gates {
    /// Waits until the gate of this name is open.
    pub(crate) fn pass<'a>(&'a self, name: &'a str) -> impl Future<Output = ()> + Send + 'a {
        Passing { gates: self, name }
    }

    /// Opens a gate and lets every call it holds go on.
    pub(crate) fn open(&self, name: &str) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.open.insert(name.to_owned());
        let held = std::mem::take(&mut state.held);
        let (waking, staying): (Vec<_>, Vec<_>) =
            held.into_iter().partition(|(gate, _)| gate == name);
        state.held = staying;
        drop(state);
        for (_, waker) in waking {
            waker.wake();
        }
    }

    /// Whether a call waits at the gate of this name.
    pub(crate) fn holds(&self, name: &str) -> bool {
        let state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.held.iter().any(|(gate, _)| gate == name)
    }
}

struct Passing<'a> {
    gates: &'a Gates,
    name: &'a str,
}

impl Future for Passing<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        let mut state = self.gates.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.open.contains(self.name) {
            return Poll::Ready(());
        }
        let waker = context.waker();
        let known = state
            .held
            .iter()
            .any(|(gate, held)| gate == self.name && held.will_wake(waker));
        if !known {
            state.held.push((self.name.to_owned(), waker.clone()));
        }
        Poll::Pending
    }
}

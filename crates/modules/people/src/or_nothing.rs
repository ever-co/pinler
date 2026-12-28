// SPDX-License-Identifier: Apache-2.0
//! What somebody says about something that can also be nothing. A member that is left out says nothing at all.

/// This, or that there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OrNothing<T> {
    Nothing,
    This(T),
}

impl<T> OrNothing<T> {
    pub(crate) const fn this(&self) -> Option<&T> {
        match self {
            Self::Nothing => None,
            Self::This(this) => Some(this),
        }
    }

    pub(crate) const fn this_mut(&mut self) -> Option<&mut T> {
        match self {
            Self::Nothing => None,
            Self::This(this) => Some(this),
        }
    }

    pub(crate) fn map<U>(self, change: impl FnOnce(T) -> U) -> OrNothing<U> {
        match self {
            Self::Nothing => OrNothing::Nothing,
            Self::This(this) => OrNothing::This(change(this)),
        }
    }
}

impl<T> From<Option<T>> for OrNothing<T> {
    fn from(this: Option<T>) -> Self {
        this.map_or(Self::Nothing, Self::This)
    }
}

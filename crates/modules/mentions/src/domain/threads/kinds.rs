// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values of a thread, each as its word.

use crate::domain::words::word_list;

word_list! {
    /// Where a thread stands. sent: we wrote last. replied: they wrote last. needs-you: their reply asks for something only
    /// the person decides. live: the placement page carries the mention. removed: it did and no longer does.
    #[schema(as = OutreachThreadState)]
    pub(crate) enum ThreadState {
        /// We wrote last and wait.
        Sent = "sent",
        /// They wrote last.
        Replied = "replied",
        /// Their reply asks for something only the person decides.
        NeedsYou = "needs-you",
        /// They will name the product.
        Agreed = "agreed",
        /// The page names the product.
        Live = "live",
        /// The page named the product and no longer does.
        Removed = "removed",
        /// They said no.
        Declined = "declined",
        /// Nobody answered.
        NoAnswer = "no-answer",
        /// The reply named another address, which got a pitch of its own.
        Redirected = "redirected",
    }
}

impl ThreadState {
    /// Whether a person can set the state by hand. A thread is redirected only with the address its reply gave, which
    /// opens the pitch to that address.
    pub(crate) fn is_settable(self) -> bool {
        self != Self::Redirected
    }
}

word_list! {
    /// What a message is in its thread.
    pub(crate) enum PitchPurpose {
        /// The first message.
        Pitch = "pitch",
        /// Another try while nobody answered.
        FollowUp = "follow-up",
        /// An answer to a reply.
        Answer = "answer",
    }
}

word_list! {
    /// Who put a reply into its thread.
    #[schema(as = OutreachReplyOrigin)]
    pub(crate) enum ReplyOrigin {
        /// A person.
        Person = "person",
        /// An agent of the person.
        Agent = "agent",
    }
}

word_list! {
    /// What a reply asks for that only the person decides.
    #[schema(as = OutreachRequestKind)]
    pub(crate) enum RequestKind {
        /// Money.
        Price = "price",
        /// A sponsored or paid place.
        PaidPlacement = "paid-placement",
        /// A link in return.
        LinkExchange = "link-exchange",
        /// A guest post.
        GuestPost = "guest-post",
    }
}

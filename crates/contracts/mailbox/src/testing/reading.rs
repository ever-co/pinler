// SPDX-License-Identifier: Apache-2.0
//! Page after page through a folder, and a few mails of it.

use ever_pinler_core::contract::Failure;
use ever_pinler_mail_api::MessageId;

use time::Duration;

use super::bench::Written;
use super::run::Run;
use crate::failure::codes;
use crate::{FolderRole, Head, HeadsAsk, MailKey, ReadMail, StartAt};

fn numbers<'a>(mails: impl IntoIterator<Item = &'a Written>) -> Vec<Option<MessageId>> {
    mails.into_iter().map(|mail| mail.number.clone()).collect()
}

/// The number of a mail that was read. Nothing, when it is gone. Every mail of these cases has one.
fn number_read(read: &ReadMail) -> Option<&MessageId> {
    match read {
        ReadMail::Mail(mail) => Some(mail.head.number.as_ref().expect("its number")),
        ReadMail::MailGone => None,
    }
}

fn numbers_of(heads: &[Head]) -> Vec<Option<MessageId>> {
    heads.iter().map(|head| head.number.clone()).collect()
}

pub(super) async fn the_first_read_starts_at_its_time(run: &Run<'_>) {
    run.arrived();
    let at_its_time = run.arrived();
    let after = run.arrived();
    let start = StartAt::Time { at: at_its_time.at };
    let (heads, _) = run.all_from(start).await;
    let expected = numbers([&at_its_time, &after]);
    assert_eq!(numbers_of(&heads), expected, "{:?}: from then on", run.form);
    let times: Vec<_> = heads.iter().map(|head| head.at).collect();
    assert_eq!(times, [at_its_time.at, after.at], "{:?}: times", run.form);
}

pub(super) async fn no_mail_comes_twice_and_none_is_lost(run: &Run<'_>) {
    let form = run.form;
    let mails = run.some_arrived(5);
    let first = run.ask(StartAt::Time { at: mails[0].at });
    let page = run.heads(&first).await.expect("a page");
    assert_eq!(page.heads.len(), usize::from(first.limit), "{form:?}: full");
    assert!(page.more, "{form:?}: five mails need more pages");
    let rest = StartAt::Place(page.place);
    let (heads, end) = run.all_from(rest.clone()).await;
    let shown = [page.heads, heads.clone()].concat();
    assert_eq!(numbers_of(&shown), numbers(&mails), "{form:?}: each once");
    let (again, _) = run.all_from(rest).await;
    assert_eq!(again, heads, "{form:?}: a place gives the same once more");
    let (nothing, _) = run.all_from(end).await;
    assert_eq!(nothing, [] as [Head; 0], "{form:?}: the end is the end");
}

/// A place that counts the mails before it would leave one out when somebody removes one of those. One that looks for the
/// last mail it listed is lost when exactly that one is removed.
pub(super) async fn what_is_removed_takes_no_other_along(run: &Run<'_>) {
    let form = run.form;
    let mails = run.some_arrived(5);
    let ask = run.ask(StartAt::Time { at: mails[0].at });
    let page = run.heads(&ask).await.expect("a page");
    let listed = page.heads.len();
    run.removed(&mails[listed - 1]);
    run.removed(&mails[3]);
    let (rest, _) = run.all_from(StartAt::Place(page.place)).await;
    let is_there = |mail: &&Written| mail.number != mails[3].number;
    let expected = numbers(mails[listed..].iter().filter(is_there));
    assert_eq!(numbers_of(&rest), expected, "{form:?}: every other one");
}

/// A place that is a time would leave out the second of two mails that arrived in the same second.
pub(super) async fn mails_of_one_second_both_come(run: &Run<'_>) {
    let form = run.form;
    let page = usize::from(run.ask(StartAt::Time { at: run.mail().at }).limit);
    let mut mails = run.some_arrived(page);
    let last_of_the_page = mails[page - 1].at;
    let same_second = Written {
        at: last_of_the_page,
        ..run.mail()
    };
    run.put(FolderRole::Inbox, &same_second);
    mails.extend([same_second, run.arrived()]);
    let (heads, _) = run.all_from(StartAt::Time { at: mails[0].at }).await;
    assert_eq!(numbers_of(&heads), numbers(&mails), "{form:?}: both");
    let start = StartAt::Time {
        at: last_of_the_page,
    };
    let (heads, _) = run.all_from(start).await;
    let expected = numbers(&mails[page - 1..]);
    let told = "whoever starts again at that second gets both";
    assert_eq!(numbers_of(&heads), expected, "{form:?}: {told}");
}

/// Also a mail that is older than those before it, as when somebody moves one back from another folder.
pub(super) async fn what_arrives_comes_after(run: &Run<'_>) {
    let form = run.form;
    let mut mails = run.some_arrived(3);
    let begins = mails[0].at;
    let ask = run.ask(StartAt::Time { at: begins });
    let page = run.heads(&ask).await.expect("a page");
    let moves_in = |hours| {
        let older = Written {
            at: begins - Duration::hours(hours),
            ..run.mail()
        };
        run.put(FolderRole::Inbox, &older);
        older
    };
    mails.extend([run.arrived(), moves_in(30)]);
    let (rest, end) = run.all_from(StartAt::Place(page.place)).await;
    let shown = [page.heads, rest].concat();
    let expected = numbers(&mails);
    assert_eq!(numbers_of(&shown), expected, "{form:?}: with the new");
    let after_the_end = [moves_in(60), run.arrived()];
    let (heads, _) = run.all_from(end).await;
    let expected = numbers(&after_the_end);
    assert_eq!(numbers_of(&heads), expected, "{form:?}: after the end");
}

/// A mail is listed and read in the folder it lies in, and listed in no other one.
pub(super) async fn each_folder_has_its_own_mails(run: &Run<'_>) {
    for folder in run.can.folders.clone() {
        let mail = run.mail();
        run.put(folder, &mail);
        for asked in run.can.folders.clone() {
            let ask = HeadsAsk {
                folder: asked,
                ..run.ask(StartAt::Time { at: mail.at })
            };
            let (heads, _) = run.all_of(ask).await;
            let is_there = numbers_of(&heads) == numbers([&mail]);
            let told = format!("{:?}: {asked:?} after {folder:?}", run.form);
            assert_eq!(is_there, asked == folder, "{told}");
            let keys: Vec<MailKey> = heads.into_iter().map(|head| head.key).collect();
            let read = run.read_in(asked, &keys).await.expect("the mails");
            let read: Vec<_> = read.iter().filter_map(number_read).collect();
            let number = mail.number.as_ref().expect("a number");
            assert_eq!(read.contains(&number), is_there, "{told}: read");
        }
    }
}

pub(super) async fn a_lost_place_is_said(run: &Run<'_>) {
    let form = run.form;
    let mail = run.arrived();
    let (_, end) = run.all_from(StartAt::Time { at: mail.at }).await;
    if !run.bench.lose_places() {
        let is_kept = run.can.keeps_place_days.is_none();
        assert!(is_kept, "{form:?}: it says that a place ends");
        return;
    }
    let error = run.heads(&run.ask(end)).await.expect_err("no such place");
    assert_eq!(error.code, codes::CURSOR_LOST, "{form:?}");
    assert_eq!(error.kind, Failure::Permanent, "{form:?}");
    let (heads, _) = run.all_from(StartAt::Time { at: mail.at }).await;
    let expected = numbers([&mail]);
    assert_eq!(
        numbers_of(&heads),
        expected,
        "{form:?}: from the time again"
    );
}

/// A server that numbers its mails anew gives an old number to another mail. Who read with it would put the mail of a stranger
/// into a conversation.
pub(super) async fn an_old_key_never_gives_another_mail(run: &Run<'_>) {
    let form = run.form;
    let mails = run.some_arrived(4);
    let ask = run.ask(StartAt::Time { at: mails[0].at });
    let first = run.heads(&ask).await.expect("a page");
    let halfway = StartAt::Place(first.place);
    let (rest, _) = run.all_from(halfway.clone()).await;
    let heads = [first.heads, rest].concat();
    run.removed(&mails[0]);
    if !run.bench.lose_places() {
        return;
    }
    let error = run.heads(&run.ask(halfway)).await.expect_err("no place");
    assert_eq!(error.code, codes::CURSOR_LOST, "{form:?}: halfway too");
    let keys: Vec<MailKey> = heads[1..].iter().map(|head| head.key.clone()).collect();
    let read = run.read(&keys).await.expect("an answer for each");
    assert_eq!(read.len(), keys.len(), "{form:?}: an answer for each");
    for (mail, read) in mails[1..].iter().zip(&read) {
        let found = number_read(read);
        let is_it = found.is_none_or(|number| Some(number) == mail.number.as_ref());
        assert!(is_it, "{form:?}: an old key gives its own mail or none");
    }
}

pub(super) async fn the_mails_come_in_the_order_asked(run: &Run<'_>) {
    let form = run.form;
    let mails = run.some_arrived(3);
    let (heads, _) = run.all_from(StartAt::Time { at: mails[0].at }).await;
    run.removed(&mails[1]);
    let turned: Vec<MailKey> = heads.iter().rev().map(|head| head.key.clone()).collect();
    let read = run.read(&turned).await.expect("the mails");
    let found: Vec<_> = read.iter().map(number_read).collect();
    let expected = [mails[2].number.as_ref(), None, mails[0].number.as_ref()];
    assert_eq!(found, expected, "{form:?}: the one that is gone says so");
    let nothing = run.read(&[]).await.expect("nothing");
    assert_eq!(nothing, [] as [ReadMail; 0], "{form:?}: nothing asked");
}

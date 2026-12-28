// SPDX-License-Identifier: Apache-2.0
//! What every mailbox holds to, in both forms.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_mailbox() {
//!     conformance::mailbox(&RecordedBench::new()).await;
//! }
//! ```

use std::sync::Mutex;

use ever_pinler_core::capability::Capability;
use ever_pinler_core::contract::{Contract, Failure, Nothing};
use ever_pinler_plugin_api::testing::forms::both_forms;

use super::bench::Bench;
use super::run::{Run, call};
use super::{reading, words};
use crate::failure::codes;
use crate::fake::Trouble;
use crate::{FolderRole, HeadsAsk, Mailbox, StartAt, description_problems};

/// A rule of the suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Case {
    /// Its description does not contradict itself.
    Describes,
    /// Its manifest names the seam and marks the login as secret.
    Declares,
    /// It opens every folder it describes.
    OpensFolders,
    /// It says by a code what stops it, and whether to try again, to wait or to ask a person.
    SaysWhatStopsIt,
    /// The first page begins at the time that was asked for.
    BeginsAtATime,
    /// Page after page, every mail comes once.
    GoesOnAtAPlace,
    /// A mail that somebody removes between two pages takes no other one along.
    KeepsItsPlace,
    /// Two mails of one second both come, also with the end of a page between them.
    TellsMailsOfOneSecondApart,
    /// What arrives between two pages comes after what was there, also when it is older.
    ShowsWhatArrives,
    /// A mail is listed and read in the folder it lies in, and in no other one.
    TellsFoldersApart,
    /// A place that is lost is said, and never quietly started over.
    SaysThatAPlaceIsLost,
    /// The key of a mail never gives another mail, also after the server numbered its mails anew.
    KnowsEachMail,
    /// The mails come in the order asked, and one that is gone says so.
    ReadsInOrder,
    /// It says which mails a mail answers, wherever the mail names them.
    SaysWhatAMailAnswers,
    /// It says who wrote a mail and who got it.
    SaysWhoWrote,
    /// It names as many answered mails and recipients as it may.
    NamesAsManyAsItMay,
    /// It tells each kind of automatic mail by its marks.
    TellsAutomaticMails,
    /// A delivery report comes without the mail it is about.
    KeepsAReportPrivate,
    /// Only a line of the receiving server about the domain of the sender proves one.
    ProvesNoStranger,
    /// Every script arrives, as text, as HTML and as both.
    ReadsEveryScript,
    /// Attachments are named and not read.
    NamesAttachments,
    /// What is too long is cut, and it says so.
    CutsWhatIsTooLong,
    /// A folder that is gone is said.
    SaysThatAFolderIsGone,
    /// Nothing changes in the mailbox. Every other rule looks after each call too, and this one asks whether the bench shows a
    /// mark.
    ChangesNothing,
}

impl Case {
    /// Every rule, in the order the suite asks for them.
    pub const ALL: [Self; 24] = [
        Self::Describes,
        Self::Declares,
        Self::OpensFolders,
        Self::ChangesNothing,
        Self::SaysWhatStopsIt,
        Self::BeginsAtATime,
        Self::GoesOnAtAPlace,
        Self::KeepsItsPlace,
        Self::TellsMailsOfOneSecondApart,
        Self::ShowsWhatArrives,
        Self::TellsFoldersApart,
        Self::SaysThatAPlaceIsLost,
        Self::KnowsEachMail,
        Self::ReadsInOrder,
        Self::SaysWhatAMailAnswers,
        Self::SaysWhoWrote,
        Self::NamesAsManyAsItMay,
        Self::TellsAutomaticMails,
        Self::KeepsAReportPrivate,
        Self::ProvesNoStranger,
        Self::ReadsEveryScript,
        Self::NamesAttachments,
        Self::CutsWhatIsTooLong,
        Self::SaysThatAFolderIsGone,
    ];

    async fn hold(self, run: &Run<'_>) {
        match self {
            Self::Describes => it_describes_itself(run),
            Self::Declares => it_declares_what_it_needs(run),
            Self::OpensFolders => it_opens_every_folder(run).await,
            Self::ChangesNothing => nothing_is_marked_as_read(run).await,
            Self::SaysWhatStopsIt => it_says_what_stops_it(run).await,
            Self::BeginsAtATime => reading::the_first_read_starts_at_its_time(run).await,
            Self::GoesOnAtAPlace => reading::no_mail_comes_twice_and_none_is_lost(run).await,
            Self::KeepsItsPlace => reading::what_is_removed_takes_no_other_along(run).await,
            Self::TellsMailsOfOneSecondApart => reading::mails_of_one_second_both_come(run).await,
            Self::ShowsWhatArrives => reading::what_arrives_comes_after(run).await,
            Self::TellsFoldersApart => reading::each_folder_has_its_own_mails(run).await,
            Self::SaysThatAPlaceIsLost => reading::a_lost_place_is_said(run).await,
            Self::KnowsEachMail => reading::an_old_key_never_gives_another_mail(run).await,
            Self::ReadsInOrder => reading::the_mails_come_in_the_order_asked(run).await,
            Self::SaysWhatAMailAnswers => words::it_says_what_a_mail_answers(run).await,
            Self::SaysWhoWrote => words::it_says_who_wrote_and_who_got_it(run).await,
            Self::NamesAsManyAsItMay => words::it_names_as_many_as_it_may(run).await,
            Self::TellsAutomaticMails => words::each_kind_of_automatic_mail_is_told(run).await,
            Self::KeepsAReportPrivate => words::a_report_comes_without_its_mail(run).await,
            Self::ProvesNoStranger => words::only_the_receiving_server_proves_a_sender(run).await,
            Self::ReadsEveryScript => words::every_script_and_every_form_arrives(run).await,
            Self::NamesAttachments => words::attachments_are_named_and_not_read(run).await,
            Self::CutsWhatIsTooLong => words::what_is_too_long_is_cut(run).await,
            Self::SaysThatAFolderIsGone => a_folder_that_is_gone_stops_it(run).await,
        }
    }
}

/// Runs the whole suite against one mailbox, in both forms.
pub async fn mailbox(bench: &dyn Bench) {
    hold_to(bench, &Case::ALL).await;
}

/// Runs some rules only. A test of a bench asks with it whether each rule can fail.
pub async fn hold_to(bench: &dyn Bench, cases: &[Case]) {
    let minutes = Mutex::new(0);
    for (form, mailbox) in both_forms::<dyn Mailbox>(bench.mailbox()) {
        let description = mailbox.describe(&call(), Nothing {}).await;
        let run = Run {
            bench,
            can: description.expect("a description"),
            form,
            mailbox,
            minutes: &minutes,
        };
        for case in cases {
            case.hold(&run).await;
        }
    }
}

fn it_describes_itself(run: &Run<'_>) {
    let problems = description_problems(&run.can);
    assert!(
        problems.is_empty(),
        "{:?}: the description contradicts itself: {problems:?}",
        run.form
    );
}

/// A plugin may fill the seam for a mail service too, because both are one account.
fn it_declares_what_it_needs(run: &Run<'_>) {
    let manifest = run.bench.manifest();
    let mine = <dyn Mailbox as Contract>::CONTRACT.to_string();
    let provides = manifest.provides.iter();
    let filled: Vec<String> = provides.map(|one| one.contract.to_string()).collect();
    assert!(filled.contains(&mine), "it fills {mine}");
    let is_known = |name: &String| [mine.as_str(), "mail.sender@1"].contains(&name.as_str());
    assert!(filled.iter().all(is_known), "it fills more: {filled:?}");
    if manifest.fake {
        return;
    }
    let reads_secrets =
        |one: &Capability| matches!(one, Capability::Secrets(names) if !names.is_empty());
    assert!(
        manifest.capabilities.iter().any(reads_secrets),
        "it marks the fields that are secret"
    );
}

async fn it_opens_every_folder(run: &Run<'_>) {
    let form = run.form;
    let found = run.check().await.expect("the folders");
    assert_eq!(found.address, run.bench.address(), "{form:?}: the address");
    let mut roles: Vec<FolderRole> = found.folders.iter().map(|one| one.role).collect();
    roles.sort_unstable();
    let mut described = run.can.folders.clone();
    described.sort_unstable();
    assert_eq!(roles, described, "{form:?}: every folder, each once");
    let is_named = found.folders.iter().all(|one| !one.name.is_empty());
    assert!(is_named, "{form:?}: a folder has the name the person gave");
}

async fn it_says_what_stops_it(run: &Run<'_>) {
    let mail = run.arrived();
    let key = run.head_of(&mail).await.key;
    let ask = run.ask(StartAt::Time { at: mail.at });
    let troubles = [
        (Trouble::NotReached, codes::NOT_REACHED, Failure::Retry),
        (
            Trouble::ServerBusy(None),
            codes::SERVER_BUSY,
            Failure::Retry,
        ),
        (
            Trouble::ServerBusy(Some(30)),
            codes::SERVER_BUSY,
            Failure::Retry,
        ),
        (
            Trouble::TooManyRequests(None),
            codes::TOO_MANY_REQUESTS,
            Failure::Retry,
        ),
        (
            Trouble::TooManyRequests(Some(60)),
            codes::TOO_MANY_REQUESTS,
            Failure::Retry,
        ),
        (Trouble::LoginRefused, codes::LOGIN_REFUSED, Failure::Halt),
        (
            Trouble::AccessWithdrawn,
            codes::ACCESS_WITHDRAWN,
            Failure::Halt,
        ),
    ];
    for (trouble, code, kind) in troubles {
        for operation in ["check", "heads", "read"] {
            if !run.bench.next(trouble) {
                let is_everywhere = [codes::NOT_REACHED, codes::LOGIN_REFUSED].contains(&code);
                assert!(!is_everywhere, "every mailbox has {code}");
                continue;
            }
            let error = match operation {
                "check" => run.check().await.err(),
                "heads" => run.heads(&ask).await.err(),
                _ => run.read(std::slice::from_ref(&key)).await.err(),
            };
            let told = format!("{:?}: {operation} at {trouble:?}", run.form);
            let error = error.unwrap_or_else(|| panic!("{told} fails"));
            assert_eq!(error.code, code, "{told}");
            assert_eq!(error.kind, kind, "{told}");
            assert_eq!(error.wait_seconds, pause_of(trouble), "{told}: the pause");
            let says_what_to_do = error.person.is_some_and(|sentence| !sentence.is_empty());
            let is_for_a_person = kind == Failure::Halt;
            assert_eq!(says_what_to_do, is_for_a_person, "{told}: the sentence");
        }
    }
    assert!(
        run.check().await.is_ok(),
        "{:?}: it answers again",
        run.form
    );
}

const fn pause_of(trouble: Trouble) -> Option<u64> {
    match trouble {
        Trouble::ServerBusy(seconds) | Trouble::TooManyRequests(seconds) => seconds,
        Trouble::NotReached | Trouble::LoginRefused | Trouble::AccessWithdrawn => None,
    }
}

/// A folder somebody removed is left out, and stops whoever asks for it.
async fn a_folder_that_is_gone_stops_it(run: &Run<'_>) {
    let form = run.form;
    let Some(folder) = run.can.folders.iter().copied().max() else {
        return;
    };
    let mail = run.mail();
    run.put(folder, &mail);
    let ask = HeadsAsk {
        folder,
        ..run.ask(StartAt::Time { at: mail.at })
    };
    let (heads, _) = run.all_of(ask.clone()).await;
    let keys: Vec<_> = heads.into_iter().map(|head| head.key).collect();
    if !run.bench.hide_folder(folder, true) {
        return;
    }
    let found = run.check().await.expect("the other folders");
    let is_left_out = found.folders.iter().all(|one| one.role != folder);
    assert!(is_left_out, "{form:?}: a folder that is gone is left out");
    let listed = run.heads(&ask).await.expect_err("no folder to list");
    let read = run.read_in(folder, &keys).await;
    for error in [listed, read.expect_err("no folder to read")] {
        assert_eq!(error.code, codes::FOLDER_GONE, "{form:?}");
        assert_eq!(error.kind, Failure::Halt, "{form:?}");
        assert!(error.person.is_some(), "{form:?}: a person has to act");
    }
    assert!(run.bench.hide_folder(folder, false), "it comes back");
}

/// A run compares what lies in the mailbox before and after each call. That says something only when the bench shows a mail
/// that arrives, which is asked wherever one does, and the mark on a mail that a person read, which is asked here.
async fn nothing_is_marked_as_read(run: &Run<'_>) {
    let form = run.form;
    let mail = run.arrived();
    let before = run.bench.as_it_lies();
    let number = mail.number.as_ref().expect("a number");
    run.bench.open(FolderRole::Inbox, number);
    let after = run.bench.as_it_lies();
    let changed = after.iter().filter(|line| !before.contains(line)).count();
    let shown = (after.len(), changed);
    assert_eq!(shown, (before.len(), 1), "{form:?}: one mail was read");
    run.reads(&run.mail()).await;
}

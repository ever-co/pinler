// SPDX-License-Identifier: Apache-2.0
//! The pages behind the links of a text: asked for by somebody, opened by the job, told with the checks.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration as Wait, Instant};

use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_jobs::{Job, JobError};
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Method as Asks, Outbound, OutboundError, Reason, Redirects,
};
use time::Duration;

use super::texts::{path_of, save};
use super::*;
use crate::tables::{link, link_count};

/// How long a page takes that is not told otherwise.
const SHORT: Wait = Wait::from_millis(20);
/// How long a site holds its answer when the second request does not come.
const LONGEST_HOLD: Wait = Wait::from_secs(10);

/// Made-up sites. A page is found by its path: `/gone` answers 404, `/no-head` only a whole request, and `/to/a.test/b`
/// leads to `https://a.test/b`. Some sites are found by their name.
#[derive(Clone, Default)]
struct Sites(Arc<Mutex<Seen>>);

#[derive(Default)]
struct Seen {
    /// Whether every site holds its answer until one of them was asked twice at once.
    holds: bool,
    asked: Vec<String>,
    open: BTreeMap<String, usize>,
    most_of_one: usize,
    most_at_once: usize,
}

impl Sites {
    fn seen<T>(&self, look: impl FnOnce(&mut Seen) -> T) -> T {
        look(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn asked(&self) -> Vec<String> {
        self.seen(|seen| std::mem::take(&mut seen.asked))
    }

    /// Sites where two requests meet however busy the machine is.
    fn that_hold() -> Self {
        let sites = Self::default();
        sites.seen(|seen| seen.holds = true);
        sites
    }

    async fn hold(&self) {
        let met = async {
            while self.seen(|seen| seen.holds && seen.most_of_one < 2) {
                tokio::time::sleep(Wait::from_millis(1)).await;
            }
        };
        if tokio::time::timeout(LONGEST_HOLD, met).await.is_err() {
            self.seen(|seen| seen.holds = false);
        }
    }
}

struct NoBody;

#[async_trait]
impl BodyReader for NoBody {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        unreachable!("nobody reads a page to see whether it is there")
    }
}

#[async_trait]
impl Outbound for Sites {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let options = &request.options;
        assert!(options.web_ports_only && !options.private_network);
        assert_eq!(options.allowed_hosts, None);
        assert_eq!(options.timeout_ms, 10_000);
        assert!(matches!(options.redirects, Redirects::Return));
        let url = request.url.clone();
        let host = url.host_str().unwrap_or_default().to_owned();
        self.seen(|seen| {
            seen.asked.push(format!("{:?} {url}", request.method));
            *seen.open.entry(host.clone()).or_default() += 1;
            let of_all = seen.open.values().sum::<usize>();
            seen.most_at_once = seen.most_at_once.max(of_all);
            seen.most_of_one = seen.most_of_one.max(seen.open[&host]);
        });
        self.hold().await;
        tokio::time::sleep(SHORT).await;
        self.seen(|seen| {
            seen.open.entry(host.clone()).and_modify(|open| *open -= 1);
        });

        let whole = request.method == Asks::Get;
        let refused = |reason| Err(OutboundError::new(reason, "no answer"));
        let status = match url.path() {
            "/gone" => 404,
            "/broken" => 503,
            "/no-head" if !whole => 405,
            "/no-idea" if !whole => 501,
            "/hangs-up" if !whole => return refused(Reason::ConnectionClosed),
            "/slow-head" if !whole => return refused(Reason::TimedOut),
            "/members" => 403,
            "/slow" => return refused(Reason::TimedOut),
            "/round" | "/old" | "/news" => 302,
            path if path.starts_with("/to/") => 301,
            _ => 200,
        };
        let leads_to = match url.path() {
            "/round" => Some("/round".to_owned()),
            "/old" => Some("new?from=old".to_owned()),
            "/news" => Some("/unsubscribe?of=sam".to_owned()),
            path => path.strip_prefix("/to/").map(|to| format!("https://{to}")),
        };
        let because = match &*host {
            "inside.test" => Some(Reason::AddressNotPublic),
            "expired.test" => Some(Reason::CertificateExpired),
            "other-name.test" => Some(Reason::CertificateForAnotherName),
            "typo.test" => Some(Reason::NameNotFound),
            "shut.test" => Some(Reason::ConnectionRefused),
            "lost.test" => Some(Reason::NameNotResolved),
            _ => None,
        };
        if let Some(reason) = because {
            return refused(reason);
        }
        let location = leads_to.map(|to| ("location".to_owned(), to));
        Ok(HttpStream {
            status,
            url,
            headers: location.into_iter().collect(),
            body: Box::new(NoBody),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        unreachable!("a link asks for no records")
    }
}

/// A server beside made-up sites.
async fn beside(sites: &Sites) -> Bench {
    let bench = Bench::new().await;
    Bench {
        host: bench.host.outbound(Arc::new(sites.clone())),
        ..bench
    }
}

fn button(to: &Value) -> Value {
    let line = json!([{ "kind": "words", "text": "Go" }]);
    json!({ "content": { "kind": "button", "line": line, "to": to } })
}

fn page(address: &str) -> Value {
    button(&json!({ "kind": "address", "address": address }))
}

fn words_with(blocks: &[Value]) -> Value {
    let subject = json!([{ "kind": "words", "text": "Spring" }]);
    json!({ "subject": subject, "preview": [], "blocks": blocks })
}

/// The states of the pages, by their addresses.
fn states(answer: &Value) -> Vec<(&str, &str, Option<i64>)> {
    let links = answer["links"].as_array().expect("links");
    let one = |link| -> (&str, &str, Option<i64>) {
        let link: &Value = link;
        let words = |member: &str| link[member].as_str().expect("words");
        (words("address"), words("state"), link["status"].as_i64())
    };
    links.iter().map(one).collect()
}

impl Bench {
    /// The job that was queued last.
    fn last_job(&self) -> Job {
        self.host.jobs().last().cloned().expect("a job")
    }

    async fn come_of(&self, job: &Job) -> Result<(), JobError> {
        let cx = self.host.context(&TemplatesModule);
        let declared = TemplatesModule.jobs();
        let handler = &declared[0].handler;
        handler.run(&cx, job).await
    }

    async fn run(&self, job: &Job) {
        self.come_of(job).await.expect("tried");
    }

    /// How long a job waits that has links left.
    async fn wait_of(&self, job: &Job) -> Wait {
        match self.come_of(job).await {
            Err(JobError::NotNow { wait, .. }) => wait,
            other => panic!("the job waits: {other:?}"),
        }
    }

    /// A template with these pages in German, and the way to try them.
    async fn leading_to(&self, name: &str, addresses: &[&str]) -> Pages {
        let german = path_of(&self.template(name).await, "de");
        let pages = Pages {
            check: format!("{german}/check"),
            try_links: format!("{german}/try-links"),
            german,
        };
        self.lead_to(&pages, 1, addresses).await;
        pages
    }

    async fn lead_to(&self, pages: &Pages, revision: i32, addresses: &[&str]) {
        let blocks: Vec<Value> = addresses.iter().map(|address| page(address)).collect();
        let text = save(revision, &words_with(&blocks));
        self.done(Method::PUT, &pages.german, text).await;
    }
}

/// The paths of a text with links.
struct Pages {
    german: String,
    check: String,
    try_links: String,
}

/// What is said of the links that nobody reached.
fn said_of_links(checks: &Value) -> Vec<&str> {
    let findings = checks["findings"].as_array().expect("findings").iter();
    findings
        .filter(|one| one["code"] == "link-not-reached")
        .filter_map(|one| one["message"].as_str())
        .collect()
}

#[tokio::test]
async fn each_page_is_opened_and_the_checks_say_what_answered() {
    let sites = Sites::default();
    let bench = beside(&sites).await;
    let template = bench.template("Spring").await;
    let german = path_of(&template, "de");
    let (check, try_links) = (format!("{german}/check"), format!("{german}/try-links"));
    let leave = json!({ "kind": "given", "field": "links.unsubscribe" });
    let blocks = [
        page("https://slotwise.test/"),
        page("https://slotwise.test/gone"),
        page("https://slotwise.test/no-head"),
        page("https://slotwise.test/members"),
        page("https://shop.test/hangs-up"),
        page("https://shop.test/broken"),
        page("https://shop.test/slow"),
        page("https://inside.test/"),
        page("mailto:sam@slotwise.test"),
        button(&leave),
    ];
    bench
        .done(Method::PUT, &german, save(1, &words_with(&blocks)))
        .await;
    let before = bench.done(Method::POST, &check, None).await;
    assert_eq!(states(&before).len(), 8, "no mail and no way out");
    let untried = states(&before)
        .iter()
        .all(|(_, state, status)| *state == "not-tried" && status.is_none());
    assert!(untried, "{before}");
    assert_eq!(sites.asked(), Vec::<String>::new(), "a check opens nothing");

    let (status, asked) = bench
        .call(&bench.writer, Method::POST, &try_links, None)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{asked}");
    assert_eq!(asked["leftOut"], 0);
    assert!(
        states(&asked)
            .iter()
            .all(|(_, state, _)| *state == "trying")
    );
    bench.run(&bench.last_job()).await;

    let after = bench.done(Method::POST, &check, None).await;
    let expected = [
        ("https://slotwise.test/", "works", Some(200)),
        ("https://slotwise.test/gone", "gone", Some(404)),
        ("https://slotwise.test/no-head", "works", Some(200)),
        ("https://slotwise.test/members", "unclear", Some(403)),
        ("https://shop.test/hangs-up", "not-reached", None),
        ("https://shop.test/broken", "gone", Some(503)),
        ("https://shop.test/slow", "not-reached", None),
        ("https://inside.test/", "not-reached", None),
    ];
    assert_eq!(states(&after), expected);
    assert_eq!(after["links"][0]["triedAt"], NOW);
    assert_eq!(after["links"][1]["places"], json!(["blocks.2"]));
    let findings = after["findings"].as_array().expect("findings");
    let of_links: Vec<(&str, &str)> = findings
        .iter()
        .map(|one| (one["code"].as_str(), one["place"].as_str()))
        .filter_map(|(code, place)| Some((code?, place?)))
        .filter(|(code, _)| ["link-is-gone", "link-not-reached"].contains(code))
        .collect();
    let expected = [
        ("link-is-gone", "blocks.2"),
        ("link-not-reached", "blocks.5"),
        ("link-is-gone", "blocks.6"),
        ("link-not-reached", "blocks.7"),
        ("link-not-reached", "blocks.8"),
    ];
    assert_eq!(of_links, expected);
    let asked = sites.asked();
    let slow = asked.iter().filter(|one| one.ends_with("/slow")).count();
    assert_eq!(slow, 1, "a page that is too slow is not asked twice");
    assert!(!asked.iter().any(|one| one.contains("unsubscribe")));
}

#[tokio::test]
async fn an_answer_of_the_last_minute_is_not_asked_for_again() {
    let sites = Sites::default();
    let bench = beside(&sites).await;
    let template = bench.template("Spring").await;
    let german = path_of(&template, "de");
    let try_links = format!("{german}/try-links");
    let words = words_with(&[page("https://slotwise.test/")]);
    bench.done(Method::PUT, &german, save(1, &words)).await;
    bench.done(Method::POST, &try_links, None).await;
    let first = bench.last_job();
    bench.done(Method::POST, &try_links, None).await;
    assert_eq!(bench.host.jobs().len(), 1, "it is on its way");
    bench.run(&first).await;
    bench.run(&first).await;
    assert_eq!(
        sites.asked().len(),
        1,
        "a job that runs again has nothing left"
    );

    let again = bench.done(Method::POST, &try_links, None).await;
    assert_eq!(states(&again)[0].1, "works");
    assert_eq!(bench.host.jobs().len(), 1, "the answer is fresh");
    bench.host.clock().advance(Duration::seconds(61));
    let later = bench.done(Method::POST, &try_links, None).await;
    assert_eq!(
        states(&later)[0],
        ("https://slotwise.test/", "trying", Some(200))
    );
    assert_eq!(bench.host.jobs().len(), 2);
    bench.run(&bench.last_job()).await;
    assert_eq!(sites.asked().len(), 1);
}

#[tokio::test]
async fn fifty_pages_are_tried_politely_and_quickly() {
    let sites = Sites::that_hold();
    let bench = beside(&sites).await;
    let template = bench.template("Spring").await;
    let german = path_of(&template, "de");
    let address = |index: usize| format!("https://site-{}.test/{index}", index % 4);
    let blocks: Vec<Value> = (0..60).map(|index| page(&address(index))).collect();
    let words = words_with(&blocks);
    bench.done(Method::PUT, &german, save(1, &words)).await;
    let try_links = format!("{german}/try-links");
    let asked = bench.done(Method::POST, &try_links, None).await;
    assert_eq!((states(&asked).len(), &asked["leftOut"]), (50, &json!(10)));
    let start = Instant::now();
    bench.run(&bench.last_job()).await;
    assert!(start.elapsed() < Wait::from_secs(60));
    assert_eq!(sites.asked().len(), 50);
    let most = sites.seen(|seen| (seen.most_at_once, seen.most_of_one));
    // Five links are open at once, so two of them lead to one of the four sites.
    assert!((2..=5).contains(&most.0) && most.1 == 2, "{most:?}");

    // The version that waits for a yes has a link that the draft lost.
    let words = words_with(&[page("https://slotwise.test/old")]);
    bench.done(Method::PUT, &german, save(2, &words)).await;
    let versions = format!("/{}/versions", id_of(&template));
    bench.done(Method::POST, &versions, None).await;
    let words = words_with(&[page("https://slotwise.test/new")]);
    bench.done(Method::PUT, &german, save(3, &words)).await;
    let asked = bench.done(Method::POST, &try_links, None).await;
    let addresses: Vec<&str> = states(&asked)
        .iter()
        .map(|(address, _, _)| *address)
        .collect();
    assert_eq!(
        addresses,
        ["https://slotwise.test/new", "https://slotwise.test/old"]
    );
}

/// Opening such an address can leave a list or use up a way to sign in.
#[tokio::test]
async fn an_address_that_may_do_something_is_never_opened() {
    let sites = Sites::default();
    let bench = beside(&sites).await;
    let addresses = [
        "https://list.test/unsubscribe?of=sam",
        "https://list.test/anmeldung/best%C3%A4tigen",
        "https://list.test/in?key=Zk3vQ9xT7bLm2NpR8sWc4YdF",
        "https://list.test/news",
        "https://list.test/",
    ];
    let pages = bench.leading_to("Spring", &addresses).await;
    bench.done(Method::POST, &pages.try_links, None).await;
    bench.run(&bench.last_job()).await;
    let mut asked = sites.asked();
    asked.sort_unstable();
    let expected = ["Head https://list.test/", "Head https://list.test/news"];
    assert_eq!(asked, expected);
    let after = bench.done(Method::POST, &pages.check, None).await;
    let states: Vec<&str> = states(&after).iter().map(|(_, state, _)| *state).collect();
    let never = "not-opened";
    assert_eq!(states, [never, never, never, never, "works"]);
    let note = "Not tried: opening this link could use it up.";
    assert_eq!(after["links"][0]["note"], note);
    assert_eq!(after["links"][3]["note"], note);
    assert_eq!(after["links"][4]["note"], Value::Null);
    assert_eq!(said_of_links(&after), Vec::<&str>::new());

    // They take no place among the 50 either.
    let leave = |index: usize| format!("https://list.test/{index}/unsubscribe");
    let read = |index: usize| format!("https://list.test/{index}");
    let many: Vec<String> = (0..10).map(leave).chain((0..50).map(read)).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    bench.lead_to(&pages, 2, &many).await;
    let asked = bench.done(Method::POST, &pages.try_links, None).await;
    assert_eq!(
        (states_of(&asked, never), &asked["leftOut"]),
        (10, &json!(0))
    );
    assert_eq!(states_of(&asked, "trying"), 50);
}

fn states_of(answer: &Value, state: &str) -> usize {
    let states = states(answer).into_iter();
    states.filter(|(_, one, _)| *one == state).count()
}

/// A second request after an answer that never came could do again what the first one did.
#[tokio::test]
async fn a_page_is_asked_twice_only_when_its_server_does_not_know_the_question() {
    let sites = Sites::default();
    let bench = beside(&sites).await;
    let twice = ["https://ask.test/no-head", "https://ask.test/no-idea"];
    let once = [
        "https://ask.test/slow-head",
        "https://ask.test/hangs-up",
        "https://ask.test/broken",
        "https://ask.test/members",
        "https://ask.test/gone",
    ];
    let pages = bench
        .leading_to("Spring", &[&twice[..], &once[..]].concat())
        .await;
    bench.done(Method::POST, &pages.try_links, None).await;
    bench.run(&bench.last_job()).await;
    let asked = sites.asked();
    let of = |address: &str| -> Vec<&str> {
        let asked = asked.iter().filter_map(|one| one.split_once(' '));
        asked
            .filter(|(_, to)| *to == address)
            .map(|(how, _)| how)
            .collect()
    };
    for address in twice {
        assert_eq!(of(address), ["Head", "Get"], "{address}");
    }
    for address in once {
        assert_eq!(of(address), ["Head"], "{address}");
    }
}

#[tokio::test]
async fn a_page_that_cannot_be_opened_says_what_happened() {
    let sites = Sites::default();
    let bench = beside(&sites).await;
    let addresses = [
        "https://quiet.test/slow",
        "https://shut.test/",
        "https://typo.test/",
        "https://expired.test/",
        "https://other-name.test/",
        "https://inside.test/",
        "https://quiet.test/round",
        "https://lost.test/",
        "https://quiet.test/to/typo.test/",
        "https://quiet.test/old",
    ];
    let pages = bench.leading_to("Spring", &addresses).await;
    bench.done(Method::POST, &pages.try_links, None).await;
    bench.run(&bench.last_job()).await;
    let after = bench.done(Method::POST, &pages.check, None).await;
    let at = "at 09:00 UTC on 2 March 2026";
    let warns = "A browser warns everybody who follows this link.";
    let typing = "Its name may have a typing mistake.";
    let expected = [
        format!("https://quiet.test/slow did not answer {at}."),
        format!("https://shut.test/ took no connection {at}."),
        format!("There was no site at https://typo.test/ {at}. {typing}"),
        format!("The certificate of https://expired.test/ had expired {at}. {warns}"),
        format!("The certificate of https://other-name.test/ was not valid for it {at}. {warns}"),
        "https://inside.test/ leads into a private network, so Pinler does not open it. Readers cannot open it either."
            .to_owned(),
        format!("https://quiet.test/round led from page to page {at} and never arrived."),
        format!("https://lost.test/ could not be opened {at}."),
        format!("https://quiet.test/to/typo.test/ leads on to typo.test. There was no site at typo.test {at}. {typing}"),
    ];
    assert_eq!(said_of_links(&after), expected);
    assert_eq!(states(&after)[9].1, "works");
    let asked = sites.asked();
    let round = asked.iter().filter(|one| one.ends_with("/round")).count();
    assert_eq!(round, 6, "the page and five redirects");
    let new = "Head https://quiet.test/new?from=old";
    assert!(asked.iter().any(|one| one == new), "{asked:?}");
}

/// The same few pages, asked for again and again, burden a site as much as many pages do.
#[tokio::test]
async fn a_site_gets_at_most_60_tries_of_a_project_in_an_hour() {
    let sites = Sites::default();
    let bench = beside(&sites).await;
    let same = ["https://busy.test/a", "https://busy.test/b"];
    let pages = bench.leading_to("Spring", &same).await;
    for _ in 0..30 {
        bench.done(Method::POST, &pages.try_links, None).await;
        bench.run(&bench.last_job()).await;
        bench.host.clock().advance(Duration::seconds(61));
    }
    assert_eq!(sites.asked().len(), 60);

    let addresses = [
        "https://busy.test/a",
        "https://calm.test/to/busy.test/c",
        "https://calm.test/",
    ];
    bench.lead_to(&pages, 2, &addresses).await;
    bench.done(Method::POST, &pages.try_links, None).await;
    let job = bench.last_job();
    let wait = bench.wait_of(&job).await;
    assert_eq!(wait, Wait::from_secs(3_600 - 30 * 61));
    let mut asked = sites.asked();
    asked.sort_unstable();
    let expected = [
        "Head https://calm.test/",
        "Head https://calm.test/to/busy.test/c",
    ];
    assert_eq!(asked, expected);
    let after = bench.done(Method::POST, &pages.check, None).await;
    let expected = [
        ("https://busy.test/a", "later", Some(200)),
        ("https://calm.test/to/busy.test/c", "later", None),
        ("https://calm.test/", "works", Some(200)),
    ];
    assert_eq!(states(&after), expected);
    let waits = &after["links"][0];
    assert_eq!(waits["waitsUntil"], NOW.replace("09:00", "10:00"));
    let note = waits["note"].as_str().expect("a sentence");
    assert!(
        note.ends_with("It goes on at 10:00 UTC on 2 March 2026."),
        "{note}"
    );

    // Asking again makes no second job for a link that waits, and another project has an hour of its own.
    let jobs = bench.host.jobs().len();
    bench.done(Method::POST, &pages.try_links, None).await;
    assert_eq!(bench.host.jobs().len(), jobs);
    bench
        .host
        .clock()
        .advance(Duration::seconds(3_600 - 30 * 61));
    bench.run(&job).await;
    assert_eq!(
        sites.asked().len(),
        3,
        "a, the redirect, and where it leads"
    );
    let after = bench.done(Method::POST, &pages.check, None).await;
    assert_eq!(states_of(&after, "works"), 3);
    assert_eq!(after["links"][0]["waitsUntil"], Value::Null);
}

#[tokio::test]
async fn a_project_has_500_tries_in_an_hour() {
    let sites = Sites::default();
    let bench = beside(&sites).await;
    let addresses = [
        "https://one.test/",
        "https://two.test/",
        "https://three.test/",
    ];
    let pages = bench.leading_to("Spring", &addresses).await;
    let txn = first_workspace(&bench.database).await;
    let tried = |project: ProjectId, tries: i32| link_count::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project.uuid()),
        host: Set(String::new()),
        since: Set(TEST_NOW - Duration::minutes(10)),
        tries: Set(tries),
    };
    let rows = [tried(bench.project, 498), tried(bench.other_project, 500)];
    let rows = link_count::Entity::insert_many(rows);
    rows.exec_without_returning(txn.conn()).await.expect("rows");
    txn.commit().await.expect("kept");

    bench.done(Method::POST, &pages.try_links, None).await;
    let job = bench.last_job();
    assert_eq!(bench.wait_of(&job).await, Wait::from_mins(50));
    assert_eq!(sites.asked().len(), 2);
    assert_eq!(bench.wait_of(&job).await, Wait::from_mins(50));
    assert_eq!(sites.asked().len(), 0, "it waits, whoever wakes it");
    bench.host.clock().advance(Duration::minutes(50));
    bench.run(&job).await;
    assert_eq!(sites.asked().len(), 1);
    let after = bench.done(Method::POST, &pages.check, None).await;
    assert_eq!(states_of(&after, "works"), 3);
}

/// A workspace can have many projects, and a visitor makes some without an account.
#[tokio::test]
async fn all_projects_of_a_workspace_share_its_tries() {
    let kinds = [(WorkspaceKind::Team, 2_000), (WorkspaceKind::Visitor, 100)];
    for (kind, most) in kinds {
        let sites = Sites::default();
        let bench = beside(&sites).await;
        let cx = bench.host.context(&TemplatesModule);
        let name = WorkspaceName::parse("somebody-new").expect("a name");
        let workspace = cx.workspaces().ensure(&name, kind).await;
        let workspace = workspace.expect("a workspace");
        let mut writer = bench.writer.clone();
        writer.workspace = workspace.clone();
        let bench = Bench {
            project: add_project(&bench.projects, &bench.ids, &workspace, "de"),
            writer,
            ..bench
        };
        let addresses = ["https://one.test/", "https://two.test/"];
        let pages = bench.leading_to("Spring", &addresses).await;
        let app = bench.database.app().await;
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        let of_all_projects = link_count::ActiveModel {
            workspace_id: Set(workspace.id.uuid()),
            project_id: Set(Uuid::nil()),
            host: Set(String::new()),
            since: Set(TEST_NOW - Duration::minutes(10)),
            tries: Set(most - 1),
        };
        of_all_projects.insert(txn.conn()).await.expect("a row");
        txn.commit().await.expect("kept");

        bench.done(Method::POST, &pages.try_links, None).await;
        let wait = bench.wait_of(&bench.last_job()).await;
        assert_eq!(wait, Wait::from_mins(50), "{kind:?}");
        assert_eq!(sites.asked().len(), 1, "{kind:?}");
    }
}

/// Both names lead to one server, so its limits hold for both together.
#[tokio::test]
async fn a_dot_at_the_end_makes_no_other_site() {
    let sites = Sites::default();
    let bench = beside(&sites).await;
    let addresses = ["https://busy.test/a", "https://busy.test./b"];
    let pages = bench.leading_to("Spring", &addresses).await;
    bench.done(Method::POST, &pages.try_links, None).await;
    bench.run(&bench.last_job()).await;
    let txn = first_workspace(&bench.database).await;
    let counts = link_count::Entity::find().filter(link_count::Column::Host.ne(""));
    let counts = counts.all(txn.conn()).await.expect("rows");
    let counts: Vec<(&str, i32)> = counts.iter().map(|row| (&*row.host, row.tries)).collect();
    assert_eq!(counts, [("busy.test", 2)]);
}

#[tokio::test]
async fn two_pages_of_a_site_are_open_at_once_whoever_asked() {
    let sites = Sites::that_hold();
    let bench = beside(&sites).await;
    let mut jobs = Vec::new();
    for name in ["Spring", "Autumn"] {
        let direct = (0..4).map(|index| format!("https://shared.test/{name}/{index}"));
        let leads =
            (0..4).map(|index| format!("https://{name}-{index}.test/to/shared.test/{name}"));
        let addresses: Vec<String> = direct.chain(leads).collect();
        let addresses: Vec<&str> = addresses.iter().map(String::as_str).collect();
        let pages = bench.leading_to(name, &addresses).await;
        bench.done(Method::POST, &pages.try_links, None).await;
        jobs.push(bench.last_job());
    }
    tokio::join!(bench.run(&jobs[0]), bench.run(&jobs[1]));
    let of_the_site = sites.asked();
    let of_the_site = of_the_site
        .iter()
        .filter(|one| one.contains(" https://shared.test/"));
    assert_eq!(of_the_site.count(), 16);
    assert_eq!(sites.seen(|seen| seen.most_of_one), 2);
}

#[tokio::test]
async fn an_address_nobody_asked_for_in_90_days_is_forgotten() {
    let sites = Sites::default();
    let bench = beside(&sites).await;
    let pages = bench
        .leading_to("Spring", &["https://slotwise.test/"])
        .await;
    let txn = first_workspace(&bench.database).await;
    let tried = |index: u32, project: ProjectId, days: i64| link::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project.uuid()),
        address_key: Set(format!("{index:064}")),
        address: Set(format!("https://slotwise.test/{index}")),
        asked_at: Set(TEST_NOW - Duration::days(days)),
        try_id: Set(Uuid::from_u128(1)),
        later_at: Set(None),
        state: Set(None),
        status: Set(None),
        why_not: Set(None),
        led_to: Set(None),
        tried_at: Set(None),
    };
    let old = [
        tried(9_000, bench.project, 89),
        tried(9_001, bench.project, 91),
        tried(9_002, bench.other_project, 91),
    ];
    let rows = link::Entity::insert_many(old);
    rows.exec_without_returning(txn.conn()).await.expect("rows");
    txn.commit().await.expect("kept");

    bench.done(Method::POST, &pages.try_links, None).await;
    let txn = first_workspace(&bench.database).await;
    let kept = link::Entity::find().all(txn.conn()).await.expect("rows");
    let mut old: Vec<&str> = kept
        .iter()
        .map(|row| &*row.address)
        .filter(|address| address.contains("/900"))
        .collect();
    old.sort_unstable();
    let of_another_project = "https://slotwise.test/9002";
    assert_eq!(old, ["https://slotwise.test/9000", of_another_project]);
}

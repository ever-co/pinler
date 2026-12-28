// SPDX-License-Identifier: Apache-2.0
//! What the old tests of the robots tools asked for, one test for each of them.

use std::time::{Duration, Instant};

use ever_pinler_robots_report::{
    DEFAULT_CRAWLERS, Parsed, RuleType, Severity, TEMPLATES, generate, matrix, parse, report,
    verdict,
};
use serde_json::json;

/// The old tests stopped the clock here. Code built without optimisation gets ten times as long, which a step that reads
/// the rest of the text again and again would still not keep.
const SOON: Duration = Duration::from_millis(if cfg!(debug_assertions) { 15_000 } else { 1500 });

fn is_open(text: &str, crawler: &str, path: &str) -> bool {
    verdict(&parse(text), crawler, path).allowed
}

fn group_of(parsed: &Parsed, crawler: &str) -> Vec<String> {
    let group = verdict(parsed, crawler, "/x").group;
    group.map_or_default(|group| group.user_agents)
}

fn paths_of(parsed: &Parsed) -> Vec<&str> {
    let rules = parsed.groups[0].rules.iter();
    rules.map(|rule| rule.path.as_str()).collect()
}

#[test]
fn reads_groups_across_line_ends_a_mark_comments_and_any_case() {
    let parsed = parse(
        "\u{feff}# shop rules\r\nUSER-AGENT: Googlebot\r\n\r\n# also Bing\r\nuser-agent: Bingbot\r\nDISALLOW: /cart # no carts\r\nAllow: /cart/help\r\n",
    );
    assert_eq!(parsed.issues, []);
    assert_eq!(parsed.groups.len(), 1);
    assert_eq!(parsed.groups[0].user_agents, ["Googlebot", "Bingbot"]);
    assert_eq!(
        json!(parsed.groups[0].rules),
        json!([
            { "type": "disallow", "path": "/cart", "line": 6 },
            { "type": "allow", "path": "/cart/help", "line": 7 },
        ])
    );
}

#[test]
fn reports_misplaced_rules_typos_bad_sitemaps_bad_delays_and_ignored_fields() {
    let parsed = parse(
        "Disallow: /early\nUser-agent: *\nDissallow: /x\nDisallow: private/\nCrawl-delay: soon\nHost: example.com\nSitemap: /sitemap.xml\nSitemap: https://example.com/sitemap.xml\nDisallow:",
    );
    let found = parsed.issues.iter();
    let found: Vec<(usize, Severity)> = found.map(|issue| (issue.line, issue.severity)).collect();
    assert_eq!(
        found,
        [
            (1, Severity::Error),
            (3, Severity::Warning),
            (4, Severity::Warning),
            (5, Severity::Error),
            (6, Severity::Warning),
            (7, Severity::Error),
        ]
    );
    assert_eq!(
        parsed.issues[1].message,
        "Unknown field. Did you mean Disallow?"
    );
    assert_eq!(
        json!(parsed.sitemaps),
        json!([{ "url": "https://example.com/sitemap.xml", "line": 8 }])
    );
    assert!(verdict(&parsed, "Googlebot", "/x/page").allowed);
}

#[test]
fn sitemap_and_crawl_delay_lines_between_crawlers_keep_one_group() {
    let parsed = parse(
        "User-agent: Bingbot\nCrawl-delay: 2.5\nSitemap: https://example.com/s.xml\nUser-agent: Slurp\nDisallow: /\n",
    );
    assert_eq!(parsed.groups.len(), 1);
    assert_eq!(parsed.groups[0].user_agents, ["Bingbot", "Slurp"]);
    assert_eq!(parsed.groups[0].crawl_delay, Some(2.5));
    assert!(!verdict(&parsed, "Bingbot", "/page").allowed);
    assert_eq!(parsed.sitemaps[0].line, 3);
}

#[test]
fn warns_past_500_kib_and_ignores_the_lines_crawlers_never_read() {
    let filler = format!("# {}\n", "x".repeat(1000)).repeat(520);
    let parsed = parse(&format!(
        "User-agent: *\nDisallow: /early\n{filler}Disallow: /late\n"
    ));
    let mut issues = parsed.issues.iter();
    let size = issues.find(|issue| issue.message.contains("500 KiB"));
    assert_eq!(size.map(|issue| issue.severity), Some(Severity::Warning));
    assert_eq!(paths_of(&parsed), ["/early"]);
}

#[test]
fn the_longest_match_wins_and_allow_wins_a_tie() {
    let text = "User-agent: *\nDisallow: /shop\nAllow: /shop/public\n";
    assert!(is_open(text, "Googlebot", "/shop/public/item"));
    assert!(!is_open(text, "Googlebot", "/shop/cart"));
    assert!(is_open(
        "User-agent: *\nDisallow: /page\nAllow: /page\n",
        "Bingbot",
        "/page"
    ));
    assert!(is_open(
        "User-agent: *\nAllow: /page\nDisallow: /page\n",
        "Bingbot",
        "/page"
    ));
}

#[test]
fn stars_end_signs_percent_codes_and_full_addresses() {
    let text = "User-agent: *\nDisallow: /*?*sort=\nDisallow: /*.pdf$\nDisallow: /caf%c3%a9\nDisallow: /foo/bar/%62%61%7A\n";
    assert!(!is_open(text, "Googlebot", "/list?page=2&sort=price"));
    assert!(is_open(text, "Googlebot", "/list?page=2"));
    assert!(!is_open(text, "Googlebot", "/files/report.pdf"));
    assert!(is_open(text, "Googlebot", "/files/report.pdf?download=1"));
    assert!(!is_open(
        text,
        "Googlebot",
        "https://example.com/café/menu#top"
    ));
    assert!(!is_open(text, "Googlebot", "/foo/bar/baz"));
}

#[test]
fn stars_and_an_end_sign_combine_in_every_position() {
    let text =
        "User-agent: *\nDisallow: /a**b*c$\nDisallow: /x*$\nDisallow: /m$n\nDisallow: /*ab*ab$\n";
    let closed = ["/a-b-c", "/abcabc", "/x", "/m$n/page", "/zabab", "/zabXab"];
    let open = ["/a-b-cd", "/a-c-b", "/zab"];
    for path in closed {
        assert!(!is_open(text, "Googlebot", path), "{path}");
    }
    for path in open {
        assert!(is_open(text, "Googlebot", path), "{path}");
    }
}

#[test]
fn a_rule_full_of_stars_takes_linear_time() {
    let text = format!(
        "User-agent: *\nDisallow: /{}x\nDisallow: /{}x$\n",
        "*".repeat(16_000),
        "*a".repeat(8000)
    );
    let parsed = parse(&text);
    let path = format!("/{}", "a".repeat(2047));
    let names: Vec<String> = (0..20)
        .map(|extra| format!("Bot{}", "x".repeat(extra)))
        .collect();
    let crawlers: Vec<&str> = names.iter().map(String::as_str).collect();
    let started = Instant::now();
    let rows = matrix(&parsed, &[path.as_str(); 20], &crawlers);
    let taken = started.elapsed();
    assert!(rows[0].results[0].allowed);
    assert!(taken < SOON, "the 400 tests took {taken:?}");
}

#[test]
fn crawlers_that_obey_the_same_group_share_one_test_per_path() {
    // As many as a file may hold, and a tenth of them without optimisation.
    let count = if cfg!(debug_assertions) {
        3_300
    } else {
        33_000
    };
    let rules: Vec<String> = (0..count)
        .map(|number| format!("Disallow: /*q{number}"))
        .collect();
    let parsed = parse(&format!("User-agent: *\n{}", rules.join("\n")));
    let paths: Vec<String> = (0..20)
        .map(|number| format!("/{}{number}", "a".repeat(2040)))
        .collect();
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let started = Instant::now();
    let rows = matrix(&parsed, &paths, &DEFAULT_CRAWLERS);
    let taken = started.elapsed();
    assert_eq!(rows.len(), 20);
    assert_eq!(rows[0].results.len(), DEFAULT_CRAWLERS.len());
    assert!(rows[0].results[0].allowed);
    assert!(taken < SOON, "the matrix took {taken:?}");
}

#[test]
fn an_address_without_a_scheme_is_a_host_and_a_path() {
    let text = "User-agent: *\nDisallow: /cart\n";
    let closed = [
        "example.com/cart",
        "www.example.co.uk:8080/cart?step=2",
        "//example.com/cart",
        "HTTPS://example.com/cart",
        "cart/item",
    ];
    for address in closed {
        assert!(!is_open(text, "Googlebot", address), "{address}");
    }
    assert!(is_open(text, "Googlebot", "example.com/shop"));
}

#[test]
fn spaces_quotes_and_a_bare_query_mark_match_in_rules_and_paths() {
    let text = "User-agent: *\nDisallow: /my page\nDisallow: /say%22hi%22\nDisallow: /*?$\n";
    for path in ["/my page/1", "/my%20page/1", "/say\"hi\"", "/list?"] {
        assert!(!is_open(text, "Googlebot", path), "{path}");
    }
    assert!(is_open(text, "Googlebot", "/list"));
}

#[test]
fn the_robots_file_itself_is_always_open() {
    let parsed = parse("User-agent: *\nDisallow: /\n");
    let decided = verdict(&parsed, "Googlebot", "https://example.com/robots.txt");
    assert!(decided.allowed);
    assert_eq!(decided.rule, None);
}

#[test]
fn the_most_specific_group_speaks_and_repeated_groups_are_one() {
    let parsed = parse(
        "User-agent: *\nDisallow: /all\nUser-agent: googlebot\nDisallow: /web\nUser-agent: GOOGLEBOT-IMAGE\nDisallow: /images\nUser-agent: Bingbot\nDisallow: /a\nUser-agent: bingbot\nDisallow: /b",
    );
    assert_eq!(group_of(&parsed, "Googlebot-Image"), ["GOOGLEBOT-IMAGE"]);
    assert_eq!(group_of(&parsed, "Googlebot-News"), ["googlebot"]);
    assert_eq!(group_of(&parsed, "Bingbot"), ["Bingbot", "bingbot"]);
    assert!(!verdict(&parsed, "Bingbot", "/a").allowed);
    assert!(!verdict(&parsed, "Bingbot", "/b").allowed);
    assert!(!verdict(&parsed, "DuckDuckBot", "/all/x").allowed);
}

#[test]
fn a_group_does_not_cover_crawlers_whose_name_starts_the_same_way() {
    let text = "User-agent: *\nDisallow: /all\n\nUser-agent: Applebot\nDisallow: /apple\n\nUser-agent: Claude\nDisallow: /claude\n";
    let parsed = parse(text);
    assert_eq!(group_of(&parsed, "Applebot-Extended"), ["*"]);
    assert!(verdict(&parsed, "Applebot-Extended", "/apple/page").allowed);
    assert_eq!(group_of(&parsed, "Claude-SearchBot"), ["*"]);
    assert_eq!(group_of(&parsed, "Googlebot-Video"), ["*"]);
    let with_googlebot = parse(&format!("{text}\nUser-agent: Googlebot\nDisallow: /web\n"));
    assert_eq!(group_of(&with_googlebot, "Googlebot-Video"), ["Googlebot"]);
}

#[test]
fn a_report_tests_the_root_for_the_default_crawlers() {
    let text = "User-agent: *\nDisallow: /private/\n\nUser-agent: GPTBot\nDisallow: /\n";
    let report = report(text, &[], &[]).expect("a report");
    assert_eq!(report.text, text);
    assert_eq!(report.groups.len(), 2);
    assert_eq!(report.sitemaps, []);
    assert_eq!(report.issues, []);
    assert_eq!(report.matrix.len(), 1);
    assert_eq!(report.matrix[0].path, "/");
    let results = &report.matrix[0].results;
    let crawlers: Vec<&str> = results
        .iter()
        .map(|result| result.crawler.as_str())
        .collect();
    assert_eq!(crawlers, DEFAULT_CRAWLERS);
    let one = results.iter().find(|result| result.crawler == "GPTBot");
    assert_eq!(
        json!(one),
        json!({ "crawler": "GPTBot", "allowed": false, "ruleText": "Disallow: /", "line": 5 })
    );
}

#[test]
fn a_report_uses_the_given_paths_and_crawlers() {
    let paths = ["/private/x", " ", "/"].map(str::to_owned);
    let answered = report(
        "User-agent: *\nDisallow: /private/\n",
        &paths,
        &["Googlebot".to_owned()],
    )
    .expect("a report");
    assert_eq!(
        json!(answered.matrix),
        json!([
            { "path": "/private/x", "results": [
                { "crawler": "Googlebot", "allowed": false, "ruleText": "Disallow: /private/", "line": 2 },
            ] },
            { "path": "/", "results": [
                { "crawler": "Googlebot", "allowed": true, "ruleText": null, "line": null },
            ] },
        ])
    );
    let blanks = report("", &[" ".to_owned()], &[]).expect("a report");
    assert_eq!(blanks.matrix[0].path, "/");
    assert_eq!(blanks.matrix[0].results.len(), DEFAULT_CRAWLERS.len());
    assert!(matrix(&parse(""), &["/"], &["EverPinler"])[0].results[0].allowed);
}

/// Each of the crawlers obeys the long group and one of its own, so no two of them obey the same groups.
#[test]
fn crawlers_with_groups_of_their_own_share_the_rules_of_a_common_one() {
    let crawlers: Vec<String> = ('a'..='t').map(|letter| format!("bot-{letter}")).collect();
    let agents = crawlers
        .iter()
        .map(|crawler| format!("User-agent: {crawler}\n"));
    let agents: String = agents.collect();
    let stars = "*a".repeat(200_000);
    let own = crawlers
        .iter()
        .map(|crawler| format!("User-agent: {crawler}\nDisallow: /{crawler}\nAllow: /shop\n"));
    let own: String = own.collect();
    let text = format!("{agents}Disallow: /shop\nDisallow: /{stars}\nDisallow: /all\n{own}");
    let paths = ["/shop", "/all", "/bot-c", "/other"].map(str::to_owned);
    let started = Instant::now();
    let report = report(&text, &paths, &crawlers).expect("a report");
    let taken = started.elapsed();
    let rule_of = |row: usize, crawler: usize| {
        let result = &report.matrix[row].results[crawler];
        result.rule_text.as_deref().unwrap_or_default()
    };
    for crawler in 0..crawlers.len() {
        assert_eq!(
            rule_of(0, crawler),
            "Allow: /shop",
            "Allow wins a tie between groups"
        );
        assert_eq!(rule_of(1, crawler), "Disallow: /all");
        assert_eq!(rule_of(3, crawler), "");
    }
    assert_eq!(rule_of(2, 2), "Disallow: /bot-c");
    assert_eq!(rule_of(2, 3), "");
    assert!(taken < SOON, "the report took {taken:?}");
}

#[test]
fn a_file_made_to_keep_a_server_busy_is_refused() {
    let rules = "Allow:*ab\n".repeat(50_000);
    let text = format!("User-agent: *\n{rules}");
    let paths = vec![format!("/{}", "é".repeat(2000)); 20];
    let started = Instant::now();
    let refused = report(&text, &paths, &[]).expect_err("too much");
    assert!(started.elapsed() < SOON);
    let sentence = "This robots.txt has too many rules to test all these paths at once. Send fewer or shorter paths.";
    assert_eq!(refused.to_string(), sentence);
    assert!(report(&text, &[], &[]).is_ok());
}

#[test]
fn every_template_reads_back_without_a_problem() {
    let text = generate(&json!({
        "groups": [
            { "userAgents": ["*"], "allow": ["/wp-admin/admin-ajax.php"], "disallow": ["/wp-admin/"], "crawlDelay": 5 },
            { "userAgents": ["GPTBot"], "allow": [], "disallow": [] },
        ],
        "sitemaps": ["https://example.com/sitemap.xml"],
    }));
    assert_eq!(
        text,
        "User-agent: *\nDisallow: /wp-admin/\nAllow: /wp-admin/admin-ajax.php\nCrawl-delay: 5\n\nUser-agent: GPTBot\nDisallow:\n\nSitemap: https://example.com/sitemap.xml\n"
    );
    for template in TEMPLATES {
        let parsed = parse(&generate(&json!(template)));
        assert_eq!(parsed.issues, [], "{}", template.key);
        assert_eq!(
            parsed.groups.len(),
            template.groups.len(),
            "{}",
            template.key
        );
    }
    let training = TEMPLATES
        .iter()
        .find(|template| template.key == "blockAiTraining");
    let training = parse(&generate(&json!(training)));
    assert!(!verdict(&training, "GPTBot", "/blog").allowed);
    assert!(verdict(&training, "Googlebot", "/blog").allowed);
    let kinds = training.groups.iter().flat_map(|group| &group.rules);
    assert!(kinds.map(|rule| rule.kind).eq([RuleType::Disallow]));
}

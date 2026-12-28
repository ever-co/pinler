// SPDX-License-Identifier: Apache-2.0
//! The rules, as a person reads them: what each finds, why it matters, and how to fix it.

use ever_pinler_audit_rule_api::{Group, Issue, Reach, Rule, RuleBook, Severity};
use url::Url;

/// A rule as this plugin writes it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Text {
    pub(crate) id: &'static str,
    pub(crate) group: Group,
    pub(crate) severity: Severity,
    pub(crate) reach: Reach,
    pub(crate) title: &'static str,
    pub(crate) why: &'static str,
    pub(crate) fix: &'static str,
}

impl Text {
    pub(crate) fn rule(&self) -> Rule {
        Rule {
            id: self.id.to_owned(),
            group: self.group,
            severity: self.severity,
            reach: self.reach,
            title: self.title.to_owned(),
            why: self.why.to_owned(),
            fix: self.fix.to_owned(),
        }
    }

    pub(crate) fn issue(&self, address: &Url, evidence: impl Into<String>) -> Issue {
        Issue {
            rule: self.id.to_owned(),
            severity: self.severity,
            address: address.clone(),
            part: None,
            evidence: evidence.into(),
            related: Vec::new(),
        }
    }
}

macro_rules! rules {
    ($($name:ident: $id:literal, $group:ident, $severity:ident, $reach:ident, $title:literal, $why:literal, $fix:literal;)*) => {
        $(
            pub(crate) const $name: Text = Text {
                id: $id,
                group: Group::$group,
                severity: Severity::$severity,
                reach: Reach::$reach,
                title: $title,
                why: $why,
                fix: $fix,
            };
        )*
        /// Every rule, in the order they are checked.
        pub(crate) const ALL: &[Text] = &[$($name),*];
    };
}

rules! {
    CLIENT_ERROR: "page-client-error", Answers, Error, Page,
        "The page answers with a client error.",
        "Visitors and search engines get an error instead of the page, and every link to it leads nowhere.",
        "Bring the page back, or redirect its address with a 301 to the page that replaced it, and change the links that lead here.";
    SERVER_ERROR: "page-server-error", Answers, Error, Page,
        "The page answers with a server error.",
        "Search engines drop pages that keep failing, and visitors leave.",
        "Look in the log of the server at the time of the crawl and fix the error. When it comes and goes, check the load of the server.";
    NO_ANSWER: "page-no-answer", Answers, Error, Page,
        "The page gives no answer.",
        "A page that cannot be reached is lost for visitors and for search engines.",
        "Check that the name of the host resolves, that the server takes connections in time and that its certificate is valid for this name.";
    ROBOTS_REFUSED: "page-robots-refused", Indexing, Notice, Page,
        "The rules for crawlers keep this linked page out.",
        "Search engines cannot read a page that robots.txt forbids, yet a link can still put its bare address in the results.",
        "If the page should be found, allow it in robots.txt. If not, stop linking to it, or allow crawling and mark it noindex.";
    REDIRECT_CHAIN: "redirect-chain", Redirects, Warning, Page,
        "The address redirects more than once.",
        "Every hop costs visitors time, and search engines follow only a few hops before they give up.",
        "Redirect the first address straight to the last one, and link to the last one.";
    REDIRECT_LOOP: "redirect-loop", Redirects, Error, Page,
        "The redirects lead back to where they started.",
        "Browsers stop with an error, and the page cannot be found at all.",
        "Change one redirect of the loop so that it leads to a page that answers.";
    REDIRECT_TOO_MANY: "redirect-too-many", Redirects, Error, Page,
        "The address redirects more often than a crawler follows.",
        "Search engines give up before they reach the page.",
        "Redirect the first address straight to the page that answers.";
    REDIRECT_BROKEN: "redirect-broken", Redirects, Error, Page,
        "A redirect names no address that can be read.",
        "Browsers and crawlers cannot follow it, so the page cannot be reached.",
        "Write a complete address in the Location header of the redirect.";
    REDIRECT_TEMPORARY: "redirect-temporary", Redirects, Notice, Page,
        "A redirect is temporary.",
        "Search engines keep the old address in their results while a redirect is temporary (302 or 307).",
        "Use 301 or 308 when the page moved for good.";
    REDIRECT_AWAY: "redirect-away", Redirects, Notice, Page,
        "The address redirects to another site.",
        "Visitors leave the site, and the crawl cannot check what is there.",
        "Make sure the redirect is meant. If the page moved within the site, redirect it there.";
    META_REFRESH: "meta-refresh", Redirects, Warning, Page,
        "The page sends visitors on with a refresh.",
        "A refresh is slower than a redirect, and search engines do not always treat it as one.",
        "Replace the refresh with a 301 redirect on the server.";
    NOINDEX: "noindex", Indexing, Notice, Page,
        "The page asks to stay out of search results.",
        "Search engines will not show it. That is right for private or thin pages, and a loss for any other.",
        "Remove noindex from the meta robots tag or the X-Robots-Tag header if the page should be found.";
    NOFOLLOW_PAGE: "nofollow-page", Indexing, Notice, Page,
        "The page asks crawlers not to follow its links.",
        "The pages it links to get no credit from it, and may be found later or not at all.",
        "Remove nofollow from the meta robots tag unless the links should not be followed.";
    CANONICAL_MISSING: "canonical-missing", Indexing, Notice, Page,
        "The page names no canonical address.",
        "When the same page is reachable under several addresses, search engines choose one themselves.",
        "Add a link with rel=\"canonical\" to the address the page should be found under, usually its own.";
    CANONICAL_SEVERAL: "canonical-several", Indexing, Error, Page,
        "The page names more than one canonical address.",
        "Search engines ignore canonical addresses that contradict each other.",
        "Keep one canonical link, in the head of the page or in the Link header, not both with different addresses.";
    CANONICAL_UNREADABLE: "canonical-unreadable", Indexing, Warning, Page,
        "The canonical address cannot be read.",
        "Search engines ignore a canonical link they cannot read.",
        "Write a complete address, with https:// and the host, in the canonical link.";
    CANONICAL_OTHER_SITE: "canonical-other-site", Indexing, Warning, Page,
        "The canonical address is on another site.",
        "The page hands its place in search results to the other site.",
        "Point the canonical link at this site, unless the page is a copy of the other one on purpose.";
    CANONICAL_ELSEWHERE: "canonical-elsewhere", Indexing, Notice, Page,
        "The page names another page as canonical.",
        "Search engines will show the other page instead of this one.",
        "That is right for copies and variants. Otherwise let the page name its own address.";
    TITLE_MISSING: "title-missing", Titles, Error, Page,
        "The page has no title.",
        "The title is the first line of a search result and the name of the tab. Without one, search engines make one up.",
        "Add a title element to the head of the page that says what the page is about.";
    TITLE_SEVERAL: "title-several", Titles, Warning, Page,
        "The page has more than one title.",
        "Search engines take one of them, and not always the right one.",
        "Keep one title element in the head of the page.";
    TITLE_LONG: "title-too-long", Titles, Warning, Page,
        "The title is longer than 60 characters.",
        "Search results cut long titles, so their end is not seen.",
        "Shorten the title to 60 characters, with the most important words first.";
    TITLE_SHORT: "title-too-short", Titles, Notice, Page,
        "The title is shorter than 15 characters.",
        "A short title says little about the page and misses words people search for.",
        "Describe the page in the title with a few more words.";
    DESCRIPTION_MISSING: "description-missing", Descriptions, Warning, Page,
        "The page has no description.",
        "Search engines take some text of the page for the snippet, which may not be the best summary.",
        "Add a meta description that sums up the page in one or two sentences.";
    DESCRIPTION_SEVERAL: "description-several", Descriptions, Warning, Page,
        "The page has more than one description.",
        "Search engines take one of them, and not always the right one.",
        "Keep one meta description in the head of the page.";
    DESCRIPTION_LONG: "description-too-long", Descriptions, Notice, Page,
        "The description is longer than 160 characters.",
        "Search results cut long descriptions.",
        "Shorten the description to 160 characters.";
    DESCRIPTION_SHORT: "description-too-short", Descriptions, Notice, Page,
        "The description is shorter than 50 characters.",
        "A short description leaves room unused that could persuade people to click.",
        "Write one or two full sentences about the page.";
    H1_MISSING: "h1-missing", Headings, Warning, Page,
        "The page has no main heading.",
        "The main heading tells visitors and search engines what the page is about.",
        "Add one h1 heading at the top of the main content.";
    H1_SEVERAL: "h1-several", Headings, Notice, Page,
        "The page has more than one main heading.",
        "Several h1 headings make it harder to tell what the page is mainly about.",
        "Keep one h1 heading and turn the others into h2.";
    HEADING_SKIPPED: "heading-skipped", Headings, Notice, Page,
        "A heading skips a level.",
        "Screen readers and search engines read the outline of a page from its heading levels.",
        "Use heading levels in order: an h3 follows an h2, not an h1.";
    HEADING_EMPTY: "heading-empty", Headings, Notice, Page,
        "A heading has no text.",
        "An empty heading breaks the outline of the page for screen readers.",
        "Give the heading a text, or use another element if it is only for looks.";
    CONTENT_THIN: "content-thin", Content, Warning, Page,
        "The page has fewer than 200 words of text.",
        "Pages with little text rarely answer a search well, and search engines may leave them out.",
        "Add text that helps visitors, or merge the page with a related one and redirect it.";
    LANGUAGE_MISSING: "language-missing", Content, Notice, Page,
        "The page does not say its language.",
        "Screen readers and translation tools guess the language and can read the page wrong.",
        "Add the lang attribute to the html element, such as lang=\"en\".";
    CHARSET_MISSING: "charset-missing", Content, Notice, Page,
        "The page does not name its character set.",
        "Browsers guess the character set and can show letters wrong.",
        "Name it in the Content-Type header, or with <meta charset=\"utf-8\"> at the start of the head.";
    LINK_WITHOUT_TEXT: "link-without-text", Links, Warning, Page,
        "Links have no text.",
        "Visitors with screen readers do not know where such a link leads, and search engines learn nothing from it.",
        "Give each link a text, or an aria-label, or a description on the image inside it.";
    LINK_UNREADABLE: "link-unreadable", Links, Warning, Page,
        "Links name an address that cannot be read.",
        "Nobody can follow these links.",
        "Write complete, correct addresses in the href of these links.";
    LINKS_TOO_MANY: "links-too-many", Links, Notice, Page,
        "The page has more than 1,000 links.",
        "So many links dilute the weight each one passes on, and visitors do not find their way.",
        "Keep the links that help visitors, and split long lists over several pages.";
    LINKS_NOFOLLOW_INSIDE: "links-nofollow-inside", Links, Notice, Page,
        "Links to pages of the site are marked nofollow.",
        "The pages they lead to get no credit from them, and may be found later or not at all.",
        "Remove rel=\"nofollow\" from links within the site.";
    DEAD_END: "page-dead-end", Links, Notice, Page,
        "The page links to no other page of the site.",
        "Visitors and crawlers who arrive here cannot go on.",
        "Link to related pages, or at least to the start page.";
    PAGE_DEEP: "page-deep", Links, Notice, Page,
        "The page is more than four links away from the start.",
        "Deep pages are found late by search engines and seldom by visitors.",
        "Link to the page from a page closer to the start, or from the navigation.";
    IMAGE_WITHOUT_DESCRIPTION: "image-without-description", Images, Warning, Page,
        "Images have no description.",
        "Screen readers cannot say what the image shows, and image search cannot find it.",
        "Describe each image in its alt attribute. An image that is only for looks gets alt=\"\".";
    IMAGE_WITHOUT_SIZE: "image-without-size", Images, Notice, Page,
        "Images do not name their width and height.",
        "The page jumps while it loads, which annoys visitors and lowers the measure of its stability.",
        "Add width and height to each img element.";
    STRUCTURED_BROKEN: "structured-data-broken", Data, Error, Page,
        "A block of data for machines cannot be read.",
        "Search engines skip data they cannot read, so the page loses its rich results.",
        "Fix the JSON of the block, for example a missing comma or quote.";
    SHARING_MISSING: "sharing-missing", Data, Notice, Page,
        "The page has no complete preview for sharing.",
        "When the page is shared, networks show a poor preview without a title, a description or a picture.",
        "Add the meta tags og:title, og:description and og:image.";
    HREFLANG_INVALID: "hreflang-invalid", Languages, Warning, Page,
        "A page in another language names a language code that does not exist.",
        "Search engines ignore a language they cannot read.",
        "Use codes such as en, de-AT or x-default.";
    HREFLANG_NO_SELF: "hreflang-no-self", Languages, Warning, Page,
        "The page names its pages in other languages, but not itself.",
        "Search engines expect the list of languages to name the page too.",
        "Add a link with rel=\"alternate\" and the page's own language that leads to its own address.";
    PAGE_SLOW: "page-slow", Speed, Warning, Page,
        "The page took more than one second to answer.",
        "Visitors wait, and search engines read fewer pages of a slow site.",
        "Find what the server does before it answers: queries, calls to other services, a missing cache.";
    PAGE_HEAVY: "page-heavy", Speed, Warning, Page,
        "The HTML of the page is larger than 1 MB.",
        "Large pages load slowly, above all on phones.",
        "Move data out of the HTML, load long lists in parts, and remove what is not shown.";
    NOT_SECURE: "page-not-secure", Experience, Warning, Page,
        "The page is not served over HTTPS.",
        "Browsers mark the page as not secure, and what visitors send can be read on the way.",
        "Serve the site over HTTPS and redirect every http address to it.";
    MIXED_CONTENT: "mixed-content", Experience, Error, Page,
        "A secure page loads files over plain HTTP.",
        "Browsers block these files or warn visitors, so parts of the page break.",
        "Load every file of the page over https.";
    VIEWPORT_MISSING: "viewport-missing", Experience, Warning, Page,
        "The page does not set a viewport for phones.",
        "Phones show the page as a small desktop page that visitors have to zoom.",
        "Add <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"> to the head.";
    ADDRESS_LONG: "address-long", Experience, Notice, Page,
        "The address is longer than 115 characters.",
        "Long addresses are hard to share and are cut in search results.",
        "Use a shorter address with a few words, and redirect the long one.";
    TITLE_DUPLICATE: "title-duplicate", Titles, Warning, Site,
        "Several pages have the same title.",
        "Search engines cannot tell these pages apart, and visitors cannot choose between them.",
        "Give each page a title of its own.";
    DESCRIPTION_DUPLICATE: "description-duplicate", Descriptions, Notice, Site,
        "Several pages have the same description.",
        "The snippets of these pages look the same in search results.",
        "Write a description of its own for each page.";
    CONTENT_DUPLICATE: "content-duplicate", Content, Warning, Site,
        "Several pages have the same text.",
        "Search engines show one of them and leave the others out.",
        "Merge the pages, or let the copies name the original as their canonical address.";
    CONTENT_NEAR_DUPLICATE: "content-near-duplicate", Content, Notice, Site,
        "Several pages have nearly the same text.",
        "Pages that differ in a few words compete for the same searches.",
        "Make each page say something of its own, or merge them.";
    ORPHAN: "page-orphan", Links, Warning, Site,
        "No link of the site leads to the page.",
        "Visitors cannot find the page, and search engines value it little.",
        "Link to the page from related pages, or remove it from the sitemap if it is gone.";
    LINK_BROKEN: "link-broken", Links, Error, Site,
        "A link leads to a page that does not work.",
        "Visitors land on an error, and crawlers waste their time.",
        "Point the link at a page that works, or bring the page back.";
    LINK_TO_REDIRECT: "link-to-redirect", Links, Notice, Site,
        "A link leads to an address that redirects.",
        "Every redirect costs time, and the link passes on less.",
        "Point the link straight at the page the redirect leads to.";
    ONE_LINK: "page-one-link", Links, Notice, Site,
        "Only one link of the site leads to the page.",
        "A page with few links in is found late and valued little.",
        "Link to the page from more related pages.";
    CANONICAL_BROKEN: "canonical-broken", Indexing, Error, Site,
        "The canonical address leads to a page that does not work.",
        "Search engines ignore the canonical link, or drop the page.",
        "Point the canonical link at a page that answers 200.";
    CANONICAL_TO_REDIRECT: "canonical-to-redirect", Indexing, Warning, Site,
        "The canonical address redirects.",
        "Search engines have to guess which address is meant.",
        "Point the canonical link at the address the redirect leads to.";
    CANONICAL_TO_NOINDEX: "canonical-to-noindex", Indexing, Warning, Site,
        "The canonical address leads to a page that asks to stay out of search results.",
        "The page and its canonical page say opposite things, so neither may be shown.",
        "Point the canonical link at a page that may be shown, or remove noindex from that page.";
    CANONICAL_CHAIN: "canonical-chain", Indexing, Warning, Site,
        "The canonical page names yet another canonical address.",
        "Search engines may not follow the chain to its end.",
        "Point the canonical link straight at the last page of the chain.";
    HREFLANG_NO_RETURN: "hreflang-no-return", Languages, Warning, Site,
        "A page in another language does not name this page in return.",
        "Search engines ignore languages that are named on one side only.",
        "Let every page of the set name all the others, itself included.";
    HREFLANG_BROKEN: "hreflang-broken", Languages, Error, Site,
        "A page in another language does not work.",
        "Visitors of that language land on an error.",
        "Point the alternate link at a page that answers 200.";
    SITEMAP_BROKEN_PAGE: "sitemap-broken-page", Sitemaps, Error, Site,
        "The sitemap names a page that does not work.",
        "Search engines waste their time on it and trust the sitemap less.",
        "Remove the page from the sitemap, or bring it back.";
    SITEMAP_REDIRECT: "sitemap-redirect", Sitemaps, Warning, Site,
        "The sitemap names an address that redirects.",
        "A sitemap should name only the addresses that are meant to be found.",
        "Name the address the redirect leads to instead.";
    SITEMAP_NOT_INDEXABLE: "sitemap-not-indexable", Sitemaps, Warning, Site,
        "The sitemap names a page that may not be shown in search results.",
        "The sitemap says the page should be found, the page says it should not.",
        "Remove the page from the sitemap, or let it be found.";
    SITEMAP_MISSING_PAGE: "sitemap-missing-page", Sitemaps, Notice, Site,
        "The page is not in the sitemap.",
        "Search engines find pages in the sitemap sooner than through links.",
        "Add the page to the sitemap.";
    SITEMAP_NONE: "sitemap-none", Sitemaps, Notice, Site,
        "The site has no sitemap.",
        "Search engines find new and deep pages later without one.",
        "Publish a sitemap and name it in robots.txt.";
    SITEMAP_UNREADABLE: "sitemap-unreadable", Sitemaps, Error, Site,
        "A sitemap cannot be read.",
        "Search engines skip a sitemap they cannot read.",
        "Fix the sitemap so that it answers 200 with valid XML of at most 50,000 addresses and 50 MB.";
    ROBOTS_MISSING: "robots-missing", Sitemaps, Notice, Site,
        "The site has no robots.txt.",
        "Crawlers may read every page, and the file cannot name the sitemap.",
        "Publish a robots.txt, at least with the address of the sitemap.";
    ROBOTS_UNREACHABLE: "robots-unreachable", Sitemaps, Error, Site,
        "robots.txt gives no answer or a server error.",
        "Search engines stop reading a site whose rules they cannot read.",
        "Make robots.txt answer 200, or 404 when there are no rules.";
    ROBOTS_NO_SITEMAP: "robots-no-sitemap", Sitemaps, Notice, Site,
        "robots.txt names no sitemap.",
        "Crawlers find the sitemap sooner when robots.txt names it.",
        "Add a line Sitemap: with the full address of the sitemap.";
}

/// Every rule of this plugin.
pub(crate) fn book() -> RuleBook {
    RuleBook {
        rules: ALL.iter().map(Text::rule).collect(),
    }
}

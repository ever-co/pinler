// SPDX-License-Identifier: Apache-2.0
//! The 300 made-up posts of the module of signals. Somebody who did not know the rules wrote them. At the first run 9 of
//! the 228 persons stayed; the rules and first names that were added then find them all.

#![allow(clippy::expect_used, reason = "a test stops at a post it cannot read")]

use std::collections::BTreeMap;

use ever_pinler_text_rules::persons::without_persons;

/// A post in its language with its persons and what has to be left of it.
struct Post {
    language: String,
    text: String,
    gone: Vec<String>,
    left: String,
}

fn posts() -> Vec<Post> {
    let posts = include_str!("../../../modules/signals/tests/posts.json");
    let posts: Vec<serde_json::Value> = serde_json::from_str(posts).expect("the posts");
    let text = |post: &serde_json::Value, name: &str| post[name].as_str().expect(name).to_owned();
    posts
        .iter()
        .map(|post| {
            let gone = post["gone"].as_array().expect("the persons");
            let gone = gone.iter().map(|person| person.as_str().expect("a person"));
            Post {
                language: text(post, "language"),
                text: text(post, "text"),
                gone: gone.map(str::to_owned).collect(),
                left: text(post, "left"),
            }
        })
        .collect()
}

#[test]
fn most_posts_lose_their_persons_and_the_others_stay_as_they_are() {
    let posts = posts();
    assert_eq!(posts.len(), 300);
    let mut counts: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    let mut lines = Vec::new();
    for post in &posts {
        let left = without_persons(&post.text, &[]);
        let count = counts.entry(&post.language).or_default();
        count[0] += post.gone.len();
        let missed = post
            .gone
            .iter()
            .filter(|person| left.contains(*person))
            .count();
        count[1] += missed;
        let is_too_much = missed == 0 && left != post.left;
        count[if post.gone.is_empty() { 3 } else { 2 }] += usize::from(is_too_much);
        if left != post.left {
            lines.push(format!(
                "{} {missed} {left}\n     {}",
                post.language, post.left
            ));
        }
    }
    // Persons; persons that stay; posts that lose a title or `von Forno` with the name; posts without a person that lose
    // the address of a company.
    let right = BTreeMap::from([
        ("de", [76, 0, 8, 4]),
        ("en", [76, 0, 4, 4]),
        ("pt", [76, 0, 8, 4]),
    ]);
    assert_eq!(counts, right, "\n{}", lines.join("\n"));
}

// SPDX-License-Identifier: Apache-2.0
//! The limits are the old ones, and none of them is missing.

use ever_pinler_text_rules::limits::{
    buyer_questions, content, outreach, pitch, press_release, prospects,
};
use serde_json::{Value, json};

#[test]
fn are_those_of_the_old_code() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../tests/golden/text-rules/limits.json"
    );
    let old: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let new = json!({
        "pitch": {
            "subject": pitch::SUBJECT, "body": pitch::BODY, "recipientName": pitch::RECIPIENT_NAME,
            "senderName": pitch::SENDER_NAME, "company": pitch::COMPANY,
            "postalAddress": pitch::POSTAL_ADDRESS, "optOut": pitch::OPT_OUT,
            "skipReason": pitch::SKIP_REASON, "note": pitch::NOTE, "pageText": pitch::PAGE_TEXT,
            "mailto": pitch::MAILTO, "longWords": pitch::LONG_WORDS,
        },
        "outreach": { "replyText": outreach::REPLY_TEXT, "note": outreach::NOTE },
        "prospects": {
            "imports": prospects::IMPORTS, "note": prospects::NOTE,
            "skipReason": prospects::SKIP_REASON, "languages": prospects::LANGUAGES,
            "blockedDomains": prospects::BLOCKED_DOMAINS,
        },
        "buyerQuestions": {
            "questions": buyer_questions::QUESTIONS,
            "questionLength": buyer_questions::QUESTION_LENGTH,
            "competitors": buyer_questions::COMPETITORS,
            "suggestions": buyer_questions::SUGGESTIONS,
            "defaultSuggestions": buyer_questions::DEFAULT_SUGGESTIONS,
        },
        "pressRelease": {
            "headline": press_release::HEADLINE, "subheading": press_release::SUBHEADING,
            "city": press_release::CITY, "body": press_release::BODY, "quotes": press_release::QUOTES,
            "quoteText": press_release::QUOTE_TEXT, "speaker": press_release::SPEAKER,
            "role": press_release::ROLE, "evidence": press_release::EVIDENCE,
            "about": press_release::ABOUT, "contactName": press_release::CONTACT_NAME,
            "perProject": press_release::PER_PROJECT,
        },
        "content": {
            "headline": content::HEADLINE, "brief": content::BRIEF, "slug": content::SLUG,
            "openHeadlines": content::OPEN_HEADLINES,
        },
    });
    assert_eq!(new, old);
}

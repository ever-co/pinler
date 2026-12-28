// SPDX-License-Identifier: Apache-2.0
use ever_pinler_core::secret::Secret;
use ever_pinler_test_utils::TEST_NOW;
use serde_json::json;

use super::*;

fn keys() -> DerivedKeys {
    let secret = Secret::new("made-up-sign-in-secret-of-the-tests-00");
    DerivedKeys::new(&secret).expect("keys")
}

/// A proof of the calculation with at least this many zero bits in front, found by counting.
fn solve(challenge: &str, bits: u32) -> String {
    let base36 = |mut number: u64| {
        let mut signs = Vec::new();
        loop {
            let sign = char::from_digit(u32::try_from(number % 36).expect("a sign"), 36);
            signs.push(sign.expect("a sign"));
            number /= 36;
            if number == 0 {
                break;
            }
        }
        signs.iter().rev().collect::<String>()
    };
    let solves = |proof: &String| {
        let digest = Sha256::digest(format!("{challenge}:{proof}"));
        leading_zero_bits(&digest) >= bits
    };
    (0..u64::MAX).map(base36).find(solves).expect("a proof")
}

fn sent(challenge: &str, proof: &Value) -> Map<String, Value> {
    let body = json!({"challenge": challenge, "proof": proof});
    body.as_object().cloned().expect("members")
}

fn message(refused: Result<Vec<u8>, Problem>) -> String {
    refused.expect_err("a refusal").message
}

#[test]
fn zero_bits_are_counted_up_to_the_first_one() {
    assert_eq!(leading_zero_bits(&[0x80]), 0);
    assert_eq!(leading_zero_bits(&[0x01]), 7);
    assert_eq!(leading_zero_bits(&[0x00, 0x0f]), 12);
    assert_eq!(leading_zero_bits(&[0x00, 0x00, 0x01]), 23);
    assert_eq!(leading_zero_bits(&[0; 32]), 256);
}

/// The recorded case "a visitor starts: the calculation" of `start/start.json`: version, end in milliseconds, 32 signs
/// of hex and 43 of the signature.
#[test]
fn a_calculation_is_written_as_before() {
    let challenge = calculation(&keys(), TEST_NOW, [0xab; 16]);
    let ends = (TEST_NOW + Duration::minutes(5)).unix_timestamp_nanos() / 1_000_000;
    let start = format!("v1.{ends}.{}.", "ab".repeat(16));
    assert!(challenge.starts_with(&start), "{challenge}");
    let signature = challenge.trim_start_matches(&start);
    assert_eq!(signature.len(), 43);
    let rule = CALCULATION.as_ref().expect("the rule");
    assert!(rule.is_match(&challenge));
}

/// The recorded cases of `start/start.json`: a solved calculation counts until the moment of its end.
#[test]
fn a_solved_calculation_counts_for_five_minutes() {
    let keys = keys();
    let challenge = calculation(&keys, TEST_NOW, [7; 16]);
    let proof = solve(&challenge, 8);
    let solved_at = |seconds: i64| {
        let at = TEST_NOW + Duration::seconds(seconds);
        solved(&keys, 8, &sent(&challenge, &json!(proof)), at)
    };
    assert_eq!(solved_at(1), Ok(vec![7; 16]));
    assert_eq!(
        solved_at(300),
        Ok(vec![7; 16]),
        "at the end it still counts"
    );
    let ended = "This start link expired. Start again from the home page.";
    assert_eq!(message(solved_at(301)), ended);
}

/// The recorded refusals of `start/start.json`, in the order the old server checked.
#[test]
fn a_calculation_is_refused_as_before() {
    let keys = keys();
    let challenge = calculation(&keys, TEST_NOW, [9; 16]);
    let again = "Start again from the home page.";
    let ended = "This start link expired. Start again from the home page.";
    let check = |body: Map<String, Value>| message(solved(&keys, 16, &body, TEST_NOW));
    assert_eq!(check(sent(&challenge, &json!("ABC"))), again);
    assert_eq!(check(sent(&challenge, &json!("a".repeat(33)))), again);
    assert_eq!(check(sent(&challenge, &json!(42))), again);
    let no_challenge = json!({"proof": "abc"})
        .as_object()
        .cloned()
        .expect("members");
    assert_eq!(check(no_challenge), again);
    let mut forged = challenge.clone();
    forged.replace_range(challenge.len() - 4.., "AAAA");
    assert_eq!(check(sent(&forged, &json!("abc"))), ended);
    let short = (0..u32::MAX)
        .map(|number| number.to_string())
        .find(|proof| {
            let digest = Sha256::digest(format!("{challenge}:{proof}"));
            leading_zero_bits(&digest) == 0
        })
        .expect("a proof that falls short");
    assert_eq!(check(sent(&challenge, &json!(short))), again);
    let of_another_server = {
        let secret = Secret::new("another-made-up-secret-of-the-tests-00");
        let other = DerivedKeys::new(&secret).expect("keys");
        calculation(&other, TEST_NOW, [9; 16])
    };
    assert_eq!(check(sent(&of_another_server, &json!("abc"))), ended);
}

/// A body with a member of another name, or no object, is unreadable; members that are missing are refused later.
#[test]
fn a_start_carries_a_challenge_and_a_proof_only() {
    let mut headers = HeaderMap::new();
    headers.insert("content-type", "application/json".parse().expect("a value"));
    let read = |body: &str| {
        members(&headers, &Bytes::from(body.to_owned())).map_err(|problem| problem.message)
    };
    let unreadable = Err("Invalid start request.".to_owned());
    assert_eq!(
        read(r#"{"challenge":"x","proof":"y","name":"Visitor"}"#),
        unreadable
    );
    assert_eq!(read("[]"), unreadable);
    assert!(read(r#"{"proof":"abc"}"#).is_ok());
    assert!(read("{}").is_ok());
    let plain = members(&HeaderMap::new(), &Bytes::from_static(b"{}"));
    assert_eq!(plain.map_err(|problem| problem.message), unreadable);
}

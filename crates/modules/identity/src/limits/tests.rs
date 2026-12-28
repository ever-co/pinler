// SPDX-License-Identifier: Apache-2.0

use ever_pinler_core::secret::Secret;
use ever_pinler_db::Db;
use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::TEST_NOW;

use super::*;
use crate::IdentityModule;

struct Bench {
    _database: TestDatabase,
    db: Db,
    keys: DerivedKeys,
}

impl Bench {
    async fn new() -> Self {
        let database = TestDatabase::migrated(IdentityModule.migrations()).await;
        let db = database.app_as(Role::Owner).await;
        let secret = Secret::new("made-up-sign-in-secret-of-the-tests-00");
        let keys = DerivedKeys::new(&secret).expect("keys");
        Self {
            _database: database,
            db,
            keys,
        }
    }

    /// The seconds to wait, or none, for a call this many seconds after the first one of the test.
    async fn call(&self, network: &str, path: &str, second: i64) -> Option<u64> {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let at = TEST_NOW + Duration::seconds(second);
        let answer = count(&txn, &self.keys, network, path, at).await;
        txn.commit().await.expect("what was done is kept");
        answer.expect("an answer")
    }
}

const SIGN_IN_PATH: &str = "/sign-in/email";

/// The recorded cases "sign-in 1 within 10 seconds from one network" to "another network is not counted with it", and
/// those of one IPv6 network (`tests/golden/identity/limits.json`).
#[tokio::test]
async fn the_fourth_sign_in_within_ten_seconds_waits() {
    let bench = Bench::new().await;
    for second in 0..3 {
        assert_eq!(bench.call("198.18.0.1", SIGN_IN_PATH, second).await, None);
    }
    assert_eq!(bench.call("198.18.0.1", SIGN_IN_PATH, 3).await, Some(9));
    assert_eq!(
        bench.call("198.18.0.2", SIGN_IN_PATH, 4).await,
        None,
        "another network"
    );
    let network = "2001:db8:0:1::/64";
    for second in 5..8 {
        assert_eq!(bench.call(network, SIGN_IN_PATH, second).await, None);
    }
    assert_eq!(bench.call(network, SIGN_IN_PATH, 8).await, Some(9));
    assert_eq!(
        bench.call("198.18.0.1", "/sign-out", 3).await,
        None,
        "another path"
    );
}

/// The recorded case "a caller who tries every 9 seconds": the window runs from the last call let through.
#[tokio::test]
async fn a_window_runs_from_the_last_call_let_through() {
    let bench = Bench::new().await;
    for second in [0, 9, 18] {
        assert_eq!(bench.call("198.18.0.3", SIGN_IN_PATH, second).await, None);
    }
    assert_eq!(bench.call("198.18.0.3", SIGN_IN_PATH, 27).await, Some(1));
    assert_eq!(
        bench.call("198.18.0.3", SIGN_IN_PATH, 28).await,
        Some(1),
        "at the moment of its end the window still holds"
    );
    assert_eq!(
        bench.call("198.18.0.3", SIGN_IN_PATH, 29).await,
        None,
        "after the window a new count"
    );
}

/// The recorded cases of resets and mail links: 3 and 5 in a minute, and a new count after it.
#[tokio::test]
async fn resets_and_mail_links_count_by_the_minute() {
    let bench = Bench::new().await;
    for second in 0..3 {
        assert_eq!(
            bench
                .call("198.18.0.5", "/request-password-reset", second)
                .await,
            None
        );
    }
    assert_eq!(
        bench.call("198.18.0.5", "/request-password-reset", 3).await,
        Some(59)
    );
    for second in 0..5 {
        assert_eq!(
            bench
                .call("198.18.0.6", "/sign-in/magic-link", second)
                .await,
            None
        );
    }
    assert_eq!(
        bench.call("198.18.0.6", "/sign-in/magic-link", 5).await,
        Some(59)
    );
    assert_eq!(
        bench.call("198.18.0.6", "/sign-in/magic-link", 67).await,
        None
    );
    assert_eq!(window_of("/magic-link/verify"), MAIL_LINK);
    assert_eq!(window_of("/error"), ANY);
    assert_eq!(window_of("/sign-up/email"), SIGN_IN);
}

/// Two servers count together: of calls at the same moment, as many get through as the window holds.
#[tokio::test]
async fn calls_at_the_same_moment_are_counted_together() {
    let bench = Bench::new().await;
    let calls = (0..10).map(|_| bench.call("198.18.0.9", SIGN_IN_PATH, 0));
    let answers = futures_util::future::join_all(calls).await;
    let let_through = answers.iter().filter(|answer| answer.is_none()).count();
    assert_eq!(let_through, 3, "{answers:?}");
}

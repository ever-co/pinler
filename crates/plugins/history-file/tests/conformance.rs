// SPDX-License-Identifier: Apache-2.0
//! The export source keeps the rules of a source of stored answers.
use std::sync::Arc;

use ever_pinler_answer_history_api::AnswerHistory;
use ever_pinler_answer_history_api::testing::conformance::{self, Bench};
use ever_pinler_plugin_history_file::{ExportFile, FileHistory, SAMPLE};

struct Sample(FileHistory);

impl Bench for Sample {
    fn history(&self) -> Arc<dyn AnswerHistory> {
        Arc::new(self.0.clone())
    }

    fn project(&self) -> String {
        "salon-project".to_owned()
    }

    fn empty_project(&self) -> String {
        "no-such-project".to_owned()
    }
}

#[tokio::test]
async fn the_export_source_keeps_the_rules_of_a_source() {
    let file = ExportFile::read(SAMPLE).expect("the sample of the crate");
    conformance::history(&Sample(FileHistory::new(file))).await;
}

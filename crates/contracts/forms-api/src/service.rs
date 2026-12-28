// SPDX-License-Identifier: Apache-2.0
//! `forms.answers@1`.

use ever_pinler_core::contract;
use ever_pinler_core::problem::Problem;

use crate::answer::{FormAnswer, ReadAnswers};
use crate::figures::{AskFigures, FormFigures};
use crate::form::{Form, ListForms, OpenForm, WhereToJoin};

contract! {
    /// The forms of a project and what came in with them.
    pub trait FormAnswers = "forms.answers" @ 1, Service {
        /// The forms of a project, the newest first, at most [`MAX_FORMS`](crate::MAX_FORMS). A project of another
        /// workspace has none.
        fn forms(ListForms) -> Vec<Form> as "forms", resend Safe;
        /// These answers, in the order in which they were asked for. One that is gone, looks like spam or was a test is
        /// left out.
        fn read(ReadAnswers) -> Vec<FormAnswer> as "read", resend Safe;
        /// The figures of these forms, one for each and in their order.
        fn figures(AskFigures) -> Result<Vec<FormFigures>, Problem> as "figures", resend Safe;
        /// The open form that lets people join an audience, the newest of several, or nothing.
        fn open_for(WhereToJoin) -> Option<OpenForm> as "open-for", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;
    use crate::{MAX_ANSWERS, at_most, form_not_found};

    #[test]
    fn every_method_can_be_asked_again() {
        let operations = <dyn FormAnswers as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = ["forms", "read", "figures", "open-for"];
        assert_eq!(marks, expected.map(|name| (name, Resend::Safe, false)));
        let name = <dyn FormAnswers as Contract>::CONTRACT.to_string();
        assert_eq!(name, "forms.answers@1");
    }

    #[test]
    fn a_call_names_no_more_than_it_answers() {
        assert!(at_most(MAX_ANSWERS, MAX_ANSWERS).is_ok());
        let refused = at_most(MAX_ANSWERS + 1, MAX_ANSWERS).map_err(|error| error.code);
        assert_eq!(
            refused.map_err(|code| code.to_string()),
            Err("too_many".to_owned())
        );
        assert_eq!(form_not_found().status, 404);
    }
}

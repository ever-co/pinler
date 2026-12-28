// SPDX-License-Identifier: Apache-2.0
//! The work around the answers: what is to be read again, the digests of opportunities, comments, share of voice
//! reports, and how well each version of the judge did on the labelled set.

/// A source of answers asked before that a project imports from, and where its import stands.
pub(crate) mod import {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_imports")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        /// The plugin that reads the source.
        pub(crate) plugin_id: String,
        /// The project as the source names it.
        pub(crate) source_project: String,
        /// Where the next read starts: the page the last read ended on, or the start.
        pub(crate) cursor: Option<String>,
        /// The answers it kept.
        pub(crate) imported: i64,
        /// When the source was last read to its end.
        pub(crate) read_at: Option<OffsetDateTime>,
        /// The code of the failure of the last read, while the source fails.
        pub(crate) failure: Option<String>,
        pub(crate) failed_at: Option<OffsetDateTime>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A deletion of what a project tracked. The row stays: the month it ran in still counts what the deleted samples cost.
pub(crate) mod deletion {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_deletions")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        /// When its last row was gone.
        pub(crate) ended_at: Option<OffsetDateTime>,
        /// The prompts and the answers there were when it began.
        pub(crate) prompts: i64,
        pub(crate) answers: i64,
        /// The first day of the month it began in, and what its samples of that month cost, in millionths of a US dollar.
        pub(crate) month: Date,
        pub(crate) spent_micros: i64,
        /// The day in UTC it began on, and how many of its samples were asked that day.
        pub(crate) day: Date,
        pub(crate) asked: i64,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// An answer to read again, because something it was read with changed.
pub(crate) mod rebuild {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_rebuilds")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) answer_id: Uuid,
        pub(crate) reason: String,
        /// 0 for new answers, 1 for the last 30 days, 2 for older ones.
        pub(crate) priority: i32,
        /// The revision of the brand it was asked for, so an older request gives way to a newer one.
        pub(crate) stamp: i64,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A digest of what a project could do, made from its figures.
pub(crate) mod opportunity {
    #![expect(
        clippy::struct_field_names,
        reason = "every entity is called Model, and this column names the model that wrote the row"
    )]

    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_opportunities")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) made_at: OffsetDateTime,
        pub(crate) language: String,
        pub(crate) model: Option<String>,
        pub(crate) summary: String,
        pub(crate) risks: Option<String>,
        /// What it cost, in millionths of a US dollar.
        pub(crate) price: Option<i64>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// One thing to do of a digest, with the prompts and pages it rests on.
pub(crate) mod opportunity_item {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::ItemState;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_opportunity_items")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) opportunity_id: Uuid,
        pub(crate) kind: String,
        pub(crate) title: String,
        pub(crate) body: String,
        pub(crate) prompt_ids: Vec<Uuid>,
        pub(crate) page_keys: Vec<String>,
        /// The action it became.
        pub(crate) action_id: Option<Uuid>,
        pub(crate) state: ItemState,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A comment on a prompt, an answer, a company, a page or an item, with whom it is for and by when.
pub(crate) mod comment {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_comments")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) subject_kind: String,
        /// The id of the subject, or the key of a page.
        pub(crate) subject_id: String,
        /// The person or the key; nil where the installation has no accounts.
        pub(crate) author_id: Uuid,
        pub(crate) author_is_key: bool,
        pub(crate) body: String,
        pub(crate) assignee_id: Option<Uuid>,
        pub(crate) due_on: Option<Date>,
        pub(crate) done_at: Option<OffsetDateTime>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A share of voice report for any brand, made in phases.
pub(crate) mod report {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::ReportState;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_reports")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        /// The project it was made from, when there is one.
        pub(crate) project_id: Option<Uuid>,
        pub(crate) brand_name: String,
        pub(crate) website: String,
        pub(crate) state: ReportState,
        pub(crate) phase: Option<String>,
        /// From 0 to 100.
        pub(crate) progress: i32,
        /// The digest of the key of its shared link; the key itself is never kept.
        pub(crate) share_key_hash: Option<String>,
        pub(crate) result: Option<Json>,
        /// What it cost, in millionths of a US dollar.
        pub(crate) price: Option<i64>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// How one version of the judge did on one version of the labelled set. It belongs to the installation.
/// The daily test question on one route, asked with the operator's account and paid by the operator.
pub(crate) mod route_test {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_route_tests")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) plugin_id: String,
        pub(crate) route: String,
        pub(crate) asked_at: OffsetDateTime,
        /// `answered`, `refused`, `empty`, `queued` or `failed`.
        pub(crate) outcome: String,
        /// From the question to the answer, when one came.
        pub(crate) seconds: Option<i32>,
        /// The code of the error, when it failed.
        pub(crate) code: Option<String>,
        /// What the supplier reported it charged the operator, in millionths of a US dollar.
        pub(crate) reported_micros: Option<i64>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub(crate) mod judge_report {
    #![expect(
        clippy::struct_field_names,
        reason = "every entity is called Model, and this column names the model that wrote the row"
    )]

    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_judge_reports")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) judge_version: String,
        pub(crate) set_version: String,
        pub(crate) results: Json,
        pub(crate) run_at: OffsetDateTime,
        pub(crate) model: Option<String>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// One call of this module to a language model: the module's own ledger, and what the daily caps count.
pub(crate) mod model_call {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    use crate::tables::kinds::{CallKind, CallOutcome};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_model_calls")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) kind: CallKind,
        /// The day in UTC the call was made.
        pub(crate) day: Date,
        /// The plugin that carried it.
        pub(crate) plugin_id: String,
        /// The model the service says answered.
        pub(crate) answered_by: Option<String>,
        pub(crate) input_tokens: Option<i64>,
        pub(crate) output_tokens: Option<i64>,
        /// What it cost in millionths of the currency, where the price is known.
        pub(crate) price_micros: Option<i64>,
        pub(crate) outcome: CallOutcome,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A run of set-up research and the draft it gave.
pub(crate) mod setup_run {
    #![expect(
        clippy::struct_field_names,
        reason = "the model a person chose is a column"
    )]

    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::SetupState;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_setup_runs")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) state: SetupState,
        /// The plugin of the model the person chose.
        pub(crate) plugin_id: String,
        /// The model of that plugin, when the person named one.
        pub(crate) chosen_model: Option<String>,
        /// The model's own words when it refused, or why the run failed.
        pub(crate) message: Option<String>,
        pub(crate) draft: Option<Json>,
        pub(crate) call_id: Option<Uuid>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

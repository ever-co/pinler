// SPDX-License-Identifier: Apache-2.0
//! The samples planned, the answers kept exactly as they came, and what came with them: the searches behind them, the
//! sponsored blocks and product cards inside them, the pages they cite, and those pages as read.

/// A sample planned for one prompt on one engine at one time.
pub(crate) mod slot {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::{Mode, SkipReason, SlotState};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_slots")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) prompt_id: Uuid,
        pub(crate) engine_id: Uuid,
        pub(crate) country: String,
        pub(crate) language: String,
        pub(crate) due_at: OffsetDateTime,
        pub(crate) state: SlotState,
        /// Why it was skipped; only then.
        pub(crate) reason: Option<SkipReason>,
        pub(crate) attempt: i32,
        pub(crate) mode: Mode,
        /// The answer it brought.
        pub(crate) answer_id: Option<Uuid>,
        /// What it was expected to cost, in millionths of a US dollar; 0 once it failed and nobody worked on it.
        pub(crate) price_estimate: Option<i64>,
        /// A person asked for it now. While it waits or is being asked, its prompt and engine get no other such slot.
        pub(crate) run_now: bool,
        /// What the plugin gave for a slow question, to collect its answer with.
        pub(crate) ticket: Option<String>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// An answer, kept as it came. Its source and reference say where it came from, so the same answer is kept once.
pub(crate) mod answer {
    #![expect(
        clippy::struct_field_names,
        reason = "every entity is called Model, and this column names the model that wrote the row"
    )]

    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::{AnswerFormat, AnswerSource, SearchesState};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_answers")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) slot_id: Option<Uuid>,
        pub(crate) prompt_id: Uuid,
        pub(crate) engine_id: Uuid,
        pub(crate) plugin_id: String,
        pub(crate) model_version: Option<String>,
        pub(crate) country: String,
        pub(crate) language: String,
        pub(crate) asked_at: OffsetDateTime,
        pub(crate) received_at: OffsetDateTime,
        pub(crate) text: String,
        pub(crate) format: AnswerFormat,
        /// Whether the engine declined; empty when the engine does not say.
        pub(crate) refused: Option<bool>,
        pub(crate) searches_state: SearchesState,
        pub(crate) source: AnswerSource,
        /// The slot of a sampled answer, the id at its source of an imported one.
        pub(crate) source_ref: String,
        /// The version of the reading that made its links, verdicts and day rows.
        pub(crate) derived_version: i32,
        /// What the supplier says it cost, in millionths of a US dollar.
        pub(crate) reported_cost: Option<i64>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A search an engine ran for an answer, in its order.
pub(crate) mod answer_search {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_answer_searches")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) answer_id: Uuid,
        pub(crate) position: i32,
        pub(crate) query: String,
        /// The query as it is compared.
        pub(crate) query_key: String,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A sponsored block or a product card inside an answer.
pub(crate) mod answer_extra {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::ExtraKind;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_answer_extras")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) answer_id: Uuid,
        pub(crate) kind: ExtraKind,
        pub(crate) position: i32,
        pub(crate) title: String,
        pub(crate) url: Option<String>,
        /// The tracked company it is about.
        pub(crate) company_id: Option<Uuid>,
        /// The price as the card shows it.
        pub(crate) price: Option<String>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A link an answer cites, in its order.
pub(crate) mod citation {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_citations")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) answer_id: Uuid,
        pub(crate) position: i32,
        /// The link exactly as the engine gave it.
        pub(crate) url_as_returned: String,
        /// The link without wrappers and tracking.
        pub(crate) url: String,
        /// The page the link leads to, as pages are compared.
        pub(crate) page_key: String,
        pub(crate) domain: String,
        pub(crate) title: Option<String>,
        pub(crate) kind: Option<String>,
        pub(crate) page_type: Option<String>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A cited page, as it was read.
pub(crate) mod page {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::ReadState;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_pages")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) page_key: String,
        pub(crate) url: String,
        pub(crate) kind: Option<String>,
        pub(crate) page_type: Option<String>,
        pub(crate) read_at: Option<OffsetDateTime>,
        pub(crate) read_state: ReadState,
        pub(crate) text: Option<String>,
        pub(crate) published_at: Option<OffsetDateTime>,
        pub(crate) author: Option<String>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

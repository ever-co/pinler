// SPDX-License-Identifier: Apache-2.0
//! What the judge found in an answer: a verdict per company with the passage it rests on, the facts the brand states,
//! and the claims of answers held against them; and since when answers set a name apart.

/// What one answer does with one company.
pub(crate) mod verdict {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::{MentionState, Tone};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_verdicts")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) answer_id: Uuid,
        pub(crate) company_id: Uuid,
        pub(crate) state: MentionState,
        pub(crate) recommended: bool,
        pub(crate) tone: Option<Tone>,
        pub(crate) mention_confidence: Option<f64>,
        pub(crate) tone_confidence: Option<f64>,
        /// Where the passage stands in the stored text, in characters.
        pub(crate) passage_start: Option<i32>,
        pub(crate) passage_end: Option<i32>,
        /// Where the company is first named, in characters.
        pub(crate) first_offset: Option<i32>,
        pub(crate) mention_count: i32,
        /// Its place among the companies the answer names, from 1.
        pub(crate) position: Option<i32>,
        pub(crate) judge_version: String,
        /// What the passage says of the brand, as similar statements are grouped.
        pub(crate) subject_key: Option<String>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The first day an answer set a name apart, whoever it belongs to.
pub(crate) mod name_seen {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_names_seen")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) name_key: String,
        pub(crate) first_day: Date,
        /// When it was noted, which may be long after that day: the notes of a project begin with its first row.
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A fact the brand states about itself, to hold answers against.
pub(crate) mod fact {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_facts")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) statement: String,
        pub(crate) kind: String,
        pub(crate) value: Option<String>,
        pub(crate) source_url: Option<String>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A passage of an answer that says something about a company, held against its facts.
pub(crate) mod claim {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::ClaimVerdict;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_claims")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) answer_id: Uuid,
        pub(crate) company_id: Uuid,
        pub(crate) fact_id: Option<Uuid>,
        pub(crate) passage_start: i32,
        pub(crate) passage_end: i32,
        pub(crate) verdict: ClaimVerdict,
        /// The cited page the claim seems to come from.
        pub(crate) page_key: Option<String>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

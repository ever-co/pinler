// SPDX-License-Identifier: Apache-2.0
//! What a workspace sets up: the brand of a project, its competitors, the people and places it is asked for, the prompts,
//! the engines that answer them, and its own kinds of sources. Every row has the id, the times and the workspace the
//! server gives it.

/// The brand of a project: one per project.
pub(crate) mod brand {
    #![expect(
        clippy::struct_field_names,
        reason = "the model that reads the answers is a column"
    )]

    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::JudgeMode;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_brands")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) name: String,
        /// The host of its site, in small letters.
        pub(crate) host: String,
        /// The part of the site that is the brand, when it is not all of it.
        pub(crate) scope_path: Option<String>,
        pub(crate) description: Option<String>,
        pub(crate) judge_mode: JudgeMode,
        /// The plugin of the model a person chose to read the answers and to label the prompts.
        pub(crate) judge_plugin_id: Option<String>,
        /// The model of that plugin, when it is not the plugin's own choice.
        pub(crate) judge_model: Option<String>,
        /// The connection of that model, when it is not the default one of the workspace.
        pub(crate) judge_connection_id: Option<Uuid>,
        pub(crate) retention_months: i32,
        /// Goes up with every change of the brand, its names or its domains, so a save over an older state is noticed.
        pub(crate) revision: i64,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// How long a project keeps its answers, what leaves next, and up to which day its answers left.
pub(crate) mod retention {
    use sea_orm::entity::prelude::*;
    use time::{Date, OffsetDateTime};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_retentions")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        /// Whether an owner chose for this project. If not, the months are the operator's.
        pub(crate) chosen: bool,
        /// The months an owner chose; none keeps every answer.
        pub(crate) months: Option<i32>,
        /// Up to this day the answers left, so the counts of those days are never made again.
        pub(crate) removed_through: Option<Date>,
        /// The last day an answer left from. That day may still hold others, so it is never counted again either.
        pub(crate) gone_through: Option<Date>,
        /// The answers told to leave: up to this day, on that day.
        pub(crate) leaving_through: Option<Date>,
        pub(crate) leaves_on: Option<Date>,
        /// How many the removal that runs took away so far.
        pub(crate) removed_answers: i64,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// What the owner of a project was told of its figures and still holds.
pub(crate) mod notice {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::NoticeKind;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_notices")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) kind: NoticeKind,
        /// The company or the prompt it is about. Without a rule that it exists: a notice of a prompt that is gone ends
        /// with the next look.
        pub(crate) subject_id: Uuid,
        pub(crate) created_at: OffsetDateTime,
        /// The last time it held.
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The pause of a project, there while it is paused.
pub(crate) mod pause {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_pauses")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) paused_at: OffsetDateTime,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// The brand and its competitors, as companies the answers are read for.
pub(crate) mod company {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::CompanyKind;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_companies")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) kind: CompanyKind,
        pub(crate) name: String,
        pub(crate) description: Option<String>,
        /// The company this one was merged into; its answers then count for that one.
        pub(crate) merged_into: Option<Uuid>,
        /// When its names last changed; empty for a company not saved since this is kept.
        pub(crate) names_changed_at: Option<OffsetDateTime>,
        pub(crate) revision: i64,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A name a company goes by.
pub(crate) mod company_name {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_company_names")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) company_id: Uuid,
        pub(crate) name: String,
        /// The name as it is compared: small letters, without marks.
        pub(crate) name_key: String,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A domain of a company: its site or an account of it.
pub(crate) mod company_domain {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::DomainKind;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_company_domains")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) company_id: Uuid,
        pub(crate) domain: String,
        pub(crate) kind: DomainKind,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A person the prompts are asked for.
pub(crate) mod persona {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_personas")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) name: String,
        pub(crate) role: Option<String>,
        pub(crate) need: Option<String>,
        pub(crate) budget: Option<String>,
        pub(crate) place: Option<String>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A country and language the prompts are asked in.
pub(crate) mod market {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_markets")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) country: String,
        pub(crate) language: String,
        pub(crate) is_default: bool,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A question asked of the engines.
pub(crate) mod prompt {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::{PromptSource, SetBy};

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_prompts")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        /// The prompt this one is a variant or a translation of.
        pub(crate) parent_id: Option<Uuid>,
        pub(crate) text: String,
        /// The text as it is compared, so a near repeat is found.
        pub(crate) text_key: String,
        pub(crate) language: String,
        pub(crate) language_set_by: SetBy,
        pub(crate) country: String,
        pub(crate) persona_id: Option<Uuid>,
        /// What the buyer wants from the answer; none while it waits for the model.
        pub(crate) intent: Option<String>,
        pub(crate) intent_set_by: Option<SetBy>,
        /// How far the buyer is from buying; none while it waits for the model.
        pub(crate) stage: Option<String>,
        pub(crate) stage_set_by: Option<SetBy>,
        /// Whether it names the brand.
        pub(crate) branded: bool,
        pub(crate) branded_set_by: SetBy,
        pub(crate) enabled: bool,
        pub(crate) source: PromptSource,
        /// Its place among the suggestions not yet taken.
        pub(crate) pool_position: Option<i32>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A tag of a prompt, to filter the figures by.
pub(crate) mod prompt_tag {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_prompt_tags")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        pub(crate) prompt_id: Uuid,
        pub(crate) tag: String,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// An engine a project asks, through the plugin and the connection that serve it.
pub(crate) mod engine {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    use crate::tables::kinds::EngineKind;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_engines")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        pub(crate) project_id: Uuid,
        /// The route, as the plugin names it.
        pub(crate) engine_key: String,
        pub(crate) plugin_id: String,
        pub(crate) connection_id: Option<Uuid>,
        pub(crate) kind: EngineKind,
        pub(crate) samples_per_day: i32,
        pub(crate) enabled: bool,
        /// Set while the route is paused after failures.
        pub(crate) paused_until: Option<OffsetDateTime>,
        /// What one scheduled sample costs with the judge's reading, in millionths of a US dollar, as priced when the
        /// engines were saved. The monthly ceiling a workspace did not set comes from it.
        pub(crate) sample_micros: Option<i64>,
        /// Its route has a slow, cheaper mode, as its plugin said when the engines were saved.
        pub(crate) slow: bool,
        /// The attempts of its route in the workspace that failed since the last answer, and when the last one failed.
        pub(crate) failures_in_a_row: i32,
        pub(crate) failed_at: Option<OffsetDateTime>,
        /// Only imported answers name it: it is off, never asked, and left out of the engines and their status.
        pub(crate) imported: bool,
        /// The time of its first slot that went without an answer past its grace, while it is late.
        pub(crate) late_since: Option<OffsetDateTime>,
        /// The month, as `YYYY-MM`, its project was told the monthly ceiling paused its checks, and that ceiling in
        /// millionths of a US dollar.
        pub(crate) ceiling_told: Option<String>,
        pub(crate) ceiling_told_micros: Option<i64>,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// A kind of source a workspace gives to the domains that match a pattern, over the built-in list.
pub(crate) mod source_kind {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "visibility_source_kinds")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        pub(crate) workspace_id: Uuid,
        /// A domain, or `*.` and a domain for all below it.
        pub(crate) domain_pattern: String,
        pub(crate) kind: String,
        pub(crate) created_at: OffsetDateTime,
        pub(crate) updated_at: OffsetDateTime,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

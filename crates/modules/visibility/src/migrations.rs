// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.
//!
//! Every table holds data of workspaces, has its id first and its two times last, and a first index that starts with
//! `workspace_id`. A row that belongs to a project carries `project_id`; the project lives in another module, so it is
//! no reference, and the data plan takes the rows of a project along with it.

use ever_pinler_db::{DbErr, create_workspace_table};
use ever_pinler_jobs::queue_about_each;
use sea_orm::ConnectionTrait as _;
use sea_orm::sea_query::{
    Alias, Check, ColumnType, Expr, ForeignKey, ForeignKeyAction, ForeignKeyCreateStatement, Index,
    IndexCreateStatement, Table, TableCreateStatement,
};
use sea_orm_migration::schema::{
    array, big_integer, big_integer_null, boolean, boolean_null, date, date_null, double_null,
    integer, integer_null, json_binary, json_binary_null, pk_uuid, text, text_null,
    timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::ID;
use crate::summarising::SUMMARISE;

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(CreateSetup),
        Box::new(CreateAnswers),
        Box::new(CreateSetupResearch),
        Box::new(AddPromptLabels),
        Box::new(AddEngineSamplePrice),
        Box::new(AddRunNowOnce),
        Box::new(AddSlowMode),
        Box::new(AddRouteHealth),
        Box::new(AddEngineNotices),
        Box::new(CreateRouteTests),
        Box::new(CreateImports),
        Box::new(CreatePauses),
        Box::new(CreateDeletions),
        Box::new(CreateStaleDays),
        Box::new(CreateRetentions),
        Box::new(CreateDayReads),
        Box::new(PackAnswers),
        Box::new(CreateNotices),
        Box::new(IndexAnswersInOrder),
        Box::new(CreateNamesSeen),
        Box::new(MarkCommentsOfKeys),
        Box::new(AddNamesChangedAt),
        Box::new(CreateSettingDays),
        Box::new(AddBrandJudge),
    ]
}

/// A table being written: its name, and the statement so far.
struct NewTable {
    name: &'static str,
    statement: TableCreateStatement,
    indexes: Vec<IndexCreateStatement>,
}

impl NewTable {
    /// A table with its id.
    fn new(name: &'static str) -> Self {
        let mut statement = Table::create().table(Alias::new(name)).to_owned();
        statement.col(pk_uuid(Alias::new("id")));
        Self {
            name,
            statement,
            indexes: Vec::new(),
        }
    }

    /// A table whose rows belong to a project.
    fn of_project(name: &'static str) -> Self {
        let mut table = Self::new(name);
        table.statement.col(uuid(Alias::new("project_id")));
        table
    }

    fn column(mut self, column: sea_orm::sea_query::ColumnDef) -> Self {
        self.statement.col(column);
        self
    }

    /// A rule every row keeps, named after the table and the rule.
    fn rule(mut self, name: &str, rule: &str) -> Self {
        let name = Alias::new(format!("{}_{name}", self.name));
        self.statement
            .check(Check::named(name, Expr::cust(rule.to_owned())));
        self
    }

    /// The column takes one of these values.
    fn one_of(self, column: &str, values: &[&str]) -> Self {
        let values: Vec<String> = values.iter().map(|value| format!("'{value}'")).collect();
        let rule = format!("{column} IN ({})", values.join(", "));
        self.rule(column, &rule)
    }

    /// A reference to another table of this module.
    fn refers(mut self, column: &str, to: &str, on_delete: ForeignKeyAction) -> Self {
        let mut reference: ForeignKeyCreateStatement = ForeignKey::create()
            .name(format!("{}_{column}_reference", self.name))
            .from(Alias::new(self.name), Alias::new(column))
            .to(Alias::new(to), Alias::new("id"))
            .on_delete(on_delete)
            .to_owned();
        self.statement.foreign_key(&mut reference);
        self
    }

    fn index(mut self, name: &str, columns: &[&str]) -> Self {
        let mut index = Index::create()
            .name(format!("{}_{name}", self.name))
            .table(Alias::new(self.name))
            .to_owned();
        for column in columns {
            index.col(Alias::new(*column));
        }
        self.indexes.push(index);
        self
    }

    fn unique(mut self, name: &str, columns: &[&str]) -> Self {
        self = self.index(name, columns);
        if let Some(index) = self.indexes.last_mut() {
            index.unique();
        }
        self
    }

    /// Every column of `columns` is a count, never below zero.
    fn counts(mut self, columns: &[&str]) -> Self {
        for column in columns {
            self.statement.col(integer(Alias::new(*column)));
            self = self.rule(column, &format!("{column} >= 0"));
        }
        self
    }

    /// Makes it with its two times, its workspace, its row policy and its indexes.
    async fn make(self, manager: &SchemaManager<'_>) -> Result<(), DbErr> {
        let (statement, indexes) = self.with_times();
        create_workspace_table(manager, statement).await?;
        make_indexes(manager, indexes).await
    }

    /// Makes a table of the installation, without a workspace.
    async fn make_for_installation(self, manager: &SchemaManager<'_>) -> Result<(), DbErr> {
        let (statement, indexes) = self.with_times();
        manager.create_table(statement).await?;
        make_indexes(manager, indexes).await
    }

    fn with_times(mut self) -> (TableCreateStatement, Vec<IndexCreateStatement>) {
        self.statement
            .col(timestamp_with_time_zone(Alias::new("created_at")))
            .col(timestamp_with_time_zone(Alias::new("updated_at")));
        (self.statement, self.indexes)
    }
}

async fn make_indexes(
    manager: &SchemaManager<'_>,
    indexes: Vec<IndexCreateStatement>,
) -> Result<(), DbErr> {
    for index in indexes {
        manager.create_index(index).await?;
    }
    Ok(())
}

/// A name a person reads, of one to `most` characters.
fn length(column: &str, most: u32) -> String {
    format!("char_length({column}) BETWEEN 1 AND {most}")
}

const COUNTRY: &str = "country ~ '^[A-Z]{2}$'";
const LANGUAGE: &str = "language ~ '^[a-z]{2,3}(-[A-Z]{2})?$'";
const SET_BY: [&str; 2] = ["person", "worked_out"];

struct CreateSetup;

impl MigrationName for CreateSetup {
    fn name(&self) -> &'static str {
        "m0001_setup"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateSetup {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        brands().make(manager).await?;
        companies().make(manager).await?;
        company_names().make(manager).await?;
        company_domains().make(manager).await?;
        personas().make(manager).await?;
        markets().make(manager).await?;
        prompts().make(manager).await?;
        prompt_tags().make(manager).await?;
        engines().make(manager).await?;
        source_kinds().make(manager).await
    }
}

fn brands() -> NewTable {
    NewTable::of_project("visibility_brands")
        .column(text(Alias::new("name")))
        .column(text(Alias::new("host")))
        .column(text_null(Alias::new("scope_path")))
        .column(text_null(Alias::new("description")))
        .column(text(Alias::new("judge_mode")))
        .column(uuid_null(Alias::new("judge_connection_id")))
        .column(integer(Alias::new("retention_months")))
        .column(timestamp_with_time_zone_null(Alias::new("paused_at")))
        .column(big_integer(Alias::new("revision")))
        .rule("name", &length("name", 160))
        .rule("host", "host ~ '^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$'")
        .rule(
            "scope_path",
            "scope_path ~ '^/[^[:space:]]*$' AND char_length(scope_path) <= 512",
        )
        .one_of("judge_mode", &["model", "names"])
        .rule("retention_months", "retention_months BETWEEN 1 AND 120")
        .rule("revision", "revision >= 0")
        .unique("of_project", &["workspace_id", "project_id"])
}

fn companies() -> NewTable {
    NewTable::of_project("visibility_companies")
        .column(text(Alias::new("kind")))
        .column(text(Alias::new("name")))
        .column(text_null(Alias::new("description")))
        .column(uuid_null(Alias::new("merged_into")))
        .column(big_integer(Alias::new("revision")))
        .refers(
            "merged_into",
            "visibility_companies",
            ForeignKeyAction::SetNull,
        )
        .one_of("kind", &["brand", "competitor"])
        .rule("name", &length("name", 160))
        .rule("merged_into", "merged_into <> id")
        .rule("revision", "revision >= 0")
        .index("by_kind", &["workspace_id", "project_id", "kind"])
}

fn company_names() -> NewTable {
    NewTable::of_project("visibility_company_names")
        .column(uuid(Alias::new("company_id")))
        .column(text(Alias::new("name")))
        .column(text(Alias::new("name_key")))
        .refers(
            "company_id",
            "visibility_companies",
            ForeignKeyAction::Cascade,
        )
        .rule("name", &length("name", 160))
        .rule("name_key", &length("name_key", 160))
        .index("of_project", &["workspace_id", "project_id"])
        .unique("once", &["company_id", "name_key"])
}

fn company_domains() -> NewTable {
    NewTable::of_project("visibility_company_domains")
        .column(uuid(Alias::new("company_id")))
        .column(text(Alias::new("domain")))
        .column(text(Alias::new("kind")))
        .refers(
            "company_id",
            "visibility_companies",
            ForeignKeyAction::Cascade,
        )
        .rule(
            "domain",
            "domain ~ '^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?(/[^[:space:]]{1,200})?$'",
        )
        .one_of("kind", &["site", "social"])
        .unique("once", &["workspace_id", "project_id", "domain"])
        .index("of_company", &["company_id"])
}

fn personas() -> NewTable {
    NewTable::of_project("visibility_personas")
        .column(text(Alias::new("name")))
        .column(text_null(Alias::new("role")))
        .column(text_null(Alias::new("need")))
        .column(text_null(Alias::new("budget")))
        .column(text_null(Alias::new("place")))
        .rule("name", &length("name", 160))
        .index("of_project", &["workspace_id", "project_id"])
}

fn markets() -> NewTable {
    NewTable::of_project("visibility_markets")
        .column(text(Alias::new("country")))
        .column(text(Alias::new("language")))
        .column(boolean(Alias::new("is_default")))
        .rule("country", COUNTRY)
        .rule("language", LANGUAGE)
        .unique(
            "once",
            &["workspace_id", "project_id", "country", "language"],
        )
}

fn prompts() -> NewTable {
    NewTable::of_project("visibility_prompts")
        .column(uuid_null(Alias::new("parent_id")))
        .column(text(Alias::new("text")))
        .column(text(Alias::new("text_key")))
        .column(text(Alias::new("language")))
        .column(text(Alias::new("language_set_by")))
        .column(text(Alias::new("country")))
        .column(uuid_null(Alias::new("persona_id")))
        .column(text_null(Alias::new("intent")))
        .column(text_null(Alias::new("stage")))
        .column(boolean(Alias::new("branded")))
        .column(text(Alias::new("branded_set_by")))
        .column(boolean(Alias::new("enabled")))
        .column(text(Alias::new("source")))
        .column(integer_null(Alias::new("pool_position")))
        .refers("parent_id", "visibility_prompts", ForeignKeyAction::SetNull)
        .refers(
            "persona_id",
            "visibility_personas",
            ForeignKeyAction::SetNull,
        )
        .rule("text", &length("text", 1000))
        .rule("text_key", &length("text_key", 1000))
        .rule("parent_id", "parent_id <> id")
        .rule("language", LANGUAGE)
        .one_of("language_set_by", &SET_BY)
        .rule("country", COUNTRY)
        .rule("intent", &length("intent", 40))
        .rule("stage", &length("stage", 40))
        .one_of("branded_set_by", &SET_BY)
        .one_of(
            "source",
            &["person", "setup", "suggested", "translated", "imported"],
        )
        .rule("pool_position", "pool_position >= 0")
        .unique(
            "once",
            &["workspace_id", "project_id", "text_key", "country"],
        )
        .index("of_parent", &["parent_id"])
}

fn prompt_tags() -> NewTable {
    NewTable::of_project("visibility_prompt_tags")
        .column(uuid(Alias::new("prompt_id")))
        .column(text(Alias::new("tag")))
        .refers("prompt_id", "visibility_prompts", ForeignKeyAction::Cascade)
        .rule("tag", &length("tag", 60))
        .index("by_tag", &["workspace_id", "project_id", "tag"])
        .unique("once", &["prompt_id", "tag"])
}

fn engines() -> NewTable {
    NewTable::of_project("visibility_engines")
        .column(text(Alias::new("engine_key")))
        .column(text(Alias::new("plugin_id")))
        .column(uuid_null(Alias::new("connection_id")))
        .column(text(Alias::new("kind")))
        .column(integer(Alias::new("samples_per_day")))
        .column(boolean(Alias::new("enabled")))
        .column(timestamp_with_time_zone_null(Alias::new("paused_until")))
        .rule("engine_key", &length("engine_key", 100))
        .rule("plugin_id", &length("plugin_id", 100))
        .one_of("kind", &["app", "model", "model_search"])
        .rule("samples_per_day", "samples_per_day BETWEEN 1 AND 96")
        .unique("once", &["workspace_id", "project_id", "engine_key"])
}

fn source_kinds() -> NewTable {
    NewTable::new("visibility_source_kinds")
        .column(text(Alias::new("domain_pattern")))
        .column(text(Alias::new("kind")))
        .rule(
            "domain_pattern",
            "domain_pattern ~ '^(\\*\\.)?[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$'",
        )
        .rule("kind", &length("kind", 40))
        .unique("once", &["workspace_id", "domain_pattern"])
}

/// What makes a sample: a prompt on an engine in a country.
const PAIR: [&str; 5] = [
    "workspace_id",
    "project_id",
    "day",
    "prompt_id",
    "engine_id",
];

/// A link that can be followed.
fn web_link(column: &str) -> String {
    format!("{column} ~ '^https?://[^[:space:]]+$' AND char_length({column}) <= 4000")
}

/// A share between 0 and 1.
fn share(column: &str) -> String {
    format!("{column} BETWEEN 0 AND 1")
}

struct CreateAnswers;

impl MigrationName for CreateAnswers {
    fn name(&self) -> &'static str {
        "m0002_answers"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateAnswers {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        slots().make(manager).await?;
        answers().make(manager).await?;
        answer_searches().make(manager).await?;
        answer_extras().make(manager).await?;
        citations().make(manager).await?;
        pages().make(manager).await?;
        verdicts().make(manager).await?;
        facts().make(manager).await?;
        claims().make(manager).await?;
        day_pairs().make(manager).await?;
        day_companies().make(manager).await?;
        day_domains().make(manager).await?;
        day_searches().make(manager).await?;
        rebuilds().make(manager).await?;
        opportunities().make(manager).await?;
        opportunity_items().make(manager).await?;
        comments().make(manager).await?;
        reports().make(manager).await?;
        judge_reports().make_for_installation(manager).await
    }
}

fn slots() -> NewTable {
    NewTable::of_project("visibility_slots")
        .column(uuid(Alias::new("prompt_id")))
        .column(uuid(Alias::new("engine_id")))
        .column(text(Alias::new("country")))
        .column(text(Alias::new("language")))
        .column(timestamp_with_time_zone(Alias::new("due_at")))
        .column(text(Alias::new("state")))
        .column(text_null(Alias::new("reason")))
        .column(integer(Alias::new("attempt")))
        .column(text(Alias::new("mode")))
        .column(uuid_null(Alias::new("answer_id")))
        .column(big_integer_null(Alias::new("price_estimate")))
        .refers("prompt_id", "visibility_prompts", ForeignKeyAction::Cascade)
        .refers("engine_id", "visibility_engines", ForeignKeyAction::Cascade)
        .rule("country", COUNTRY)
        .rule("language", LANGUAGE)
        .one_of(
            "state",
            &[
                "planned", "running", "answered", "refused", "empty", "failed", "skipped", "late",
            ],
        )
        .one_of(
            "reason",
            &[
                "ceiling",
                "paused",
                "engine_off",
                "no_key",
                "route_paused",
                "module_off",
            ],
        )
        .rule("skipped", "(reason IS NULL) = (state <> 'skipped')")
        .rule("attempt", "attempt >= 0")
        .one_of("mode", &["fast", "slow"])
        .rule("price_estimate", "price_estimate >= 0")
        .index("of_project", &["workspace_id", "project_id", "due_at"])
        .index("due", &["state", "due_at"])
        .index("of_prompt", &["prompt_id"])
        .index("of_engine", &["engine_id"])
}

fn answers() -> NewTable {
    NewTable::of_project("visibility_answers")
        .column(uuid_null(Alias::new("slot_id")))
        .column(uuid(Alias::new("prompt_id")))
        .column(uuid(Alias::new("engine_id")))
        .column(text(Alias::new("plugin_id")))
        .column(text_null(Alias::new("model_version")))
        .column(text(Alias::new("country")))
        .column(text(Alias::new("language")))
        .column(timestamp_with_time_zone(Alias::new("asked_at")))
        .column(timestamp_with_time_zone(Alias::new("received_at")))
        .column(text(Alias::new("text")))
        .column(text(Alias::new("format")))
        .column(boolean_null(Alias::new("refused")))
        .column(text(Alias::new("searches_state")))
        .column(text(Alias::new("source")))
        .column(text(Alias::new("source_ref")))
        .column(integer(Alias::new("derived_version")))
        .column(big_integer_null(Alias::new("reported_cost")))
        .refers("slot_id", "visibility_slots", ForeignKeyAction::SetNull)
        .refers("prompt_id", "visibility_prompts", ForeignKeyAction::Cascade)
        .refers("engine_id", "visibility_engines", ForeignKeyAction::Cascade)
        .rule("plugin_id", &length("plugin_id", 100))
        .rule("country", COUNTRY)
        .rule("language", LANGUAGE)
        .rule("received_at", "received_at >= asked_at")
        .rule("text", "char_length(text) <= 200000")
        .one_of("format", &["plain", "markdown", "html"])
        .one_of("searches_state", &["shown", "hidden", "not_offered"])
        .one_of("source", &["sampled", "imported"])
        .rule("source_ref", &length("source_ref", 200))
        .rule("derived_version", "derived_version >= 0")
        .rule("reported_cost", "reported_cost >= 0")
        .index("of_project", &["workspace_id", "project_id", "received_at"])
        .unique(
            "once",
            &["workspace_id", "project_id", "source", "source_ref"],
        )
        .index("of_slot", &["slot_id"])
        .index("of_prompt", &["prompt_id"])
        .index("of_engine", &["engine_id"])
}

fn answer_searches() -> NewTable {
    NewTable::of_project("visibility_answer_searches")
        .column(uuid(Alias::new("answer_id")))
        .column(integer(Alias::new("position")))
        .column(text(Alias::new("query")))
        .column(text(Alias::new("query_key")))
        .refers("answer_id", "visibility_answers", ForeignKeyAction::Cascade)
        .rule("position", "position >= 0")
        .rule("query", &length("query", 1000))
        .rule("query_key", &length("query_key", 1000))
        .index("by_query", &["workspace_id", "project_id", "query_key"])
        .unique("once", &["answer_id", "position"])
}

fn answer_extras() -> NewTable {
    NewTable::of_project("visibility_answer_extras")
        .column(uuid(Alias::new("answer_id")))
        .column(text(Alias::new("kind")))
        .column(integer(Alias::new("position")))
        .column(text(Alias::new("title")))
        .column(text_null(Alias::new("url")))
        .column(uuid_null(Alias::new("company_id")))
        .column(text_null(Alias::new("price")))
        .refers("answer_id", "visibility_answers", ForeignKeyAction::Cascade)
        .refers(
            "company_id",
            "visibility_companies",
            ForeignKeyAction::SetNull,
        )
        .one_of("kind", &["sponsored", "product"])
        .rule("position", "position >= 0")
        .rule("title", &length("title", 500))
        .rule("url", &web_link("url"))
        .rule("price", &length("price", 60))
        .index("of_project", &["workspace_id", "project_id"])
        .unique("once", &["answer_id", "kind", "position"])
        .index("of_company", &["company_id"])
}

fn citations() -> NewTable {
    NewTable::of_project("visibility_citations")
        .column(uuid(Alias::new("answer_id")))
        .column(integer(Alias::new("position")))
        .column(text(Alias::new("url_as_returned")))
        .column(text(Alias::new("url")))
        .column(text(Alias::new("page_key")))
        .column(text(Alias::new("domain")))
        .column(text_null(Alias::new("title")))
        .column(text_null(Alias::new("kind")))
        .column(text_null(Alias::new("page_type")))
        .refers("answer_id", "visibility_answers", ForeignKeyAction::Cascade)
        .rule("position", "position >= 0")
        .rule("url_as_returned", &length("url_as_returned", 4000))
        .rule("url", &web_link("url"))
        .rule("page_key", &length("page_key", 4000))
        .rule(
            "domain",
            "domain ~ '^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$'",
        )
        .index("by_domain", &["workspace_id", "project_id", "domain"])
        .index("by_page", &["workspace_id", "project_id", "page_key"])
        .unique("once", &["answer_id", "position"])
}

fn pages() -> NewTable {
    NewTable::of_project("visibility_pages")
        .column(text(Alias::new("page_key")))
        .column(text(Alias::new("url")))
        .column(text_null(Alias::new("kind")))
        .column(text_null(Alias::new("page_type")))
        .column(timestamp_with_time_zone_null(Alias::new("read_at")))
        .column(text(Alias::new("read_state")))
        .column(text_null(Alias::new("text")))
        .column(timestamp_with_time_zone_null(Alias::new("published_at")))
        .column(text_null(Alias::new("author")))
        .rule("page_key", &length("page_key", 4000))
        .rule("url", &web_link("url"))
        .one_of("read_state", &["waiting", "read", "gone", "failed"])
        .rule("read", "(read_state = 'waiting') = (read_at IS NULL)")
        .rule("text", "char_length(text) <= 500000")
        .rule("author", &length("author", 300))
        .unique("once", &["workspace_id", "project_id", "page_key"])
}

fn verdicts() -> NewTable {
    NewTable::of_project("visibility_verdicts")
        .column(uuid(Alias::new("answer_id")))
        .column(uuid(Alias::new("company_id")))
        .column(text(Alias::new("state")))
        .column(boolean(Alias::new("recommended")))
        .column(text_null(Alias::new("tone")))
        .column(double_null(Alias::new("mention_confidence")))
        .column(double_null(Alias::new("tone_confidence")))
        .column(integer_null(Alias::new("passage_start")))
        .column(integer_null(Alias::new("passage_end")))
        .column(integer_null(Alias::new("first_offset")))
        .column(integer(Alias::new("mention_count")))
        .column(integer_null(Alias::new("position")))
        .column(text(Alias::new("judge_version")))
        .column(text_null(Alias::new("subject_key")))
        .refers("answer_id", "visibility_answers", ForeignKeyAction::Cascade)
        .refers("company_id", "visibility_companies", ForeignKeyAction::Cascade)
        .one_of(
            "state",
            &["named", "other_meaning", "other_company", "knows_nothing", "not_named", "unjudged"],
        )
        .one_of("tone", &["positive", "neutral", "mixed", "negative"])
        .rule("named", "state = 'named' OR (tone IS NULL AND NOT recommended)")
        .rule("tone_confidence", "(tone IS NULL) = (tone_confidence IS NULL)")
        .rule("confidence", &format!("{} AND {}", share("mention_confidence"), share("tone_confidence")))
        .rule("passage", "(passage_start IS NULL) = (passage_end IS NULL) AND passage_start >= 0 AND passage_end > passage_start")
        .rule("first_offset", "first_offset >= 0")
        .rule("mention_count", "mention_count >= 0")
        .rule("position", "position >= 1")
        .rule("judge_version", &length("judge_version", 100))
        .index("of_project", &["workspace_id", "project_id", "company_id"])
        .unique("once", &["answer_id", "company_id"])
        .index("of_company", &["company_id"])
}

fn facts() -> NewTable {
    NewTable::of_project("visibility_facts")
        .column(text(Alias::new("statement")))
        .column(text(Alias::new("kind")))
        .column(text_null(Alias::new("value")))
        .column(text_null(Alias::new("source_url")))
        .rule("statement", &length("statement", 1000))
        .rule("kind", &length("kind", 40))
        .rule("source_url", &web_link("source_url"))
        .index("of_project", &["workspace_id", "project_id"])
}

fn claims() -> NewTable {
    NewTable::of_project("visibility_claims")
        .column(uuid(Alias::new("answer_id")))
        .column(uuid(Alias::new("company_id")))
        .column(uuid_null(Alias::new("fact_id")))
        .column(integer(Alias::new("passage_start")))
        .column(integer(Alias::new("passage_end")))
        .column(text(Alias::new("verdict")))
        .column(text_null(Alias::new("page_key")))
        .refers("answer_id", "visibility_answers", ForeignKeyAction::Cascade)
        .refers(
            "company_id",
            "visibility_companies",
            ForeignKeyAction::Cascade,
        )
        .refers("fact_id", "visibility_facts", ForeignKeyAction::SetNull)
        .rule(
            "passage",
            "passage_start >= 0 AND passage_end > passage_start",
        )
        .one_of("verdict", &["agrees", "contradicts", "unclear"])
        .index("by_verdict", &["workspace_id", "project_id", "verdict"])
        .index("of_answer", &["answer_id"])
        .index("of_company", &["company_id"])
        .index("of_fact", &["fact_id"])
}

/// A table of one day of a pair: the pair, then what it counts.
fn day_table(name: &'static str) -> NewTable {
    NewTable::of_project(name)
        .column(date(Alias::new("day")))
        .column(uuid(Alias::new("prompt_id")))
        .column(uuid(Alias::new("engine_id")))
        .column(text(Alias::new("country")))
        .refers("prompt_id", "visibility_prompts", ForeignKeyAction::Cascade)
        .refers("engine_id", "visibility_engines", ForeignKeyAction::Cascade)
        .rule("country", COUNTRY)
        .index("of_prompt", &["prompt_id"])
        .index("of_engine", &["engine_id"])
}

fn day_pairs() -> NewTable {
    day_table("visibility_day_pairs")
        .counts(&["planned", "answered", "refused", "empty", "not_checked"])
        .rule("refused_answered", "refused <= answered")
        .rule("within_plan", "answered + empty + not_checked <= planned")
        .unique("once", &[&PAIR[..], &["country"]].concat())
}

fn day_companies() -> NewTable {
    day_table("visibility_day_companies")
        .column(uuid(Alias::new("company_id")))
        .counts(&["named", "recommended", "knows_nothing", "first_places"])
        .column(big_integer(Alias::new("position_sum")))
        .counts(&["positive", "neutral", "mixed", "negative"])
        .refers(
            "company_id",
            "visibility_companies",
            ForeignKeyAction::Cascade,
        )
        .rule("position_sum", "position_sum >= 0")
        .rule("of_named", "recommended <= named AND first_places <= named")
        .rule("tones", "positive + neutral + mixed + negative <= named")
        .unique("once", &[&PAIR[..], &["country", "company_id"]].concat())
        .index("of_company", &["company_id"])
}

fn day_domains() -> NewTable {
    day_table("visibility_day_domains")
        .column(text(Alias::new("domain")))
        .column(text_null(Alias::new("kind")))
        .counts(&["citations", "answers", "answers_naming_brand"])
        .column(big_integer(Alias::new("place_sum")))
        .rule(
            "domain",
            "domain ~ '^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$'",
        )
        .rule(
            "cited",
            "answers <= citations AND answers_naming_brand <= answers",
        )
        .rule("place_sum", "place_sum >= 0")
        .unique("once", &[&PAIR[..], &["country", "domain"]].concat())
}

fn day_searches() -> NewTable {
    day_table("visibility_day_searches")
        .column(text(Alias::new("query_key")))
        .counts(&["answers", "answers_naming_brand"])
        .rule("query_key", &length("query_key", 1000))
        .rule("named", "answers_naming_brand <= answers")
        .unique("once", &[&PAIR[..], &["country", "query_key"]].concat())
}

fn rebuilds() -> NewTable {
    NewTable::of_project("visibility_rebuilds")
        .column(uuid(Alias::new("answer_id")))
        .column(text(Alias::new("reason")))
        .column(integer(Alias::new("priority")))
        .column(big_integer(Alias::new("stamp")))
        .refers("answer_id", "visibility_answers", ForeignKeyAction::Cascade)
        .rule("reason", &length("reason", 60))
        .rule("priority", "priority BETWEEN 0 AND 2")
        .rule("stamp", "stamp >= 0")
        .index("of_project", &["workspace_id", "project_id"])
        .index("next", &["priority", "created_at"])
        .unique("once", &["answer_id"])
}

fn opportunities() -> NewTable {
    NewTable::of_project("visibility_opportunities")
        .column(timestamp_with_time_zone(Alias::new("made_at")))
        .column(text(Alias::new("language")))
        .column(text_null(Alias::new("model")))
        .column(text(Alias::new("summary")))
        .column(text_null(Alias::new("risks")))
        .column(big_integer_null(Alias::new("price")))
        .rule("language", LANGUAGE)
        .rule("summary", &length("summary", 10000))
        .rule("price", "price >= 0")
        .index("of_project", &["workspace_id", "project_id", "made_at"])
}

fn opportunity_items() -> NewTable {
    NewTable::of_project("visibility_opportunity_items")
        .column(uuid(Alias::new("opportunity_id")))
        .column(text(Alias::new("kind")))
        .column(text(Alias::new("title")))
        .column(text(Alias::new("body")))
        .column(array(Alias::new("prompt_ids"), ColumnType::Uuid))
        .column(array(Alias::new("page_keys"), ColumnType::Text))
        .column(uuid_null(Alias::new("action_id")))
        .column(text(Alias::new("state")))
        .refers(
            "opportunity_id",
            "visibility_opportunities",
            ForeignKeyAction::Cascade,
        )
        .rule("kind", &length("kind", 40))
        .rule("title", &length("title", 300))
        .rule("body", &length("body", 10000))
        .one_of("state", &["open", "taken", "dismissed", "done"])
        .rule("taken", "action_id IS NULL OR state IN ('taken', 'done')")
        .index("of_project", &["workspace_id", "project_id"])
        .index("of_opportunity", &["opportunity_id"])
}

fn comments() -> NewTable {
    NewTable::of_project("visibility_comments")
        .column(text(Alias::new("subject_kind")))
        .column(text(Alias::new("subject_id")))
        .column(uuid(Alias::new("author_id")))
        .column(text(Alias::new("body")))
        .column(uuid_null(Alias::new("assignee_id")))
        .column(date_null(Alias::new("due_on")))
        .column(timestamp_with_time_zone_null(Alias::new("done_at")))
        .one_of(
            "subject_kind",
            &["prompt", "answer", "company", "page", "opportunity_item"],
        )
        .rule("subject_id", &length("subject_id", 4000))
        .rule("body", &length("body", 10000))
        .index(
            "by_subject",
            &["workspace_id", "project_id", "subject_kind", "subject_id"],
        )
}

fn reports() -> NewTable {
    NewTable::new("visibility_reports")
        .column(uuid_null(Alias::new("project_id")))
        .column(text(Alias::new("brand_name")))
        .column(text(Alias::new("website")))
        .column(text(Alias::new("state")))
        .column(text_null(Alias::new("phase")))
        .column(integer(Alias::new("progress")))
        .column(text_null(Alias::new("share_key_hash")))
        .column(json_binary_null(Alias::new("result")))
        .column(big_integer_null(Alias::new("price")))
        .rule("brand_name", &length("brand_name", 160))
        .rule(
            "website",
            "website ~ '^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$'",
        )
        .one_of("state", &["queued", "running", "done", "failed"])
        .rule("progress", "progress BETWEEN 0 AND 100")
        .rule("done", "(state = 'done') = (result IS NOT NULL)")
        .rule("share_key_hash", "share_key_hash ~ '^[0-9a-f]{64}$'")
        .rule("price", "price >= 0")
        .index("in_order", &["workspace_id", "created_at"])
        .unique("shared", &["share_key_hash"])
}

/// The daily test question the operator pays for, one row per route and day.
struct CreateRouteTests;

impl MigrationName for CreateRouteTests {
    fn name(&self) -> &'static str {
        "m0010_route_tests"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateRouteTests {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        route_tests().make_for_installation(manager).await
    }
}

fn route_tests() -> NewTable {
    NewTable::new("visibility_route_tests")
        .column(text(Alias::new("plugin_id")))
        .column(text(Alias::new("route")))
        .column(timestamp_with_time_zone(Alias::new("asked_at")))
        .column(text(Alias::new("outcome")))
        .column(integer_null(Alias::new("seconds")))
        .column(text_null(Alias::new("code")))
        .column(big_integer_null(Alias::new("reported_micros")))
        .rule("plugin_id", &length("plugin_id", 200))
        .rule("route", &length("route", 200))
        .one_of(
            "outcome",
            &["answered", "refused", "empty", "queued", "failed"],
        )
        .rule("code", &length("code", 200))
        .index("latest", &["plugin_id", "route", "asked_at"])
}

fn judge_reports() -> NewTable {
    NewTable::new("visibility_judge_reports")
        .column(text(Alias::new("judge_version")))
        .column(text(Alias::new("set_version")))
        .column(json_binary(Alias::new("results")))
        .column(timestamp_with_time_zone(Alias::new("run_at")))
        .column(text_null(Alias::new("model")))
        .rule("judge_version", &length("judge_version", 100))
        .rule("set_version", &length("set_version", 100))
        .unique("once", &["judge_version", "set_version"])
}

struct CreateSetupResearch;

impl MigrationName for CreateSetupResearch {
    fn name(&self) -> &'static str {
        "m0003_setup_research"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateSetupResearch {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        model_calls().make(manager).await?;
        setup_runs().make(manager).await
    }
}

fn model_calls() -> NewTable {
    NewTable::of_project("visibility_model_calls")
        .column(text(Alias::new("kind")))
        .column(date(Alias::new("day")))
        .column(text(Alias::new("plugin_id")))
        .column(text_null(Alias::new("answered_by")))
        .column(big_integer_null(Alias::new("input_tokens")))
        .column(big_integer_null(Alias::new("output_tokens")))
        .column(big_integer_null(Alias::new("price_micros")))
        .column(text(Alias::new("outcome")))
        .one_of(
            "kind",
            &[
                "setup",
                "suggest",
                "translate",
                "opportunities",
                "judge",
                "label",
            ],
        )
        .one_of("outcome", &["started", "answered", "refused", "failed"])
        .rule("plugin_id", &length("plugin_id", 120))
        .rule("answered_by", &length("answered_by", 200))
        .rule("input_tokens", "input_tokens >= 0")
        .rule("output_tokens", "output_tokens >= 0")
        .rule("price_micros", "price_micros >= 0")
        .index("of_day", &["workspace_id", "day", "kind"])
        .index("of_project", &["workspace_id", "project_id"])
}

fn setup_runs() -> NewTable {
    let messages = "(message IS NOT NULL) = (state IN ('refused', 'failed'))";
    NewTable::of_project("visibility_setup_runs")
        .column(text(Alias::new("state")))
        .column(text(Alias::new("plugin_id")))
        .column(text_null(Alias::new("chosen_model")))
        .column(text_null(Alias::new("message")))
        .column(json_binary_null(Alias::new("draft")))
        .column(uuid_null(Alias::new("call_id")))
        .refers(
            "call_id",
            "visibility_model_calls",
            ForeignKeyAction::SetNull,
        )
        .one_of("state", &["queued", "running", "done", "refused", "failed"])
        .rule("plugin_id", &length("plugin_id", 120))
        .rule("chosen_model", &length("chosen_model", 200))
        .rule("message", &length("message", 1000))
        .rule("done", "(draft IS NOT NULL) = (state = 'done')")
        .rule("said", messages)
        .index("of_project", &["workspace_id", "project_id", "created_at"])
        .index("of_call", &["call_id"])
}

/// Who set the intent and the stage of a prompt: none while it waits for the model.
struct AddPromptLabels;

impl MigrationName for AddPromptLabels {
    fn name(&self) -> &'static str {
        "m0004_prompt_labels"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddPromptLabels {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let table = "visibility_prompts";
        let alter = Table::alter()
            .table(Alias::new(table))
            .add_column(checked(table, "intent_set_by", &SET_BY))
            .add_column(checked(table, "stage_set_by", &SET_BY))
            .to_owned();
        manager.alter_table(alter).await?;
        // The builder writes no rule for a column that is there already.
        let connection = manager.get_connection();
        for (column, values) in [("intent", INTENTS), ("stage", STAGES)] {
            let rule = format!(
                "ALTER TABLE {table} ADD CONSTRAINT {table}_{column}_kind CHECK ({})",
                one_of_values(column, &values)
            );
            connection.execute_unprepared(&rule).await?;
        }
        Ok(())
    }
}

/// What one scheduled sample of an engine costs, as priced when the engines were saved: the monthly ceiling a workspace
/// did not set comes from it.
struct AddEngineSamplePrice;

impl MigrationName for AddEngineSamplePrice {
    fn name(&self) -> &'static str {
        "m0005_engine_sample_price"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddEngineSamplePrice {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let table = "visibility_engines";
        let mut column = big_integer_null(Alias::new("sample_micros"));
        column.check((
            format!("{table}_sample_micros"),
            Expr::cust("sample_micros >= 0"),
        ));
        let alter = Table::alter()
            .table(Alias::new(table))
            .add_column(column)
            .to_owned();
        manager.alter_table(alter).await
    }
}

/// The slots a person asked for now: one at a time per prompt and engine while it waits or is being asked, so two
/// requests at the same moment never pay twice.
struct AddRunNowOnce;

impl MigrationName for AddRunNowOnce {
    fn name(&self) -> &'static str {
        "m0006_run_now_once"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddRunNowOnce {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let table = "visibility_slots";
        let alter = Table::alter()
            .table(Alias::new(table))
            .add_column(boolean(Alias::new("run_now")).default(false))
            .to_owned();
        manager.alter_table(alter).await?;
        // The builder writes no index that holds for some rows only.
        let once = format!(
            "CREATE UNIQUE INDEX {table}_run_now_once ON {table} (prompt_id, engine_id) \
             WHERE run_now AND state IN ('planned', 'running')"
        );
        manager.get_connection().execute_unprepared(&once).await?;
        Ok(())
    }
}

/// The slow mode: whether the route of an engine has one, and the ticket of a slow question to collect.
struct AddSlowMode;

impl MigrationName for AddSlowMode {
    fn name(&self) -> &'static str {
        "m0007_slow_mode"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddSlowMode {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let engines = Table::alter()
            .table(Alias::new("visibility_engines"))
            .add_column(boolean(Alias::new("slow")).default(false))
            .to_owned();
        manager.alter_table(engines).await?;
        let slots = Table::alter()
            .table(Alias::new("visibility_slots"))
            .add_column(text_null(Alias::new("ticket")))
            .to_owned();
        manager.alter_table(slots).await
    }
}

/// The failed attempts of a route in a row, and when the last one failed.
struct AddRouteHealth;

impl MigrationName for AddRouteHealth {
    fn name(&self) -> &'static str {
        "m0008_route_health"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddRouteHealth {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let engines = Table::alter()
            .table(Alias::new("visibility_engines"))
            .add_column(integer(Alias::new("failures_in_a_row")).default(0))
            .add_column(timestamp_with_time_zone_null(Alias::new("failed_at")))
            .to_owned();
        manager.alter_table(engines).await
    }
}

/// Since when an engine is late, and the month and the ceiling at which its project was told the ceiling paused its
/// checks.
struct AddEngineNotices;

impl MigrationName for AddEngineNotices {
    fn name(&self) -> &'static str {
        "m0009_engine_notices"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddEngineNotices {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let engines = Table::alter()
            .table(Alias::new("visibility_engines"))
            .add_column(timestamp_with_time_zone_null(Alias::new("late_since")))
            .add_column(text_null(Alias::new("ceiling_told")))
            .add_column(big_integer_null(Alias::new("ceiling_told_micros")))
            .to_owned();
        manager.alter_table(engines).await
    }
}

/// The sources a project imports answers asked before from, and the mark of an engine that only imported answers name.
struct CreateImports;

impl MigrationName for CreateImports {
    fn name(&self) -> &'static str {
        "m0011_imports"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateImports {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        imports().make(manager).await?;
        let engines = Table::alter()
            .table(Alias::new("visibility_engines"))
            .add_column(boolean(Alias::new("imported")).default(false))
            .to_owned();
        manager.alter_table(engines).await
    }
}

fn imports() -> NewTable {
    NewTable::of_project("visibility_imports")
        .column(text(Alias::new("plugin_id")))
        .column(text(Alias::new("source_project")))
        .column(text_null(Alias::new("cursor")))
        .column(big_integer(Alias::new("imported")))
        .column(timestamp_with_time_zone_null(Alias::new("read_at")))
        .column(text_null(Alias::new("failure")))
        .column(timestamp_with_time_zone_null(Alias::new("failed_at")))
        .rule("plugin_id", &length("plugin_id", 100))
        .rule("source_project", &length("source_project", 200))
        .rule("cursor", "char_length(cursor) <= 2000")
        .rule("imported", "imported >= 0")
        .rule("failure", &length("failure", 100))
        .rule("failed", "(failure IS NULL) = (failed_at IS NULL)")
        .unique(
            "once",
            &["workspace_id", "project_id", "plugin_id", "source_project"],
        )
}

/// The pause of a project. No code ever wrote `paused_at` of the brand, which stays empty for the version before.
struct CreatePauses;

impl MigrationName for CreatePauses {
    fn name(&self) -> &'static str {
        "m0012_pauses"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePauses {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        NewTable::of_project("visibility_pauses")
            .column(timestamp_with_time_zone(Alias::new("paused_at")))
            .unique("once", &["workspace_id", "project_id"])
            .make(manager)
            .await
    }
}

/// The deletions of what a project tracked. A row stays after its deletion, for the money of its month.
struct CreateDeletions;

impl MigrationName for CreateDeletions {
    fn name(&self) -> &'static str {
        "m0013_deletions"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateDeletions {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        NewTable::of_project("visibility_deletions")
            .column(timestamp_with_time_zone_null(Alias::new("ended_at")))
            .column(big_integer(Alias::new("prompts")))
            .column(big_integer(Alias::new("answers")))
            .column(date(Alias::new("month")))
            .column(big_integer(Alias::new("spent_micros")))
            .column(date(Alias::new("day")))
            .column(big_integer(Alias::new("asked")))
            .rule("prompts", "prompts >= 0")
            .rule("answers", "answers >= 0")
            .rule("month", "extract(day FROM month) = 1")
            .rule("spent_micros", "spent_micros >= 0")
            .rule("asked", "asked >= 0")
            .index("of_month", &["workspace_id", "month"])
            .index("of_project", &["workspace_id", "project_id"])
            .make(manager)
            .await?;
        // The builder writes no index that holds for some rows only.
        let once = "CREATE UNIQUE INDEX visibility_deletions_running_once ON visibility_deletions (project_id) \
                    WHERE ended_at IS NULL";
        manager.get_connection().execute_unprepared(once).await?;
        Ok(())
    }
}

/// The days to count again, and how far the places of a company spread on a day. Every day with a sample or an imported
/// answer starts marked and its count is queued, as no day was ever counted.
pub(crate) struct CreateStaleDays;

impl MigrationName for CreateStaleDays {
    fn name(&self) -> &'static str {
        "m0014_stale_days"
    }
}

const MARK_ALL: &str = "INSERT INTO visibility_stale_days \
     (id, workspace_id, project_id, day, mark, created_at, updated_at) \
     SELECT gen_random_uuid(), workspace_id, project_id, day, gen_random_uuid(), now(), now() FROM ( \
       SELECT workspace_id, project_id, (due_at AT TIME ZONE 'UTC')::date AS day FROM visibility_slots \
       UNION \
       SELECT workspace_id, project_id, (asked_at AT TIME ZONE 'UTC')::date FROM visibility_answers \
         WHERE slot_id IS NULL \
     ) AS days \
     ON CONFLICT DO NOTHING";

/// The projects with a marked day. Nothing else would count those of a paused project: only its planning starts a count.
const MARKED: &str = "SELECT DISTINCT workspace_id, project_id FROM visibility_stale_days";

#[async_trait::async_trait]
impl MigrationTrait for CreateStaleDays {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        NewTable::of_project("visibility_stale_days")
            .column(date(Alias::new("day")))
            .column(uuid(Alias::new("mark")))
            .unique("once", &["workspace_id", "project_id", "day"])
            .make(manager)
            .await?;
        let places = Table::alter()
            .table(Alias::new("visibility_day_companies"))
            .add_column(integer(Alias::new("placed")).default(0))
            .add_column(big_integer(Alias::new("position_squares")).default(0))
            .to_owned();
        manager.alter_table(places).await?;
        manager
            .get_connection()
            .execute_unprepared(MARK_ALL)
            .await?;
        queue_about_each(manager, &ID, &SUMMARISE, MARKED).await
    }
}

/// How long each project keeps its answers. Every project starts by keeping everything: the months that came with a brand
/// were never applied, and any member could write them, so they are nobody's choice to remove answers.
struct CreateRetentions;

impl MigrationName for CreateRetentions {
    fn name(&self) -> &'static str {
        "m0015_retentions"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateRetentions {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        NewTable::of_project("visibility_retentions")
            .column(boolean(Alias::new("chosen")))
            .column(integer_null(Alias::new("months")))
            .column(date_null(Alias::new("removed_through")))
            .column(date_null(Alias::new("gone_through")))
            .column(date_null(Alias::new("leaving_through")))
            .column(date_null(Alias::new("leaves_on")))
            .column(big_integer(Alias::new("removed_answers")))
            .rule(
                "months",
                "months IS NULL OR (chosen AND months BETWEEN 1 AND 1200)",
            )
            .rule("removed_answers", "removed_answers >= 0")
            .rule(
                "gone",
                "gone_through IS NULL OR (removed_through IS NOT NULL AND gone_through <= removed_through)",
            )
            .rule("leaving", "(leaving_through IS NULL) = (leaves_on IS NULL)")
            .unique("once", &["workspace_id", "project_id"])
            .make(manager)
            .await
    }
}

/// How many answers of a day were read for each company, and the sums of the days by week. Every day is counted again. Until then, and for good on a day
/// whose answers left, each answer counts as read for every company there is now, as it did before.
pub(crate) struct CreateDayReads;

impl MigrationName for CreateDayReads {
    fn name(&self) -> &'static str {
        "m0016_day_reads"
    }
}

const AS_BEFORE: &str = "INSERT INTO visibility_day_reads \
     (id, workspace_id, project_id, day, prompt_id, engine_id, country, answers, companies, created_at, updated_at) \
     SELECT gen_random_uuid(), pairs.workspace_id, pairs.project_id, pairs.day, pairs.prompt_id, pairs.engine_id, \
       pairs.country, pairs.answered, tracked.ids, now(), now() \
     FROM visibility_day_pairs AS pairs \
     JOIN (SELECT project_id, array_agg(id ORDER BY id) AS ids FROM visibility_companies GROUP BY project_id) AS tracked \
       ON tracked.project_id = pairs.project_id \
     WHERE pairs.answered > 0";
const READ_AS_BEFORE: &str = "UPDATE visibility_day_pairs SET read = answered";
const READ_OF_ANSWERED: &str = "ALTER TABLE visibility_day_pairs ADD CONSTRAINT visibility_day_pairs_read_answered \
     CHECK (read >= 0 AND read <= answered)";

/// The weeks of the days there are. The days that are counted again add theirs up anew.
const WEEKS_AS_BEFORE: [&str; 3] = [
    "INSERT INTO visibility_week_pairs \
     (id, workspace_id, project_id, week, prompt_id, engine_id, country, planned, answered, read, last_day, last_read, \
      created_at, updated_at) \
     SELECT gen_random_uuid(), workspace_id, project_id, date_trunc('week', day::timestamp)::date AS week, prompt_id, \
       engine_id, country, sum(planned), sum(answered), sum(read), max(day) FILTER (WHERE read > 0), \
       coalesce((array_agg(read ORDER BY day DESC) FILTER (WHERE read > 0))[1], 0), now(), now() \
     FROM visibility_day_pairs GROUP BY workspace_id, project_id, week, prompt_id, engine_id, country",
    "INSERT INTO visibility_week_reads \
     (id, workspace_id, project_id, week, prompt_id, engine_id, country, answers, companies, created_at, updated_at) \
     SELECT gen_random_uuid(), workspace_id, project_id, date_trunc('week', day::timestamp)::date AS week, prompt_id, \
       engine_id, country, sum(answers), companies, now(), now() \
     FROM visibility_day_reads GROUP BY workspace_id, project_id, week, prompt_id, engine_id, country, companies",
    "INSERT INTO visibility_week_companies \
     (id, workspace_id, project_id, week, prompt_id, engine_id, country, company_id, named, recommended, knows_nothing, \
      placed, position_sum, position_squares, first_places, positive, neutral, mixed, negative, created_at, updated_at) \
     SELECT gen_random_uuid(), workspace_id, project_id, date_trunc('week', day::timestamp)::date AS week, prompt_id, \
       engine_id, country, company_id, sum(named), sum(recommended), sum(knows_nothing), sum(placed), \
       sum(position_sum), sum(position_squares), sum(first_places), sum(positive), sum(neutral), sum(mixed), \
       sum(negative), now(), now() \
     FROM visibility_day_companies \
     GROUP BY workspace_id, project_id, week, prompt_id, engine_id, country, company_id",
];

/// A pair in a week.
const WEEK_PAIR: [&str; 6] = [
    "workspace_id",
    "project_id",
    "week",
    "prompt_id",
    "engine_id",
    "country",
];

/// A table of one week of a pair: the pair, then what its days add up to.
fn week_table(name: &'static str) -> NewTable {
    NewTable::of_project(name)
        .column(date(Alias::new("week")))
        .column(uuid(Alias::new("prompt_id")))
        .column(uuid(Alias::new("engine_id")))
        .column(text(Alias::new("country")))
        .refers("prompt_id", "visibility_prompts", ForeignKeyAction::Cascade)
        .refers("engine_id", "visibility_engines", ForeignKeyAction::Cascade)
        .rule("country", COUNTRY)
        .rule("week", "EXTRACT(isodow FROM week) = 1")
        .index("of_prompt", &["prompt_id"])
        .index("of_engine", &["engine_id"])
}

fn week_pairs() -> NewTable {
    week_table("visibility_week_pairs")
        .counts(&["planned", "answered", "read", "last_read"])
        .column(date_null(Alias::new("last_day")))
        .rule("read_answered", "read <= answered")
        .rule(
            "last_day",
            "last_read <= read AND (read > 0) = (last_read > 0) AND (read > 0) = (last_day IS NOT NULL)",
        )
        .unique("once", &WEEK_PAIR)
}

fn week_reads() -> NewTable {
    week_table("visibility_week_reads")
        .column(integer(Alias::new("answers")))
        .column(array(Alias::new("companies"), ColumnType::Uuid))
        .rule("answers", "answers > 0")
        .rule("companies", "cardinality(companies) > 0")
        .index("of_week", &WEEK_PAIR)
}

fn week_companies() -> NewTable {
    week_table("visibility_week_companies")
        .column(uuid(Alias::new("company_id")))
        .counts(&["named", "recommended", "knows_nothing", "placed"])
        .counts(&["first_places", "positive", "neutral", "mixed", "negative"])
        .column(big_integer(Alias::new("position_sum")))
        .column(big_integer(Alias::new("position_squares")))
        .refers(
            "company_id",
            "visibility_companies",
            ForeignKeyAction::Cascade,
        )
        .unique("once", &[&WEEK_PAIR[..], &["company_id"]].concat())
        .index("of_company", &["company_id"])
}

#[async_trait::async_trait]
impl MigrationTrait for CreateDayReads {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        day_table("visibility_day_reads")
            .column(integer(Alias::new("answers")))
            .column(array(Alias::new("companies"), ColumnType::Uuid))
            .rule("answers", "answers > 0")
            .rule("companies", "cardinality(companies) > 0")
            .unique("once", &[&PAIR[..], &["country", "answers"]].concat())
            .make(manager)
            .await?;
        let read = Table::alter()
            .table(Alias::new("visibility_day_pairs"))
            .add_column(integer(Alias::new("read")).default(0))
            .to_owned();
        manager.alter_table(read).await?;
        let conn = manager.get_connection();
        for statement in [AS_BEFORE, READ_AS_BEFORE, READ_OF_ANSWERED] {
            conn.execute_unprepared(statement).await?;
        }
        for table in [week_pairs(), week_reads(), week_companies()] {
            table.make(manager).await?;
        }
        for statement in WEEKS_AS_BEFORE {
            conn.execute_unprepared(statement).await?;
        }
        conn.execute_unprepared(MARK_ALL).await?;
        queue_about_each(manager, &ID, &SUMMARISE, MARKED).await
    }
}

/// Answers are stored in a format that opens several times faster: a search for exact words reads every answer of its
/// filter. A server built without that format keeps the one it has.
struct PackAnswers;

impl MigrationName for PackAnswers {
    fn name(&self) -> &'static str {
        "m0017_pack_answers"
    }
}

const PACK_ANSWERS: &str = "
    DO $$ BEGIN
        ALTER TABLE visibility_answers ALTER COLUMN text SET COMPRESSION lz4;
    EXCEPTION WHEN feature_not_supported THEN NULL;
    END $$";

#[async_trait::async_trait]
impl MigrationTrait for PackAnswers {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let connection = manager.get_connection();
        connection.execute_unprepared(PACK_ANSWERS).await?;
        Ok(())
    }
}

/// What the owner of a project was told of its figures and still holds.
struct CreateNotices;

impl MigrationName for CreateNotices {
    fn name(&self) -> &'static str {
        "m0018_notices"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateNotices {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        NewTable::of_project("visibility_notices")
            .column(text(Alias::new("kind")))
            .column(uuid(Alias::new("subject_id")))
            .one_of("kind", &["drop", "gap", "week"])
            .unique(
                "once",
                &["workspace_id", "project_id", "kind", "subject_id"],
            )
            .make(manager)
            .await
    }
}

/// The answers of a project in the order they were stored, as the data feed reads them.
struct IndexAnswersInOrder;

impl MigrationName for IndexAnswersInOrder {
    fn name(&self) -> &'static str {
        "m0019_answers_in_order"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for IndexAnswersInOrder {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let index = Index::create()
            .name("visibility_answers_in_order")
            .table(Alias::new("visibility_answers"))
            .col(Alias::new("project_id"))
            .col(Alias::new("id"))
            .to_owned();
        manager.create_index(index).await
    }
}

/// The first day an answer of a project set a name apart. It outlives the answers.
struct CreateNamesSeen;

impl MigrationName for CreateNamesSeen {
    fn name(&self) -> &'static str {
        "m0023_names_seen"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateNamesSeen {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        NewTable::of_project("visibility_names_seen")
            .column(text(Alias::new("name_key")))
            .column(date(Alias::new("first_day")))
            .rule("name_key", &length("name_key", 200))
            .unique("once", &["workspace_id", "project_id", "name_key"])
            .make(manager)
            .await
    }
}

/// Which comments a key wrote: their author is the key and no person.
struct MarkCommentsOfKeys;

impl MigrationName for MarkCommentsOfKeys {
    fn name(&self) -> &'static str {
        "m0024_comments_of_keys"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for MarkCommentsOfKeys {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let alter = Table::alter()
            .table(Alias::new("visibility_comments"))
            .add_column(boolean(Alias::new("author_is_key")).default(false))
            .to_owned();
        manager.alter_table(alter).await
    }
}

/// When the names of a company last changed: a verdict older than that is given again. Empty for a company that was not
/// saved since, whose last change counts instead.
struct AddNamesChangedAt;

impl MigrationName for AddNamesChangedAt {
    fn name(&self) -> &'static str {
        "m0025_names_changed_at"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AddNamesChangedAt {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let alter = Table::alter()
            .table(Alias::new("visibility_companies"))
            .add_column(timestamp_with_time_zone_null(Alias::new(
                "names_changed_at",
            )))
            .to_owned();
        manager.alter_table(alter).await
    }
}

/// The days on which a person changed how the answers are read, for the trend.
struct CreateSettingDays;

impl MigrationName for CreateSettingDays {
    fn name(&self) -> &'static str {
        "m0026_setting_days"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateSettingDays {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        NewTable::of_project("visibility_setting_days")
            .column(date(Alias::new("day")))
            .column(text(Alias::new("kind")))
            .one_of("kind", &["names", "domains", "judge"])
            .unique("once", &["workspace_id", "project_id", "day", "kind"])
            .make(manager)
            .await
    }
}

/// The model that reads the answers stands with the brand, where a person chooses it. A draft of the set-up does not
/// change it.
struct AddBrandJudge;

impl MigrationName for AddBrandJudge {
    fn name(&self) -> &'static str {
        "m0027_brand_judge"
    }
}

/// How many of the answers behind a search were read for the brand, on the days there are: no more than were read for
/// it on that prompt, engine and country.
pub(crate) const SEARCHES_AS_BEFORE: [&str; 2] = [
    "UPDATE visibility_day_searches SET answers_read = answers_naming_brand",
    "UPDATE visibility_day_searches AS searched \
     SET answers_read = greatest(searched.answers_naming_brand, least(searched.answers, reads.answers)) \
     FROM visibility_day_reads AS reads \
     JOIN visibility_companies AS brand ON brand.workspace_id = reads.workspace_id \
       AND brand.project_id = reads.project_id AND brand.kind = 'brand' AND brand.id = ANY (reads.companies) \
     WHERE reads.workspace_id = searched.workspace_id AND reads.project_id = searched.project_id \
       AND reads.day = searched.day AND reads.prompt_id = searched.prompt_id \
       AND reads.engine_id = searched.engine_id AND reads.country = searched.country",
];
const SEARCHES_READ: &str = "ALTER TABLE visibility_day_searches ADD CONSTRAINT visibility_day_searches_answers_read \
     CHECK (answers_read >= 0 AND answers_read <= answers)";

/// Until now the model of the newest set-up run read the answers. A project keeps the one of its last draft.
pub(crate) const JUDGES_AS_BEFORE: &str = "UPDATE visibility_brands AS brand \
     SET judge_plugin_id = run.plugin_id, judge_model = run.chosen_model \
     FROM ( \
       SELECT DISTINCT ON (workspace_id, project_id) workspace_id, project_id, plugin_id, chosen_model \
       FROM visibility_setup_runs WHERE state = 'done' \
       ORDER BY workspace_id, project_id, created_at DESC, id DESC \
     ) AS run \
     WHERE run.workspace_id = brand.workspace_id AND run.project_id = brand.project_id";

#[async_trait::async_trait]
impl MigrationTrait for AddBrandJudge {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let table = "visibility_brands";
        let named = |column: &str, most: u32| {
            let mut definition = text_null(Alias::new(column));
            definition.check((
                format!("{table}_{column}"),
                Expr::cust(length(column, most)),
            ));
            definition
        };
        let brands = Table::alter()
            .table(Alias::new(table))
            .add_column(named("judge_plugin_id", 120))
            .add_column(named("judge_model", 200))
            .to_owned();
        manager.alter_table(brands).await?;
        let connection = manager.get_connection();
        connection.execute_unprepared(JUDGES_AS_BEFORE).await?;
        let searches = Table::alter()
            .table(Alias::new("visibility_day_searches"))
            .add_column(integer(Alias::new("answers_read")).default(0))
            .to_owned();
        manager.alter_table(searches).await?;
        for statement in SEARCHES_AS_BEFORE {
            connection.execute_unprepared(statement).await?;
        }
        connection.execute_unprepared(SEARCHES_READ).await?;
        Ok(())
    }
}

const INTENTS: [&str; 4] = ["learn", "compare", "choose", "use"];
const STAGES: [&str; 4] = ["awareness", "consideration", "decision", "retention"];

/// The rule that a column takes one of these values.
fn one_of_values(column: &str, values: &[&str]) -> String {
    let values: Vec<String> = values.iter().map(|value| format!("'{value}'")).collect();
    format!("{column} IN ({})", values.join(", "))
}

/// A text column that may be empty and otherwise takes one of these values.
fn checked(table: &str, column: &str, values: &[&str]) -> sea_orm::sea_query::ColumnDef {
    let rule = one_of_values(column, values);
    let mut definition = text_null(Alias::new(column));
    definition.check((format!("{table}_{column}_kind"), Expr::cust(rule)));
    definition
}

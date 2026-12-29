// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.
//!
//! Every table holds data of workspaces, has its id first and its two times last, and a first index that starts with
//! `workspace_id`. A row that belongs to a project carries `project_id`; the project lives in another module, so it is
//! no reference, and the data plan takes the rows of a project along with it.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{
    Alias, Check, ColumnDef, Expr, ForeignKey, ForeignKeyAction, ForeignKeyCreateStatement, Index,
    IndexCreateStatement, Table, TableCreateStatement,
};
use sea_orm_migration::schema::{
    big_integer, big_integer_null, boolean, date, date_null, double, integer, json_binary, pk_uuid,
    text, text_null, timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![Box::new(CreateTables), Box::new(Social)]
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

    /// A table whose rows belong to one connection, and go when it goes.
    fn of_connection(mut self) -> Self {
        self.statement.col(uuid(Alias::new("connection_id")));
        self.refers("connection_id", CONNECTIONS, ForeignKeyAction::Cascade)
    }

    fn column(mut self, column: ColumnDef) -> Self {
        self.statement.col(column);
        self
    }

    /// A rule every row keeps, named after the table and the rule.
    fn rule(mut self, name: &str, rule: &str) -> Self {
        let name = Alias::new(format!("{}_{name}", self.name));
        let check = Check::named(name, Expr::cust(rule.to_owned()));
        self.statement.check(check);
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

    /// Every column of `columns` is a large count, never below zero.
    fn big_counts(mut self, columns: &[&str]) -> Self {
        for column in columns {
            self.statement.col(big_integer(Alias::new(*column)));
            self = self.rule(column, &format!("{column} >= 0"));
        }
        self
    }

    /// Every column of `columns` is a large count a source may not give: empty then, never below zero.
    fn measures(mut self, columns: &[&str]) -> Self {
        for column in columns {
            self.statement.col(big_integer_null(Alias::new(*column)));
            self = self.rule(column, &format!("{column} IS NULL OR {column} >= 0"));
        }
        self
    }

    /// Makes it with its two times, its workspace, its row policy and its indexes.
    async fn make(mut self, manager: &SchemaManager<'_>) -> Result<(), DbErr> {
        self.statement
            .col(timestamp_with_time_zone(Alias::new("created_at")))
            .col(timestamp_with_time_zone(Alias::new("updated_at")));
        create_workspace_table(manager, self.statement).await?;
        for index in self.indexes {
            manager.create_index(index).await?;
        }
        Ok(())
    }
}

/// A text of one to `most` characters.
fn length(column: &str, most: u32) -> String {
    format!("char_length({column}) BETWEEN 1 AND {most}")
}

/// A text of up to `most` characters, which may be empty.
fn at_most(column: &str, most: u32) -> String {
    format!("char_length({column}) <= {most}")
}

const CONNECTIONS: &str = "site_data_connections";
const COUNTRY: &str = "country ~ '^([A-Z]{2,3})?$'";
const DEVICES: [&str; 4] = ["desktop", "mobile", "tablet", "unknown"];
const SEARCH_TYPES: [&str; 6] = ["web", "image", "video", "news", "discover", "google_news"];
const DATA: [&str; 2] = ["search", "visits"];
const ADDRESS: &str = "~ '^https?://[^[:space:]]+$'";
const CHANNELS: [&str; 8] = [
    "organic_search",
    "answer_engine",
    "paid_search",
    "referral",
    "social",
    "email",
    "direct",
    "other",
];

struct CreateTables;

impl MigrationName for CreateTables {
    fn name(&self) -> &'static str {
        "m0001_tables"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateTables {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        connections().make(manager).await?;
        day_states().make(manager).await?;
        search_days().make(manager).await?;
        search_totals().make(manager).await?;
        visit_days().make(manager).await?;
        index_states().make(manager).await?;
        quota_days().make(manager).await?;
        imports().make(manager).await?;
        brand_terms().make(manager).await
    }
}

fn connections() -> NewTable {
    NewTable::of_project(CONNECTIONS)
        .column(text(Alias::new("site_host")))
        .column(text(Alias::new("plugin_id")))
        .column(uuid_null(Alias::new("account_id")))
        .column(text(Alias::new("property")))
        .column(text(Alias::new("property_label")))
        .column(text(Alias::new("scope_kind")))
        .column(text(Alias::new("scope_value")))
        .column(boolean(Alias::new("gives_search")))
        .column(boolean(Alias::new("gives_visits")))
        .column(boolean(Alias::new("gives_index")))
        .column(text_null(Alias::new("engine")))
        .column(text(Alias::new("state")))
        .column(text_null(Alias::new("state_reason")))
        .column(big_integer(Alias::new("revision")))
        .rule(
            "site_host",
            "site_host ~ '^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$'",
        )
        .rule("plugin_id", &length("plugin_id", 200))
        .rule("property", &length("property", 2048))
        .rule("property_label", &length("property_label", 500))
        .one_of("scope_kind", &["domain", "prefix", "site"])
        .rule("scope_value", &length("scope_value", 2048))
        .rule("gives", "gives_search OR gives_visits OR gives_index")
        .rule(
            "engine",
            "engine IS NULL OR char_length(engine) BETWEEN 1 AND 40",
        )
        .one_of("state", &["first_import", "ready", "refused", "off"])
        .rule(
            "state_reason",
            "state_reason IS NULL OR char_length(state_reason) BETWEEN 1 AND 500",
        )
        .rule("revision", "revision >= 0")
        .unique("once", &["workspace_id", "project_id", "plugin_id"])
}

fn day_states() -> NewTable {
    NewTable::new("site_data_day_states")
        .of_connection()
        .column(text(Alias::new("data")))
        .column(date(Alias::new("day")))
        .column(text(Alias::new("state")))
        .column(boolean(Alias::new("settled")))
        .counts(&["row_count", "attempts"])
        .column(timestamp_with_time_zone_null(Alias::new("read_at")))
        .column(text_null(Alias::new("reason")))
        .one_of("data", &DATA)
        .one_of("state", &["waiting", "read", "cut", "empty", "failed"])
        .rule(
            "reason",
            "reason IS NULL OR char_length(reason) BETWEEN 1 AND 500",
        )
        .unique("once", &["workspace_id", "connection_id", "data", "day"])
}

fn search_days() -> NewTable {
    NewTable::of_project("site_data_search_days")
        .of_connection()
        .column(date(Alias::new("day")))
        .column(text(Alias::new("search_type")))
        .column(text(Alias::new("query")))
        .column(text(Alias::new("page")))
        .column(text(Alias::new("country")))
        .column(text(Alias::new("device")))
        .big_counts(&["clicks", "impressions"])
        .column(double(Alias::new("position_sum")))
        .one_of("search_type", &SEARCH_TYPES)
        .rule("query", &at_most("query", 2000))
        .rule(
            "page",
            &format!("page {ADDRESS} AND char_length(page) <= 2048"),
        )
        .rule("country", COUNTRY)
        .one_of("device", &DEVICES)
        .rule("clicks_shown", "clicks <= impressions")
        .rule("position_sum", "position_sum >= impressions")
        .index("by_project", &["workspace_id", "project_id", "day"])
        .index("by_connection", &["workspace_id", "connection_id", "day"])
}

fn search_totals() -> NewTable {
    NewTable::of_project("site_data_search_totals")
        .of_connection()
        .column(date(Alias::new("day")))
        .column(text(Alias::new("search_type")))
        .column(text(Alias::new("country")))
        .column(text(Alias::new("device")))
        .big_counts(&["clicks", "impressions"])
        .column(double(Alias::new("position_sum")))
        .one_of("search_type", &SEARCH_TYPES)
        .rule("country", COUNTRY)
        .one_of("device", &DEVICES)
        .rule("clicks_shown", "clicks <= impressions")
        .rule("position_sum", "position_sum >= impressions")
        .unique(
            "once",
            &[
                "workspace_id",
                "connection_id",
                "day",
                "search_type",
                "country",
                "device",
            ],
        )
        .index("by_project", &["workspace_id", "project_id", "day"])
}

fn visit_days() -> NewTable {
    NewTable::of_project("site_data_visit_days")
        .of_connection()
        .column(date(Alias::new("day")))
        .column(text(Alias::new("page")))
        .column(text(Alias::new("channel")))
        .column(text_null(Alias::new("source_channel")))
        .column(text_null(Alias::new("source")))
        .measures(&["sessions", "users", "key_events", "revenue_micros"])
        .column(text_null(Alias::new("currency")))
        .rule("page", &length("page", 2048))
        .one_of("channel", &CHANNELS)
        .rule("source_channel", "source_channel IS NULL OR char_length(source_channel) BETWEEN 1 AND 200")
        .rule("source", "source IS NULL OR char_length(source) BETWEEN 1 AND 500")
        .rule("currency", "(currency IS NULL) = (revenue_micros IS NULL) AND (currency IS NULL OR currency ~ '^[A-Z]{3}$')")
        .index("by_project", &["workspace_id", "project_id", "day"])
        .index("by_connection", &["workspace_id", "connection_id", "day"])
}

fn index_states() -> NewTable {
    NewTable::of_project("site_data_index_states")
        .of_connection()
        .column(text(Alias::new("page")))
        .column(text(Alias::new("state")))
        .column(text_null(Alias::new("verdict")))
        .column(text_null(Alias::new("coverage")))
        .column(timestamp_with_time_zone_null(Alias::new("last_crawl_at")))
        .column(text_null(Alias::new("report_link")))
        .column(timestamp_with_time_zone_null(Alias::new("checked_at")))
        .column(timestamp_with_time_zone_null(Alias::new("next_check_at")))
        .column(text(Alias::new("asked_by")))
        .column(text_null(Alias::new("reason")))
        .counts(&["attempts"])
        .rule(
            "page",
            &format!("page {ADDRESS} AND char_length(page) <= 2048"),
        )
        .one_of("state", &["waiting", "indexed", "not_indexed", "failed"])
        .rule(
            "verdict",
            "verdict IS NULL OR char_length(verdict) BETWEEN 1 AND 100",
        )
        .rule(
            "coverage",
            "coverage IS NULL OR char_length(coverage) BETWEEN 1 AND 500",
        )
        .rule(
            "report_link",
            "report_link IS NULL OR report_link ~ '^https://[^[:space:]]+$'",
        )
        .one_of("asked_by", &["person", "agent", "schedule", "module"])
        .rule(
            "reason",
            "reason IS NULL OR char_length(reason) BETWEEN 1 AND 500",
        )
        .unique("once", &["workspace_id", "connection_id", "page"])
        .index("due", &["workspace_id", "state", "next_check_at"])
}

fn quota_days() -> NewTable {
    NewTable::new("site_data_quota_days")
        .of_connection()
        .column(date(Alias::new("day")))
        .column(text(Alias::new("kind")))
        .counts(&["used", "used_by_people"])
        .one_of("kind", &["inspect"])
        .rule("used_by_people_within", "used_by_people <= used")
        .unique("once", &["workspace_id", "connection_id", "day", "kind"])
}

fn imports() -> NewTable {
    NewTable::new("site_data_imports")
        .of_connection()
        .column(text(Alias::new("kind")))
        .column(text(Alias::new("data")))
        .column(date(Alias::new("from_day")))
        .column(date(Alias::new("to_day")))
        .column(date_null(Alias::new("next_day")))
        .column(text(Alias::new("state")))
        .counts(&["days_done", "days_total"])
        .column(text_null(Alias::new("reason")))
        .column(timestamp_with_time_zone_null(Alias::new("started_at")))
        .column(timestamp_with_time_zone_null(Alias::new("finished_at")))
        .one_of("kind", &["first", "daily", "repair"])
        .one_of("data", &DATA)
        .rule("days", "from_day <= to_day AND days_done <= days_total")
        .one_of("state", &["waiting", "running", "done", "failed"])
        .rule(
            "reason",
            "reason IS NULL OR char_length(reason) BETWEEN 1 AND 500",
        )
        .index(
            "of_connection",
            &["workspace_id", "connection_id", "created_at"],
        )
}

fn brand_terms() -> NewTable {
    NewTable::of_project("site_data_brand_terms")
        .column(text(Alias::new("term")))
        .column(text(Alias::new("term_key")))
        .rule("term", &length("term", 60))
        .rule("term_key", &length("term_key", 60))
        .unique("once", &["workspace_id", "project_id", "term_key"])
}

struct Social;

impl MigrationName for Social {
    fn name(&self) -> &'static str {
        "m0002_social"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Social {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        social_profiles().make(manager).await?;
        of_profile("site_data_social_readings")
            .column(date(Alias::new("day")))
            .measures(&["followers"])
            .unique("once", &["workspace_id", "profile_id", "day"])
            .index("period", &["workspace_id", "project_id", "day"])
            .make(manager)
            .await?;
        of_profile("site_data_social_posts")
            .column(text(Alias::new("external_id")))
            .column(text(Alias::new("url")))
            .column(text(Alias::new("text")))
            .column(timestamp_with_time_zone(Alias::new("published")))
            .measures(&["views", "likes", "comments", "shares"])
            .column(boolean(Alias::new("reply")))
            .column(text_null(Alias::new("thread")))
            .rule("external_id", &length("external_id", 512))
            .rule("url", "url ~ '^https://[^[:space:]]+$'")
            .rule("thread", "reply = (thread IS NOT NULL)")
            .unique("once", &["workspace_id", "profile_id", "external_id"])
            .index("period", &["workspace_id", "project_id", "published"])
            .make(manager)
            .await?;
        NewTable::new("site_data_social_budgets")
            .big_counts(&["daily_cents", "spent_micros"])
            .column(date(Alias::new("day")))
            .column(boolean(Alias::new("halted")))
            .unique("once", &["workspace_id"])
            .make(manager)
            .await
    }
}

const SOCIAL_PROFILES: &str = "site_data_social_profiles";

fn of_profile(table: &'static str) -> NewTable {
    NewTable::of_project(table)
        .column(uuid(Alias::new("profile_id")))
        .refers("profile_id", SOCIAL_PROFILES, ForeignKeyAction::Cascade)
}

fn social_profiles() -> NewTable {
    NewTable::of_project(SOCIAL_PROFILES)
        .column(text(Alias::new("network")))
        .column(text(Alias::new("handle")))
        .column(text_null(Alias::new("competitor")))
        .column(text_null(Alias::new("name")))
        .measures(&["followers"])
        .column(boolean(Alias::new("active")))
        .column(boolean(Alias::new("paused")))
        .column(timestamp_with_time_zone_null(Alias::new("last_attempt")))
        .column(timestamp_with_time_zone_null(Alias::new("last_success")))
        .column(text_null(Alias::new("error")))
        .column(json_binary(Alias::new("progress")))
        .one_of(
            "network",
            &[
                "x",
                "instagram",
                "youtube",
                "tiktok",
                "facebook",
                "linkedin",
            ],
        )
        .rule("handle", &length("handle", 128))
        .unique("once", &["workspace_id", "project_id", "network", "handle"])
}

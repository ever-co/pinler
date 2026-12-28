// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.
//!
//! Every key starts with the workspace. The three tables of `known.rs` are named here as text, because their entities are
//! private there.

use ever_pinler_db::{DbErr, create_workspace_table, reference_to_workspace};
use sea_orm::sea_query::{
    Alias, Check, ConditionalStatement as _, Expr, ExprTrait as _, ForeignKey, ForeignKeyAction,
    Index, Query, Table,
};
use sea_orm_migration::schema::{
    big_integer, big_integer_null, blob, boolean, boolean_null, date_null, integer, integer_null,
    json_binary, json_binary_null, text, text_null, timestamp_with_time_zone,
    timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::known;
use crate::tables::{
    NIGHTS, company, compare, duplicate, fact, field, merge, night, note, person, position,
    relation, settings, source, tag, tagged,
};

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(CreatePeople),
        Box::new(CreateTagsAndFields),
        Box::new(CreateNotes),
        Box::new(CreateFacts),
        Box::new(CreateCompanies),
        Box::new(CreatePositions),
        Box::new(CreateDuplicates),
        Box::new(FindFactsOfOne),
        Box::new(CreateMerges),
    ]
}

fn limit(name: &'static str, rule: &'static str) -> Check {
    Check::named(name, Expr::cust(rule))
}

struct CreatePeople;

impl MigrationName for CreatePeople {
    fn name(&self) -> &'static str {
        "m0001_people"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePeople {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_known(manager).await?;
        create_persons(manager).await?;
        create_sources(manager).await?;
        create_settings(manager).await
    }
}

async fn create_known(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let workspaces = Table::create()
        .table("people_workspaces")
        .col(blob("mark_key"))
        .primary_key(Index::create().col("workspace_id"))
        .to_owned();
    create_workspace_table(manager, workspaces).await?;
    let former_keys = Table::create()
        .table("people_former_keys")
        .col(uuid("id"))
        .col(blob("mark_key"))
        .primary_key(Index::create().col("workspace_id").col("id"))
        .to_owned();
    create_workspace_table(manager, former_keys).await?;
    // Whoever has a mark of a former key goes where the key goes, and the key does not go before them.
    let mut made_with = ForeignKey::create()
        .name("people_contacts_made_with")
        .from("people_contacts", ("workspace_id", "former_key"))
        .to("people_former_keys", ("workspace_id", "id"))
        .on_update(ForeignKeyAction::Cascade)
        .to_owned();
    let contacts = Table::create()
        .table("people_contacts")
        .col(uuid("id"))
        .col(text("kind"))
        .col(blob("mark"))
        .col(uuid_null("former_key"))
        .col(text("erased"))
        .primary_key(Index::create().col("workspace_id").col("id"))
        .foreign_key(&mut made_with)
        .check(limit(
            "people_contacts_kind",
            "kind IN ('address', 'login')",
        ))
        .check(limit("people_contacts_mark", "octet_length(mark) = 32"))
        .check(limit(
            "people_contacts_erased",
            "erased IN ('no', 'yes', 'back')",
        ))
        .check(limit(
            "people_contacts_former_key",
            "former_key IS NULL OR erased <> 'no'",
        ))
        .to_owned();
    create_workspace_table(manager, contacts).await?;
    let one_a_mark = Index::create()
        .name("people_contacts_one_a_mark")
        .table("people_contacts")
        .col("workspace_id")
        .col("mark")
        .unique()
        .to_owned();
    manager.create_index(one_a_mark).await
}

async fn create_persons(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use person::Column as C;
    // A person who moves to another workspace takes their rows along, and nobody goes before their rows are gone.
    let mut of_the_workspace = ForeignKey::create()
        .name("people_persons_contact")
        .from(person::Entity, (C::WorkspaceId, C::ContactId))
        .to("people_contacts", ("workspace_id", "id"))
        .on_update(ForeignKeyAction::Cascade)
        .to_owned();
    let persons = Table::create()
        .table(person::Entity)
        .col(uuid(C::ProjectId))
        .col(uuid(C::ContactId))
        .col(text_null(C::Address))
        .col(text_null(C::AddressSite))
        .col(text_null(C::FirstAddress))
        .col(text_null(C::Host))
        .col(text_null(C::Login))
        .col(text_null(C::Link))
        .col(text_null(C::Name))
        .col(text_null(C::FirstName))
        .col(text_null(C::LastName))
        .col(text_null(C::NameForm))
        .col(text_null(C::Company))
        .col(uuid_null(C::CompanyId))
        .col(text_null(C::Phone))
        .col(text_null(C::Country))
        .col(text_null(C::Language))
        .col(text_null(C::TimeZone))
        .col(text_null(C::Note))
        .col(json_binary(C::OwnFields))
        .col(text(C::Basis))
        .col(text(C::SourceKind))
        .col(integer(C::SourceCount))
        .col(text(C::AddressState))
        .col(timestamp_with_time_zone_null(C::AddressCheckedAt))
        .col(boolean(C::Test))
        .col(boolean(C::Internal))
        .col(boolean(C::Example))
        .col(text(C::SearchForm))
        .col(timestamp_with_time_zone_null(C::LastHeardAt))
        .col(timestamp_with_time_zone_null(C::LastWrittenAt))
        .col(date_null(C::ToldBy))
        .col(uuid_null(C::MergedInto))
        .col(timestamp_with_time_zone_null(C::RemovedAt))
        .col(timestamp_with_time_zone_null(C::CheckSegmentsSince))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone(C::UpdatedAt))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::ProjectId)
                .col(C::ContactId),
        )
        .foreign_key(&mut of_the_workspace)
        .check(limit(
            "people_persons_known_by",
            "address IS NOT NULL OR login IS NOT NULL",
        ))
        .check(limit(
            "people_persons_address",
            "(address IS NULL) = (address_site IS NULL) AND length(address) <= 254 AND length(first_address) <= 254",
        ))
        .check(limit(
            "people_persons_login",
            "(host IS NULL) = (login IS NULL) AND (host IS NULL) = (link IS NULL)",
        ))
        .check(limit(
            "people_persons_name",
            "(name IS NULL) = (name_form IS NULL)",
        ))
        .check(limit("people_persons_country", "country ~ '^[A-Z]{2}$'"))
        .check(limit("people_persons_basis", BASES))
        .check(limit(
            "people_persons_source_kind",
            "source_kind IN ('signed-up', 'imported', 'typed', 'page', 'tool', 'wrote-to-us', 'synced')",
        ))
        .check(limit(
            "people_persons_source_count",
            "source_count >= 0",
        ))
        .check(limit(
            "people_persons_address_state",
            "address_state IN ('not-checked', 'checked', 'no-mail-server', 'throw-away') AND (address_state = 'not-checked') = (address_checked_at IS NULL)",
        ))
        .check(limit(
            "people_persons_own_fields",
            "jsonb_typeof(own_fields) = 'object'",
        ))
        .check(limit(
            "people_persons_merged_into",
            "merged_into <> contact_id",
        ))
        .to_owned();
    create_workspace_table(manager, persons).await?;
    index_persons(manager).await
}

async fn index_persons(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use person::Column as C;
    // A move and an erase ask for one person in every project.
    let everywhere = Index::create()
        .name("people_persons_by_contact")
        .table(person::Entity)
        .col(C::WorkspaceId)
        .col(C::ContactId)
        .to_owned();
    manager.create_index(everywhere).await?;
    let led_to = Index::create()
        .name("people_persons_by_merged_into")
        .table(person::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::MergedInto)
        .and_where(Expr::col(C::MergedInto).is_not_null())
        .to_owned();
    manager.create_index(led_to).await
}

const BASES: &str = "basis IN ('consent', 'customer', 'asked-us', 'business-contact', 'none')";

async fn create_sources(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use source::Column as C;
    let sources = Table::create()
        .table(source::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Subject))
        .col(uuid(C::SubjectId))
        .col(text(C::Kind))
        .col(text_null(C::Host))
        .col(text(C::Place))
        .col(text_null(C::Link))
        .col(text(C::Basis))
        .col(text(C::AllowsMail))
        .col(boolean(C::GaveAddress))
        .col(uuid_null(C::RunId))
        .col(timestamp_with_time_zone(C::ReadAt))
        .col(json_binary(C::NotedBy))
        .col(timestamp_with_time_zone_null(C::ToldAt))
        .col(timestamp_with_time_zone_null(C::StruckAt))
        .col(text_null(C::StruckWhy))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "people_sources_subject",
            "subject IN ('person', 'company')",
        ))
        .check(limit(
            "people_sources_kind",
            "kind IN ('signed-up', 'imported', 'typed', 'page', 'tool', 'wrote-to-us', 'synced')",
        ))
        .check(limit(
            "people_sources_host",
            "host IS NOT NULL OR kind NOT IN ('page', 'tool')",
        ))
        .check(limit("people_sources_place", "length(place) <= 500"))
        .check(limit("people_sources_basis", BASES))
        .check(limit(
            "people_sources_allows_mail",
            "allows_mail IN ('yes', 'no', 'unknown')",
        ))
        .check(limit(
            "people_sources_gave_address",
            "NOT gave_address OR subject = 'person'",
        ))
        .check(limit(
            "people_sources_struck",
            "(struck_at IS NULL) = (struck_why IS NULL) AND length(struck_why) <= 500",
        ))
        .to_owned();
    create_workspace_table(manager, sources).await?;
    let of_a_subject = Index::create()
        .name("people_sources_by_subject")
        .table(source::Entity)
        .col(C::WorkspaceId)
        .col(C::Subject)
        .col(C::SubjectId)
        .col(C::ProjectId)
        .to_owned();
    manager.create_index(of_a_subject).await
}

async fn create_settings(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use settings::Column as C;
    let settings = Table::create()
        .table(settings::Entity)
        .col(uuid(C::ProjectId))
        .col(boolean(C::MergeWhenSure))
        .col(boolean(C::KeepUntold))
        .col(text_null(C::KeepUntoldWhy))
        .col(json_binary(C::By))
        .col(timestamp_with_time_zone(C::At))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::ProjectId))
        .check(limit(
            "people_settings_keep_untold",
            "keep_untold = (keep_untold_why IS NOT NULL) AND length(keep_untold_why) BETWEEN 1 AND 500",
        ))
        .to_owned();
    create_workspace_table(manager, settings).await
}

struct CreateTagsAndFields;

impl MigrationName for CreateTagsAndFields {
    fn name(&self) -> &'static str {
        "m0002_people_tags_and_fields"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateTagsAndFields {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_tags(manager).await?;
        create_tagged(manager).await?;
        create_fields(manager).await
    }
}

async fn create_tags(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use tag::Column as C;
    let tags = Table::create()
        .table(tag::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Name))
        .col(text(C::Form))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "people_tags_name",
            "length(name) BETWEEN 1 AND 60 AND length(form) >= 1",
        ))
        .to_owned();
    create_workspace_table(manager, tags).await?;
    let one_a_form = Index::create()
        .name("people_tags_one_a_form")
        .table(tag::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::Form)
        .unique()
        .to_owned();
    manager.create_index(one_a_form).await
}

async fn create_tagged(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use tagged::Column as C;
    // A tag that goes takes its rows along, and so does one that moves to another workspace.
    let mut of_the_tag = ForeignKey::create()
        .name("people_tagged_tag")
        .from(tagged::Entity, (C::WorkspaceId, C::TagId))
        .to(tag::Entity, (tag::Column::WorkspaceId, tag::Column::Id))
        .on_update(ForeignKeyAction::Cascade)
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned();
    let tagged = Table::create()
        .table(tagged::Entity)
        .col(uuid(C::TagId))
        .col(text(C::Subject))
        .col(uuid(C::SubjectId))
        .col(uuid(C::ProjectId))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::TagId)
                .col(C::Subject)
                .col(C::SubjectId),
        )
        .foreign_key(&mut of_the_tag)
        .check(limit(
            "people_tagged_subject",
            "subject IN ('person', 'company')",
        ))
        .to_owned();
    create_workspace_table(manager, tagged).await?;
    let of_a_subject = Index::create()
        .name("people_tagged_by_subject")
        .table(tagged::Entity)
        .col(C::WorkspaceId)
        .col(C::Subject)
        .col(C::SubjectId)
        .col(C::ProjectId)
        .to_owned();
    manager.create_index(of_a_subject).await
}

async fn create_fields(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use field::Column as C;
    let fields = Table::create()
        .table(field::Entity)
        .col(uuid(C::ProjectId))
        .col(text(C::Key))
        .col(text(C::Label))
        .col(integer(C::Position))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::ProjectId)
                .col(C::Key),
        )
        .check(limit("people_fields_position", "position BETWEEN 1 AND 50"))
        .to_owned();
    create_workspace_table(manager, fields).await?;
    let one_a_place = Index::create()
        .name("people_fields_one_a_place")
        .table(field::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::Position)
        .unique()
        .to_owned();
    manager.create_index(one_a_place).await
}

struct CreateNotes;

impl MigrationName for CreateNotes {
    fn name(&self) -> &'static str {
        "m0003_people_notes"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateNotes {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_notes(manager).await?;
        index_the_list(manager).await
    }
}

async fn create_notes(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use note::Column as C;
    let notes = Table::create()
        .table(note::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Subject))
        .col(uuid(C::SubjectId))
        .col(text(C::Text))
        .col(json_binary(C::WrittenBy))
        .col(timestamp_with_time_zone(C::WrittenAt))
        .col(timestamp_with_time_zone_null(C::ChangedAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "people_notes_subject",
            "subject IN ('person', 'company')",
        ))
        .check(limit(
            "people_notes_text",
            "length(text) BETWEEN 1 AND 5000",
        ))
        .to_owned();
    create_workspace_table(manager, notes).await?;
    let of_a_subject = Index::create()
        .name("people_notes_by_subject")
        .table(note::Entity)
        .col(C::WorkspaceId)
        .col(C::Subject)
        .col(C::SubjectId)
        .col(C::ProjectId)
        .to_owned();
    manager.create_index(of_a_subject).await
}

/// The list of a project starts with whoever came last, and is read by name as often.
async fn index_the_list(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use person::Column as C;
    for (name, column) in [
        ("people_persons_by_added", C::CreatedAt),
        ("people_persons_by_name", C::NameForm),
    ] {
        let index = Index::create()
            .name(name)
            .table(person::Entity)
            .col(C::WorkspaceId)
            .col(C::ProjectId)
            .col(column)
            .and_where(Expr::col(C::MergedInto).is_null())
            .and_where(Expr::col(C::RemovedAt).is_null())
            .to_owned();
        manager.create_index(index).await?;
    }
    Ok(())
}

struct CreateFacts;

impl MigrationName for CreateFacts {
    fn name(&self) -> &'static str {
        "m0004_people_facts"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateFacts {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_facts(manager).await?;
        index_facts(manager).await?;
        let kinds = Table::alter()
            .table(field::Entity)
            .add_column(text(field::Column::Kind).default("text"))
            .add_column(json_binary(field::Column::Choices).default(Expr::cust("'[]'::jsonb")))
            .add_column(timestamp_with_time_zone_null(field::Column::RemovedAt))
            .modify_column(integer_null(field::Column::Position))
            .to_owned();
        manager.alter_table(kinds).await
    }
}

async fn create_facts(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use fact::Column as C;
    let facts = Table::create()
        .table(fact::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Subject))
        .col(uuid(C::SubjectId))
        .col(text(C::Name))
        .col(uuid_null(C::About))
        .col(text(C::Kind))
        .col(text_null(C::Text))
        .col(text_null(C::Form))
        .col(big_integer_null(C::Number))
        .col(date_null(C::Day))
        .col(boolean_null(C::Flag))
        .col(text(C::State))
        .col(json_binary(C::Source))
        .col(json_binary(C::SetBy))
        .col(timestamp_with_time_zone(C::ObservedAt))
        .col(timestamp_with_time_zone_null(C::EndsAt))
        .col(timestamp_with_time_zone(C::WrittenAt))
        .col(timestamp_with_time_zone_null(C::ClearedAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "people_facts_subject",
            "subject IN ('person', 'company')",
        ))
        .check(limit(
            "people_facts_kind",
            "kind IN ('text', 'number', 'day', 'yes-or-no', 'choice')",
        ))
        .check(limit(
            "people_facts_state",
            "state IN ('current', 'earlier')",
        ))
        .check(limit(
            "people_facts_value",
            "(kind IN ('text', 'choice')) = (text IS NOT NULL) AND (text IS NULL) = (form IS NULL) AND (kind = 'number') = (number IS NOT NULL) AND (kind = 'day') = (day IS NOT NULL) AND (kind = 'yes-or-no') = (flag IS NOT NULL)",
        ))
        .check(limit("people_facts_text", "length(text) <= 500"))
        .check(limit(
            "people_facts_cleared",
            "cleared_at IS NULL OR state = 'earlier'",
        ))
        .to_owned();
    create_workspace_table(manager, facts).await
}

async fn index_facts(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use fact::Column as C;
    let current = || Expr::col(C::State).eq("current");
    // One value of each field about each thing stands. In an index nothing is never the same as nothing, so what is about
    // nothing has one of its own.
    let one = Index::create()
        .name("people_facts_one_of_each")
        .table(fact::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::SubjectId)
        .col(C::Name)
        .unique()
        .and_where(current())
        .and_where(Expr::col(C::About).is_null())
        .to_owned();
    manager.create_index(one).await?;
    let one_about = Index::create()
        .name("people_facts_one_about_each")
        .table(fact::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::SubjectId)
        .col(C::Name)
        .col(C::About)
        .unique()
        .and_where(current())
        .and_where(Expr::col(C::About).is_not_null())
        .to_owned();
    manager.create_index(one_about).await?;
    let earlier = Index::create()
        .name("people_facts_earlier")
        .table(fact::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::SubjectId)
        .and_where(Expr::col(C::State).eq("earlier"))
        .to_owned();
    manager.create_index(earlier).await?;
    // A rule asks for everybody with a value, so these begin with the field and not with the person.
    let by_text = Index::create()
        .name("people_facts_by_text")
        .table(fact::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::Name)
        .col(C::About)
        .col(C::Form)
        .and_where(current())
        .to_owned();
    manager.create_index(by_text).await?;
    for (name, column) in [
        ("people_facts_by_number", C::Number),
        ("people_facts_by_day", C::Day),
    ] {
        let index = Index::create()
            .name(name)
            .table(fact::Entity)
            .col(C::WorkspaceId)
            .col(C::ProjectId)
            .col(C::Name)
            .col(C::About)
            .col(column)
            .and_where(current())
            .and_where(Expr::col(column).is_not_null())
            .to_owned();
        manager.create_index(index).await?;
    }
    Ok(())
}

struct CreateCompanies;

impl MigrationName for CreateCompanies {
    fn name(&self) -> &'static str {
        "m0005_people_companies"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateCompanies {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_companies(manager).await?;
        index_companies(manager).await?;
        tie_people_to_companies(manager).await
    }
}

async fn create_companies(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use company::Column as C;
    let companies = Table::create()
        .table(company::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text_null(C::Name))
        .col(text_null(C::Form))
        .col(text_null(C::Site))
        .col(text_null(C::Country))
        .col(integer_null(C::SizeFrom))
        .col(integer_null(C::SizeTo))
        .col(boolean(C::Example))
        .col(boolean(C::StandsAlone))
        .col(text(C::SearchForm))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .col(timestamp_with_time_zone(C::UpdatedAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "people_companies_known_by",
            "name IS NOT NULL OR site IS NOT NULL",
        ))
        .check(limit(
            "people_companies_name",
            "(name IS NULL) = (form IS NULL) AND length(name) BETWEEN 1 AND 200 AND length(form) >= 1",
        ))
        .check(limit(
            "people_companies_site",
            "length(site) BETWEEN 3 AND 253",
        ))
        .check(limit("people_companies_country", "country ~ '^[A-Z]{2}$'"))
        .check(limit(
            "people_companies_size",
            "size_from >= 1 AND size_to >= size_from AND (size_from IS NOT NULL OR size_to IS NULL)",
        ))
        .to_owned();
    create_workspace_table(manager, companies).await
}

async fn index_companies(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use company::Column as C;
    let one_site = Index::create()
        .name("people_companies_one_site")
        .table(company::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::Site)
        .unique()
        .and_where(Expr::col(C::Site).is_not_null())
        .to_owned();
    manager.create_index(one_site).await?;
    // Two companies may have one name when each has a site. Without one the name is all that tells them apart.
    let one_name = Index::create()
        .name("people_companies_one_name")
        .table(company::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::Form)
        .unique()
        .and_where(Expr::col(C::Site).is_null())
        .to_owned();
    manager.create_index(one_name).await?;
    let by_name = Index::create()
        .name("people_companies_by_name")
        .table(company::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::Form)
        .to_owned();
    manager.create_index(by_name).await?;
    let by_company = Index::create()
        .name("people_persons_by_company")
        .table(person::Entity)
        .col(person::Column::CompanyId)
        .and_where(Expr::col(person::Column::CompanyId).is_not_null())
        .to_owned();
    manager.create_index(by_company).await
}

/// Nobody works at a company that is not there. The id alone leads to it: while a workspace moves, somebody can be on the
/// other side before their company.
async fn tie_people_to_companies(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let one_id = Index::create()
        .name("people_companies_one_id")
        .table(company::Entity)
        .col(company::Column::Id)
        .unique()
        .to_owned();
    manager.create_index(one_id).await?;
    let works_at = ForeignKey::create()
        .name("people_persons_company")
        .from(person::Entity, person::Column::CompanyId)
        .to(company::Entity, company::Column::Id)
        .on_update(ForeignKeyAction::Cascade)
        .to_owned();
    manager.create_foreign_key(works_at).await
}

struct CreatePositions;

impl MigrationName for CreatePositions {
    fn name(&self) -> &'static str {
        "m0006_people_positions"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePositions {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let since = Table::alter()
            .table(person::Entity)
            .add_column(date_null(person::Column::CompanySince))
            .to_owned();
        manager.alter_table(since).await?;
        let belongs_to = Table::alter()
            .table(company::Entity)
            .add_column(uuid_null(company::Column::BelongsTo))
            .to_owned();
        manager.alter_table(belongs_to).await?;
        let by_owner = Index::create()
            .name("people_companies_by_owner")
            .table(company::Entity)
            .col(company::Column::WorkspaceId)
            .col(company::Column::BelongsTo)
            .and_where(Expr::col(company::Column::BelongsTo).is_not_null())
            .to_owned();
        manager.create_index(by_owner).await?;
        create_positions(manager).await?;
        create_relations(manager).await
    }
}

async fn create_positions(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use position::Column as C;
    // A company that goes takes its rows along, and so does one that moves to another workspace.
    let mut at_the_company = ForeignKey::create()
        .name("people_positions_company")
        .from(position::Entity, (C::WorkspaceId, C::CompanyId))
        .to(
            company::Entity,
            (company::Column::WorkspaceId, company::Column::Id),
        )
        .on_update(ForeignKeyAction::Cascade)
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned();
    let positions = Table::create()
        .table(position::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(uuid(C::ContactId))
        .col(uuid(C::CompanyId))
        .col(text_null(C::Role))
        .col(date_null(C::FromDay))
        .col(date_null(C::ToDay))
        .col(json_binary(C::WrittenBy))
        .col(timestamp_with_time_zone(C::WrittenAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .foreign_key(&mut at_the_company)
        .check(limit(
            "people_positions_role",
            "length(role) BETWEEN 1 AND 200",
        ))
        .check(limit("people_positions_days", "from_day <= to_day"))
        .to_owned();
    create_workspace_table(manager, positions).await?;
    let of_somebody = Index::create()
        .name("people_positions_by_person")
        .table(position::Entity)
        .col(C::WorkspaceId)
        .col(C::ContactId)
        .col(C::ProjectId)
        .to_owned();
    manager.create_index(of_somebody).await?;
    let at_a_company = Index::create()
        .name("people_positions_by_company")
        .table(position::Entity)
        .col(C::WorkspaceId)
        .col(C::CompanyId)
        .to_owned();
    manager.create_index(at_a_company).await
}

async fn create_relations(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use relation::Column as C;
    let relations = Table::create()
        .table(relation::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(uuid(C::ContactId))
        .col(text(C::Kind))
        .col(uuid_null(C::OtherId))
        .col(text_null(C::Name))
        .col(json_binary(C::WrittenBy))
        .col(timestamp_with_time_zone(C::WrittenAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "people_relations_kind",
            "kind IN ('looks-after', 'introduced-by')",
        ))
        .check(limit(
            "people_relations_other",
            "(other_id IS NULL) <> (name IS NULL) AND (kind = 'introduced-by' OR other_id IS NULL)",
        ))
        .check(limit(
            "people_relations_name",
            "length(name) BETWEEN 1 AND 200",
        ))
        .to_owned();
    create_workspace_table(manager, relations).await?;
    let of_somebody = Index::create()
        .name("people_relations_by_person")
        .table(relation::Entity)
        .col(C::WorkspaceId)
        .col(C::ContactId)
        .col(C::ProjectId)
        .to_owned();
    manager.create_index(of_somebody).await?;
    let with_somebody = Index::create()
        .name("people_relations_by_other")
        .table(relation::Entity)
        .col(C::WorkspaceId)
        .col(C::OtherId)
        .and_where(Expr::col(C::OtherId).is_not_null())
        .to_owned();
    manager.create_index(with_somebody).await
}

struct CreateDuplicates;

impl MigrationName for CreateDuplicates {
    fn name(&self) -> &'static str {
        "m0007_people_duplicates"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateDuplicates {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use duplicate::Column as C;
        let duplicates = Table::create()
            .table(duplicate::Entity)
            .col(uuid(C::Id))
            .col(uuid(C::ProjectId))
            .col(text(C::Subject))
            .col(uuid(C::One))
            .col(uuid(C::Other))
            .col(json_binary(C::Reasons))
            .col(boolean(C::Sure))
            .col(text(C::State))
            .col(timestamp_with_time_zone(C::FoundAt))
            .col(json_binary_null(C::DecidedBy))
            .col(timestamp_with_time_zone_null(C::DecidedAt))
            .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
            .check(limit(
                "people_duplicates_subject",
                "subject IN ('person', 'company')",
            ))
            .check(limit("people_duplicates_order", "first_id < second_id"))
            .check(limit(
                "people_duplicates_reasons",
                "jsonb_array_length(reasons) >= 1 OR state = 'different'",
            ))
            .check(limit(
                "people_duplicates_state",
                "state IN ('open', 'different')",
            ))
            .check(limit(
                "people_duplicates_decided",
                "(state = 'open') = (decided_at IS NULL) AND (decided_at IS NULL) = (decided_by IS NULL)",
            ))
            .to_owned();
        create_workspace_table(manager, duplicates).await?;
        let once = Index::create()
            .name("people_duplicates_once")
            .table(duplicate::Entity)
            .col(C::WorkspaceId)
            .col(C::ProjectId)
            .col(C::Subject)
            .col(C::One)
            .col(C::Other)
            .unique()
            .to_owned();
        manager.create_index(once).await?;
        let by_other = Index::create()
            .name("people_duplicates_by_other")
            .table(duplicate::Entity)
            .col(C::WorkspaceId)
            .col(C::Other)
            .to_owned();
        manager.create_index(by_other).await?;
        create_nights(manager).await
    }
}

struct FindFactsOfOne;

impl MigrationName for FindFactsOfOne {
    fn name(&self) -> &'static str {
        "m0008_people_facts_of_one"
    }
}

/// One index where two were. Each of the two held half of what is known about somebody, those with a product and those
/// without, so a statement that asks for all of it could use neither and read the facts of the whole project.
///
/// The indexes for a rule serve only a statement that names a field now, which is what their new condition says to the
/// database. Without it they looked as good for one person as the index above until the table was counted, which is a while
/// after an import, and then a statement read the facts of the whole project again.
#[async_trait::async_trait]
impl MigrationTrait for FindFactsOfOne {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use fact::Column as C;
        let one = Index::create()
            .name("people_facts_one_each")
            .table(fact::Entity)
            .col(C::WorkspaceId)
            .col(C::ProjectId)
            .col(C::SubjectId)
            .col(C::Name)
            .col(C::About)
            .unique()
            .nulls_not_distinct()
            .and_where(Expr::col(C::State).eq("current"))
            .to_owned();
        manager.create_index(one).await?;
        for half in ["people_facts_one_of_each", "people_facts_one_about_each"] {
            let half = Index::drop().name(half).to_owned();
            manager.drop_index(half).await?;
        }
        for (name, column) in [
            ("people_facts_by_text", C::Form),
            ("people_facts_by_number", C::Number),
            ("people_facts_by_day", C::Day),
        ] {
            let before = Index::drop().name(name).to_owned();
            manager.drop_index(before).await?;
            let mut index = Index::create()
                .name(name)
                .table(fact::Entity)
                .col(C::WorkspaceId)
                .col(C::ProjectId)
                .col(C::Name)
                .col(C::About)
                .col(column)
                .and_where(Expr::col(C::State).eq("current"))
                .and_where(Expr::col(C::Name).ne(""))
                .to_owned();
            // The one by text holds every value, so it also finds whoever has any value of a field.
            if !matches!(column, C::Form) {
                index.and_where(Expr::col(column).is_not_null());
            }
            manager.create_index(index).await?;
        }
        Ok(())
    }
}

struct CreateMerges;

impl MigrationName for CreateMerges {
    fn name(&self) -> &'static str {
        "m0009_people_merges"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateMerges {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use merge::Column as C;
        // An id that led to somebody before this has none, and stays with whoever it leads to.
        let joined_to = Table::alter()
            .table(person::Entity)
            .add_column(uuid_null(person::Column::JoinedTo))
            .to_owned();
        manager.alter_table(joined_to).await?;
        let merges = Table::create()
            .table(merge::Entity)
            .col(uuid(C::Id))
            .col(uuid(C::ProjectId))
            .col(text(C::Subject))
            .col(uuid(C::Stays))
            .col(uuid(C::Goes))
            .col(json_binary_null(C::Gave))
            .col(json_binary(C::By))
            .col(timestamp_with_time_zone(C::At))
            .col(json_binary_null(C::UndoneBy))
            .col(timestamp_with_time_zone_null(C::UndoneAt))
            .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
            .check(limit(
                "people_merges_subject",
                "subject IN ('person', 'company')",
            ))
            .check(limit("people_merges_two", "stays <> goes"))
            .check(limit(
                "people_merges_undone",
                "(undone_at IS NULL) = (undone_by IS NULL) AND (undone_at IS NULL OR gave IS NULL)",
            ))
            .to_owned();
        create_workspace_table(manager, merges).await?;
        let latest = Index::create()
            .name("people_merges_by_project")
            .table(merge::Entity)
            .col(C::WorkspaceId)
            .col(C::ProjectId)
            .col(C::Id)
            .to_owned();
        manager.create_index(latest).await?;
        for (name, column) in [
            ("people_merges_by_stays", C::Stays),
            ("people_merges_by_goes", C::Goes),
        ] {
            let with_somebody = Index::create()
                .name(name)
                .table(merge::Entity)
                .col(C::WorkspaceId)
                .col(column)
                .to_owned();
            manager.create_index(with_somebody).await?;
        }
        Ok(())
    }
}

/// When each project was compared, and which workspaces the server has to ask each night.
async fn create_nights(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let compares = Table::create()
        .table(compare::Entity)
        .col(uuid(compare::Column::ProjectId))
        .col(timestamp_with_time_zone(compare::Column::ComparedAt))
        .col(big_integer(compare::Column::Counted))
        .primary_key(
            Index::create()
                .col(compare::Column::WorkspaceId)
                .col(compare::Column::ProjectId),
        )
        .to_owned();
    create_workspace_table(manager, compares).await?;
    let nights = Table::create()
        .table(night::Entity)
        .col(uuid(night::Column::WorkspaceId).primary_key())
        .col(timestamp_with_time_zone(night::Column::LookedAt))
        .foreign_key(&mut reference_to_workspace(NIGHTS.as_str()))
        .to_owned();
    manager.create_table(nights).await?;
    // The workspaces that have people already.
    let known = Query::select()
        .column("workspace_id")
        .expr(Expr::current_timestamp())
        .from(Alias::new(known::WORKSPACES.as_str()))
        .to_owned();
    let mut nights = Query::insert();
    nights
        .into_table(night::Entity)
        .columns([night::Column::WorkspaceId, night::Column::LookedAt])
        .select_from(known)
        .map_err(|error| DbErr::Migration(error.to_string()))?;
    manager.exec_stmt(nights).await
}

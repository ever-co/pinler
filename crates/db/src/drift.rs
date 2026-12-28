// SPDX-License-Identifier: Apache-2.0
//! Whether the entity a module asks with and the table its migrations made are the same. They are written twice, by hand,
//! and a difference shows only when the one statement runs that meets it.

use std::collections::BTreeMap;

use sea_orm::entity::prelude::*;
use sea_orm::sea_query::ColumnType;
use sea_orm::{IdenStatic, Iterable, QueryResult};

/// A column as the entity describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntityColumn {
    name: String,
    /// The types of Postgres the entity reads and writes. None: a type this check does not know.
    types: Option<Vec<String>>,
    can_be_empty: bool,
}

impl EntityColumn {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }
}

/// The columns of an entity.
pub(crate) fn columns_of<E: EntityTrait>() -> Vec<EntityColumn> {
    let columns = E::Column::iter().map(|column| {
        let described = column.def();
        EntityColumn {
            name: column.as_str().to_owned(),
            types: types_of(described.get_column_type()),
            can_be_empty: described.is_null(),
        }
    });
    columns.collect()
}

fn types_of(column: &ColumnType) -> Option<Vec<String>> {
    let names: &[&str] = match column {
        ColumnType::Char(_) | ColumnType::String(_) | ColumnType::Text => &["text", "varchar"],
        ColumnType::SmallInteger | ColumnType::TinyInteger => &["int2"],
        ColumnType::Integer => &["int4"],
        ColumnType::BigInteger => &["int8"],
        ColumnType::Float => &["float4"],
        ColumnType::Double => &["float8"],
        ColumnType::Decimal(_) => &["numeric"],
        ColumnType::Boolean => &["bool"],
        ColumnType::Uuid => &["uuid"],
        ColumnType::Date => &["date"],
        ColumnType::Time => &["time"],
        ColumnType::TimestampWithTimeZone => &["timestamptz"],
        ColumnType::DateTime | ColumnType::Timestamp => &["timestamp"],
        ColumnType::Json | ColumnType::JsonBinary => &["jsonb", "json"],
        ColumnType::Binary(_) | ColumnType::VarBinary(_) | ColumnType::Blob => &["bytea"],
        ColumnType::Array(inner) => {
            let inner = types_of(inner)?;
            return Some(inner.iter().map(|name| format!("_{name}")).collect());
        }
        _ => return None,
    };
    Some(names.iter().map(|name| (*name).to_owned()).collect())
}

/// A column as the database has it.
pub(crate) struct TableColumn {
    type_name: String,
    can_be_empty: bool,
    fills_itself: bool,
}

/// The columns of every table, by the name of the table and then of the column.
pub(crate) type Columns = BTreeMap<String, BTreeMap<String, TableColumn>>;

pub(crate) fn read(rows: &[QueryResult]) -> Result<Columns, DbErr> {
    let mut columns = Columns::new();
    for row in rows {
        let column = TableColumn {
            type_name: row.try_get("", "type_name")?,
            can_be_empty: row.try_get("", "can_be_empty")?,
            fills_itself: row.try_get("", "fills_itself")?,
        };
        let table = columns.entry(row.try_get("", "table_name")?).or_default();
        table.insert(row.try_get("", "column_name")?, column);
    }
    Ok(columns)
}

/// Every difference that makes a statement fail or lose something.
pub(crate) fn differences(
    table: &str,
    entity: &[EntityColumn],
    columns: &BTreeMap<String, TableColumn>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for described in entity {
        let name = &described.name;
        let Some(column) = columns.get(name) else {
            problems.push(format!(
                "{table} has no column {name}, which its entity asks for"
            ));
            continue;
        };
        let type_name = &column.type_name;
        match &described.types {
            None => problems.push(format!(
                "{table}.{name}: the check knows no type for its entity"
            )),
            Some(types) if !types.contains(type_name) => {
                let wanted = types.join(" or ");
                problems.push(format!(
                    "{table}.{name} is {type_name}, its entity wants {wanted}"
                ));
            }
            Some(_) => {}
        }
        if column.can_be_empty != described.can_be_empty {
            let (is, not) = if column.can_be_empty {
                ("can be empty", "cannot")
            } else {
                ("cannot be empty", "can")
            };
            problems.push(format!("{table}.{name} {is}, in its entity it {not}"));
        }
    }
    // A column that is no longer used stays for one release, so the version before still runs beside the new one.
    let is_needed = |column: &TableColumn| !column.can_be_empty && !column.fills_itself;
    for (name, column) in columns {
        let is_known = entity.iter().any(|described| described.name == *name);
        if !is_known && is_needed(column) {
            problems.push(format!(
                "{table}.{name} needs a value, and its entity does not know it"
            ));
        }
    }
    problems
}

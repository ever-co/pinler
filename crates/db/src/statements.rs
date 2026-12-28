// SPDX-License-Identifier: Apache-2.0
//! Every piece of SQL text of this crate. The rest of Pinler goes through query builders; what stands here has none:
//! the lock of the migrator, the schema, the rights of a role, the policy of a table, and questions to the catalogue of
//! Postgres.

/// Waits until no other migrator works on this database.
pub(crate) const LOCK: &str = "SELECT pg_advisory_lock($1)";

/// Whether the schema is there.
pub(crate) const SCHEMA_EXISTS: &str =
    "SELECT EXISTS (SELECT 1 FROM pg_namespace WHERE nspname = 'pinler')";

/// Makes the schema.
pub(crate) const CREATE_SCHEMA: &str = "CREATE SCHEMA pinler";

/// Whether a role is there, and whether row policies bind it. They do not bind a superuser, a role that may bypass them,
/// and the owner of the tables.
pub(crate) const ROLE: &str = "SELECT r.rolsuper OR r.rolbypassrls OR pg_has_role(r.oid, current_user, 'MEMBER') \
     FROM pg_roles r WHERE r.rolname = $1";

/// What a role that owns nothing may do with the tables that are there and those still to come.
pub(crate) fn grants(role: &str) -> String {
    let role = quoted(role);
    let rights = "SELECT, INSERT, UPDATE, DELETE";
    format!(
        "GRANT USAGE ON SCHEMA pinler TO {role}; \
         GRANT {rights} ON ALL TABLES IN SCHEMA pinler TO {role}; \
         ALTER DEFAULT PRIVILEGES IN SCHEMA pinler GRANT {rights} ON TABLES TO {role}"
    )
}

/// Leaves a role nothing but the right to read this table.
pub(crate) fn read_only(table: &str, role: &str) -> String {
    let (table, role) = (quoted(table), quoted(role));
    format!("REVOKE INSERT, UPDATE, DELETE ON pinler.{table} FROM {role}")
}

/// Which of these tables are there.
pub(crate) const THERE: &str = "SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE n.nspname = 'pinler' AND c.relkind IN ('r', 'p') AND c.relname = ANY($1)";

/// Takes some rights on this table from a role, so that a row stays as it was written.
pub(crate) fn without(rights: &[&str], table: &str, role: &str) -> String {
    let (table, role) = (quoted(table), quoted(role));
    let rights = rights.join(", ");
    format!("REVOKE {rights} ON pinler.{table} FROM {role}")
}

/// Shows a transaction only the rows of its workspace, and none at all when it names no workspace. After a transaction
/// named one, the setting is an empty text on that connection and not absent.
pub(crate) fn workspace_policy(table: &str) -> String {
    let table = quoted(table);
    format!(
        "ALTER TABLE {table} ENABLE ROW LEVEL SECURITY; \
         CREATE POLICY workspace ON {table} \
         USING (workspace_id = NULLIF(current_setting('pinler.tenant', true), '')::uuid)"
    )
}

/// Every table of the schema: its name, whether it has a column `workspace_id` that is never empty, an index that
/// starts with it, one policy that binds every command and every role, any policy at all, and one that is forced on the
/// owner. A view counts as a table, because it shows its reader what its owner sees.
pub(crate) const TABLES: &str = "SELECT c.relname::text AS name, \
     EXISTS (SELECT 1 FROM pg_attribute a WHERE a.attrelid = c.oid AND a.attname = 'workspace_id' \
       AND a.attnotnull AND a.atttypid = 'uuid'::regtype AND NOT a.attisdropped) AS has_workspace, \
     EXISTS (SELECT 1 FROM pg_index i JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = i.indkey[0] \
       WHERE i.indrelid = c.oid AND i.indpred IS NULL AND i.indisvalid AND a.attname = 'workspace_id') AS has_index, \
     c.relrowsecurity AND (SELECT count(*) = 1 AND bool_and(p.polcmd = '*' AND p.polroles = '{0}' \
       AND p.polwithcheck IS NULL) FROM pg_policy p WHERE p.polrelid = c.oid) AS has_policy, \
     c.relrowsecurity AS is_guarded, \
     c.relforcerowsecurity AS is_forced \
     FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE n.nspname = 'pinler' AND c.relkind IN ('r', 'p', 'v', 'm', 'f') ORDER BY c.relname";

/// The table of every owner that records which of its migrations were applied.
pub(crate) const RECORDS: &str = "SELECT c.relname::text AS name \
     FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE n.nspname = 'pinler' AND c.relkind = 'r' AND right(c.relname, 11) = '_migrations' ORDER BY c.relname";

/// Every column of every table: its type, whether it can be empty, and whether the database fills it when nobody does.
pub(crate) const COLUMNS: &str = "SELECT c.relname::text AS table_name, a.attname::text AS column_name, \
     t.typname::text AS type_name, NOT a.attnotnull AS can_be_empty, \
     a.atthasdef OR a.attidentity <> '' AS fills_itself \
     FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_type t ON t.oid = a.atttypid \
     JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE n.nspname = 'pinler' AND c.relkind IN ('r', 'p') AND a.attnum > 0 AND NOT a.attisdropped \
     ORDER BY c.relname, a.attnum";

/// Every reference from one table of the schema to another table.
pub(crate) const REFERENCES: &str = "SELECT c.relname::text AS from_table, t.relname::text AS to_table \
     FROM pg_constraint k JOIN pg_class c ON c.oid = k.conrelid JOIN pg_class t ON t.oid = k.confrelid \
     JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE k.contype = 'f' AND n.nspname = 'pinler' ORDER BY 1, 2";

/// Every trigger of the schema that a person made, and every function in it.
pub(crate) const MACHINERY: &str = "SELECT 'trigger ' || t.tgname AS name FROM pg_trigger t \
     JOIN pg_class c ON c.oid = t.tgrelid JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE n.nspname = 'pinler' AND NOT t.tgisinternal \
     UNION ALL SELECT 'function ' || p.proname FROM pg_proc p \
     JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname = 'pinler' ORDER BY 1";

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_leave_its_quotes() {
        let grants = grants("a\"; DROP TABLE x; --");
        assert!(
            grants.contains("TO \"a\"\"; DROP TABLE x; --\";"),
            "{grants}"
        );
    }
}

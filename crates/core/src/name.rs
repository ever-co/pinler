// SPDX-License-Identifier: Apache-2.0
//! Names that are declared in code or in a manifest and never made up at run time.
//!
//! Each kind of name is its own type, so a job kind cannot be passed where an event type is meant. A name written in
//! code is a constant, and a wrong one does not compile:
//!
//! ```
//! use ever_pinler_core::name::ModuleId;
//! const ID: ModuleId = ModuleId::from_static("public-tools");
//! assert_eq!(ID.table_prefix(), "public_tools_");
//! ```
//!
//! ```compile_fail
//! use ever_pinler_core::name::ModuleId;
//! const ID: ModuleId = ModuleId::from_static("Public Tools");
//! ```

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

/// A text that does not follow the rule of its kind of name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{value}` is not a valid {kind}: {rule}")]
pub struct NameError {
    /// The kind of name that was expected.
    pub kind: &'static str,
    /// The rule it breaks.
    pub rule: &'static str,
    /// The text that was given.
    pub value: String,
}

/// Lower-case words of letters and digits, the first one starting with a letter, joined by single separators.
const fn is_words(text: &[u8], separators: &[u8]) -> bool {
    if text.is_empty() || text.len() > 120 || !text[0].is_ascii_lowercase() {
        return false;
    }
    let mut index = 0;
    let mut after_separator = false;
    while index < text.len() {
        let byte = text[index];
        if byte.is_ascii_lowercase() || byte.is_ascii_digit() {
            after_separator = false;
        } else if contains(separators, byte) && !after_separator {
            after_separator = true;
        } else {
            return false;
        }
        index += 1;
    }
    !after_separator
}

const fn contains(list: &[u8], byte: u8) -> bool {
    let mut index = 0;
    while index < list.len() {
        if list[index] == byte {
            return true;
        }
        index += 1;
    }
    false
}

const fn is_dashed(text: &[u8]) -> bool {
    is_words(text, b"-")
}

const fn is_dotted(text: &[u8]) -> bool {
    is_words(text, b".-")
}

/// `<module>.<name>`: one dot, with words joined by hyphens on both sides.
const fn is_of_module(text: &[u8]) -> bool {
    if !is_dotted(text) {
        return false;
    }
    let mut dots = 0;
    let mut index = 0;
    while index < text.len() {
        if text[index] == b'.' {
            dots += 1;
        }
        index += 1;
    }
    dots == 1
}

const fn is_snake(text: &[u8]) -> bool {
    is_words(text, b"_")
}

/// `<module>.<thing>.<verb>.v<number>`.
const fn is_event_type(text: &[u8]) -> bool {
    is_versioned(text, 3)
}

/// `<thing>.<verb>.v<number>`, or a longer one.
const fn is_outside_name(text: &[u8]) -> bool {
    is_versioned(text, 2)
}

/// Words with at least this many dots, the last one before `v<number>`.
const fn is_versioned(text: &[u8], least_dots: usize) -> bool {
    if !is_dotted(text) {
        return false;
    }
    let mut dots = 0;
    let mut last = 0;
    let mut index = 0;
    while index < text.len() {
        if text[index] == b'.' {
            dots += 1;
            last = index;
        }
        index += 1;
    }
    if dots < least_dots
        || last + 2 >= text.len()
        || text[last + 1] != b'v'
        || text[last + 2] == b'0'
    {
        return false;
    }
    let mut digit = last + 2;
    while digit < text.len() {
        if !text[digit].is_ascii_digit() {
            return false;
        }
        digit += 1;
    }
    true
}

/// The two forms a workspace name has: a team's name of up to 80 lower-case letters, digits and hyphens, or `user:` and
/// the id of a person, for the workspace that belongs to that person alone.
const fn is_workspace_name(text: &[u8]) -> bool {
    if text.len() > 5
        && text[0] == b'u'
        && text[1] == b's'
        && text[2] == b'e'
        && text[3] == b'r'
        && text[4] == b':'
    {
        return is_person_part(text);
    }
    if text.is_empty() || text.len() > 80 || text[0] == b'-' {
        return false;
    }
    let mut index = 0;
    while index < text.len() {
        let byte = text[index];
        if !byte.is_ascii_lowercase() && !byte.is_ascii_digit() && byte != b'-' {
            return false;
        }
        index += 1;
    }
    true
}

/// 16 to 64 letters, digits and hyphens after `user:`.
const fn is_person_part(text: &[u8]) -> bool {
    let length = text.len() - 5;
    if length < 16 || length > 64 {
        return false;
    }
    let mut index = 5;
    while index < text.len() {
        if !text[index].is_ascii_alphanumeric() && text[index] != b'-' {
            return false;
        }
        index += 1;
    }
    true
}

macro_rules! name_type {
    ($(#[$meta:meta])* $name:ident, $kind:literal, $check:path, $pattern:literal, $rule:literal) => {
        $(#[$meta])*
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(Cow<'static, str>);

        impl $name {
            /// A name written in code. Used in a constant, a wrong one does not compile.
            ///
            /// # Panics
            /// When the text breaks the rule of this kind of name.
            #[must_use]
            pub const fn from_static(text: &'static str) -> Self {
                assert!($check(text.as_bytes()), $rule);
                Self(Cow::Borrowed(text))
            }

            /// A name that comes from outside: a manifest, a request, a row.
            pub fn parse(text: impl Into<String>) -> Result<Self, NameError> {
                let value = text.into();
                if $check(value.as_bytes()) {
                    return Ok(Self(Cow::Owned(value)));
                }
                Err(NameError { kind: $kind, rule: $rule, value })
            }

            /// The name as text.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(formatter, "{}({})", stringify!($name), self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl std::str::FromStr for $name {
            type Err = NameError;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                Self::parse(text)
            }
        }

        impl TryFrom<String> for $name {
            type Error = NameError;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                Self::parse(text)
            }
        }

        impl From<$name> for String {
            fn from(name: $name) -> Self {
                name.0.into_owned()
            }
        }

        impl schemars::JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                schemars::json_schema!({ "type": "string", "pattern": $pattern })
            }
        }
    };
}

name_type!(
    /// The id of a module, for example `submissions` or `public-tools`. It never changes once released.
    ModuleId,
    "module id",
    is_dashed,
    "^[a-z][a-z0-9]*(-[a-z0-9]+)*$",
    "lower-case words joined by hyphens"
);
name_type!(
    /// The id of a plugin with its namespace, for example `ever.mail.smtp`.
    PluginId,
    "plugin id",
    is_dotted,
    "^[a-z][a-z0-9]*([.-][a-z0-9]+)*$",
    "lower-case words joined by dots and hyphens"
);
name_type!(
    /// The id of a module or a plugin, where both are meant.
    PartId,
    "part id",
    is_dotted,
    "^[a-z][a-z0-9]*([.-][a-z0-9]+)*$",
    "lower-case words joined by dots and hyphens"
);
name_type!(
    /// The name of a contract without its major version, for example `research.provider`.
    ContractName,
    "contract name",
    is_dotted,
    "^[a-z][a-z0-9]*([.-][a-z0-9]+)*$",
    "lower-case words joined by dots and hyphens"
);
name_type!(
    /// The name of one operation of a contract, for example `keyword-overview`.
    OperationName,
    "operation name",
    is_dashed,
    "^[a-z][a-z0-9]*(-[a-z0-9]+)*$",
    "lower-case words joined by hyphens"
);
name_type!(
    /// A kind of background job, unique within its module.
    JobKind,
    "job kind",
    is_dashed,
    "^[a-z][a-z0-9]*(-[a-z0-9]+)*$",
    "lower-case words joined by hyphens"
);
name_type!(
    /// The name of a task that runs on a clock, or of an event consumer, unique within its module.
    TaskName,
    "task name",
    is_dashed,
    "^[a-z][a-z0-9]*(-[a-z0-9]+)*$",
    "lower-case words joined by hyphens"
);
name_type!(
    /// The type of an event with its version, for example `research.run.finished.v1`.
    EventType,
    "event type",
    is_event_type,
    "^[a-z][a-z0-9]*([.-][a-z0-9]+)+\\.v[1-9][0-9]*$",
    "<module>.<thing>.<verb>.v<number>"
);
name_type!(
    /// What an event is called outside of this installation, for example `subscriber.confirmed.v1`. A published name keeps
    /// its meaning: something different gets the next number.
    OutsideName,
    "outside name of an event",
    is_outside_name,
    "^[a-z][a-z0-9]*([.-][a-z0-9]+)+\\.v[1-9][0-9]*$",
    "<thing>.<verb>.v<number>"
);
name_type!(
    /// The type of an audit entry, for example `platform.module.switched`.
    AuditType,
    "audit type",
    is_dotted,
    "^[a-z][a-z0-9]*([.-][a-z0-9]+)*$",
    "lower-case words joined by dots and hyphens"
);
name_type!(
    /// A permission a role holds, for example `platform.modules.switch`.
    PermissionName,
    "permission name",
    is_dotted,
    "^[a-z][a-z0-9]*([.-][a-z0-9]+)*$",
    "lower-case words joined by dots and hyphens"
);
name_type!(
    /// What an integration key may do, for example `read`.
    ScopeName,
    "key scope",
    is_dotted,
    "^[a-z][a-z0-9]*([.-][a-z0-9]+)*$",
    "lower-case words joined by dots and hyphens"
);
name_type!(
    /// A kind of link that opens one record without signing in, for example `project-report`.
    LinkKind,
    "link kind",
    is_dashed,
    "^[a-z][a-z0-9]*(-[a-z0-9]+)*$",
    "lower-case words joined by hyphens"
);
name_type!(
    /// A kind of alert a module can raise, for example `rank-changed`.
    AlertKind,
    "alert kind",
    is_dashed,
    "^[a-z][a-z0-9]*(-[a-z0-9]+)*$",
    "lower-case words joined by hyphens"
);
name_type!(
    /// The name of an agent tool, for example `run_research`. A published name is never changed.
    ToolName,
    "tool name",
    is_snake,
    "^[a-z][a-z0-9]*(_[a-z0-9]+)*$",
    "lower-case words joined by underscores"
);
name_type!(
    /// The name of a database table. It starts with the id of its module.
    TableName,
    "table name",
    is_snake,
    "^[a-z][a-z0-9]*(_[a-z0-9]+)*$",
    "lower-case words joined by underscores"
);
name_type!(
    /// The name of a workspace, as a person, an operator and the workspace header write it.
    WorkspaceName,
    "workspace name",
    is_workspace_name,
    "^(user:[A-Za-z0-9-]{16,64}|[a-z0-9][a-z0-9-]{0,79})$",
    "1 to 80 lower-case letters, digits and hyphens, not starting with a hyphen, or `user:` and an id"
);
name_type!(
    /// A kind of record of a module, for example `pitch`, unique within its module.
    RecordKind,
    "record kind",
    is_dashed,
    "^[a-z][a-z0-9]*(-[a-z0-9]+)*$",
    "lower-case words joined by hyphens"
);
name_type!(
    /// A kind of row in "Your turn" with the module that declares it, for example `submissions.needs-you`.
    TurnKind,
    "kind of turn",
    is_of_module,
    "^[a-z][a-z0-9]*(-[a-z0-9]+)*\\.[a-z0-9]+(-[a-z0-9]+)*$",
    "<module>.<name>, lower-case words joined by hyphens"
);
name_type!(
    /// Something a module declares for the others, for example `campaigns.from-segment`.
    DeclName,
    "declared name",
    is_of_module,
    "^[a-z][a-z0-9]*(-[a-z0-9]+)*\\.[a-z0-9]+(-[a-z0-9]+)*$",
    "<module>.<name>, lower-case words joined by hyphens"
);
name_type!(
    /// An area of the menu, for example `submissions`. The closed list of them belongs to the web app.
    AreaId,
    "area",
    is_dashed,
    "^[a-z][a-z0-9]*(-[a-z0-9]+)*$",
    "lower-case words joined by hyphens"
);

impl ModuleId {
    /// What the name of every table of this module starts with.
    #[must_use]
    pub fn table_prefix(&self) -> String {
        format!("{}_", self.as_str().replace('-', "_"))
    }
}

impl EventType {
    /// The id of the module that owns the event: the part before the first dot.
    #[must_use]
    pub fn module(&self) -> &str {
        self.as_str()
            .split_once('.')
            .map_or(self.as_str(), |(module, _)| module)
    }
}

impl TurnKind {
    /// The id of the module that declares it: the part before the dot.
    #[must_use]
    pub fn module(&self) -> &str {
        module_part(self.as_str())
    }
}

impl DeclName {
    /// The id of the module that declares it: the part before the dot.
    #[must_use]
    pub fn module(&self) -> &str {
        module_part(self.as_str())
    }
}

/// An event that is called the same on both sides.
impl From<EventType> for OutsideName {
    fn from(event: EventType) -> Self {
        Self(event.0)
    }
}

/// The name of what a module declares about one of its events: `people.contact.created.v1` is
/// `people.contact-created-v1`.
impl From<&EventType> for DeclName {
    fn from(event: &EventType) -> Self {
        let module = event.module();
        let rest = event.as_str().get(module.len() + 1..).unwrap_or_default();
        Self(Cow::Owned(format!("{module}.{}", rest.replace('.', "-"))))
    }
}

fn module_part(name: &str) -> &str {
    name.split_once('.').map_or(name, |(module, _)| module)
}

impl From<ModuleId> for PartId {
    fn from(id: ModuleId) -> Self {
        Self(id.0)
    }
}

impl From<PluginId> for PartId {
    fn from(id: PluginId) -> Self {
        Self(id.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_module_id_is_lower_case_words() {
        for good in ["platform", "public-tools", "ga4"] {
            assert!(ModuleId::parse(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "Platform",
            "public_tools",
            "public--tools",
            "-x",
            "x-",
            "4ga",
            "a b",
            "a.b",
        ] {
            assert!(ModuleId::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_event_type_names_module_thing_verb_and_version() {
        let event = EventType::from_static("research.run.finished.v1");
        assert_eq!(event.module(), "research");
        assert!(EventType::parse("public-tools.page.checked.v12").is_ok());
        for bad in [
            "research.run.v1",
            "research.run.finished",
            "research.run.finished.v0",
            "research.run.finished.v",
            "research.run.finished.1",
            "research.run.finished.v1x",
        ] {
            assert!(EventType::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_name_outside_may_leave_the_module_out_and_never_the_version() {
        for good in [
            "subscriber.signup.v1",
            "automation.step.v1",
            "people.contact.created.v12",
        ] {
            assert!(OutsideName::parse(good).is_ok(), "{good}");
        }
        for bad in [
            "signup.v1",
            "subscriber.signup",
            "subscriber.signup.v0",
            "subscriber.signup.1",
            "Subscriber.signup.v1",
        ] {
            assert!(OutsideName::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_event_gives_its_name_to_what_is_declared_about_it() {
        let event = EventType::from_static("public-tools.page.taken-back.v2");
        let declared = DeclName::from(&event);
        assert_eq!(declared.as_str(), "public-tools.page-taken-back-v2");
        assert_eq!(DeclName::parse(declared.as_str()), Ok(declared));
        let outside = OutsideName::from(event.clone());
        assert_eq!(outside.as_str(), event.as_str());
        assert_eq!(OutsideName::parse(outside.as_str()), Ok(outside));
    }

    #[test]
    fn a_kind_of_turn_names_its_module_and_one_thing() {
        let kind = TurnKind::from_static("public-tools.needs-you");
        assert_eq!(kind.module(), "public-tools");
        for bad in [
            "submissions",
            "submissions.needs.you",
            "submissions.",
            ".needs-you",
            "s.Needs",
        ] {
            assert!(TurnKind::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_workspace_name_follows_the_old_rule() {
        assert!(WorkspaceName::parse("demo-founder").is_ok());
        assert!(WorkspaceName::parse("9lives").is_ok());
        assert!(WorkspaceName::parse("a".repeat(80)).is_ok());
        assert!(WorkspaceName::parse("a".repeat(81)).is_err());
        assert!(WorkspaceName::parse("-x").is_err());
        assert!(WorkspaceName::parse("Acme").is_err());
        assert!(WorkspaceName::parse("user:0a1B2c3D4e5F6a7B").is_ok());
        assert!(WorkspaceName::parse("user:short").is_err());
        assert!(WorkspaceName::parse("team:0a1b2c3d4e5f6a7b").is_err());
    }

    #[test]
    fn a_wrong_name_is_refused_while_reading_json() {
        let read: Result<ToolName, _> = serde_json::from_str("\"run-research\"");
        let text = read.expect_err("a hyphen is refused").to_string();
        assert!(text.contains("not a valid tool name"), "{text}");
    }

    #[test]
    fn the_schema_carries_the_rule() {
        let schema = serde_json::to_value(schemars::schema_for!(ToolName)).expect("a schema");
        assert_eq!(schema["pattern"], "^[a-z][a-z0-9]*(_[a-z0-9]+)*$");
    }
}

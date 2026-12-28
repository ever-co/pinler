// SPDX-License-Identifier: Apache-2.0
// The reader of this file started as `crates/core/src/env.rs` of Ever Ops, Copyright 2026 Ever Co. LTD and
// contributors, Apache-2.0.
//! Settings. They come from the environment, and from the files a program added to it, and are read once, at boot.
//!
//! A part declares its variables as [`EnvVar`]s. A malformed value stops the boot, an absent optional one turns its
//! feature off. Every variable starts with `PINLER_`, apart from the few names operators know from before, which a
//! declaration marks with [`EnvVar::kept_name`].

use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use std::sync::OnceLock;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::env_file::EnvFile;
use crate::secret::Secret;

/// What every variable of Pinler starts with.
pub const PREFIX: &str = "PINLER_";

/// A setting that must stop the boot.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    /// A required variable is absent or empty.
    #[error("{0} is required but not set")]
    Missing(String),
    /// A variable is set and cannot be read. The value is not shown, it may be a secret.
    #[error("{name} is malformed: {reason}")]
    Malformed {
        /// The variable.
        name: String,
        /// Why it cannot be read.
        reason: String,
    },
    /// A name without the prefix that no declaration marks as kept.
    #[error("{0} does not start with PINLER_")]
    Unprefixed(String),
}

/// Where variables come from: the process, or a map in a test.
pub trait Source {
    /// The raw value of `name`.
    fn get(&self, name: &str) -> Option<String>;
}

/// The environment of the process, with the files a program added to it at its start.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessEnv;

/// What [`ProcessEnv::add_files`] added.
static FILES: OnceLock<Vec<EnvFile>> = OnceLock::new();

impl ProcessEnv {
    /// Adds files with settings, for as long as the process runs. A variable of the environment wins over them, also one
    /// that is set to nothing, and a file wins over those behind it. A program does this once, before it reads anything:
    /// false says that it was done before, and then nothing changes.
    #[must_use]
    pub fn add_files(files: Vec<EnvFile>) -> bool {
        FILES.set(files).is_ok()
    }
}

impl Source for ProcessEnv {
    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that reads the environment"
    )]
    fn get(&self, name: &str) -> Option<String> {
        let of_a_file = || FILES.get()?.iter().find_map(|file| file.get(name));
        std::env::var(name).ok().or_else(of_a_file)
    }
}

impl<H: std::hash::BuildHasher> Source for HashMap<String, String, H> {
    fn get(&self, name: &str) -> Option<String> {
        Self::get(self, name).cloned()
    }
}

/// Typed access to the variables of a [`Source`]. An empty value counts as not set.
#[derive(Debug, Clone, Copy, Default)]
pub struct Env<S = ProcessEnv> {
    source: S,
}

impl Env<ProcessEnv> {
    /// The environment of the process.
    #[must_use]
    pub const fn process() -> Self {
        Self { source: ProcessEnv }
    }
}

impl<S: Source> Env<S> {
    /// Another source, for tests.
    pub const fn from_source(source: S) -> Self {
        Self { source }
    }

    /// Where the values come from, for a part that reads them by the rules of the old server.
    pub const fn source(&self) -> &S {
        &self.source
    }

    fn value(&self, name: &str) -> Option<String> {
        let raw = self.source.get(name)?;
        let trimmed = raw.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    fn is_emptied(&self, name: &str) -> bool {
        let raw = self.source.get(name);
        raw.is_some_and(|raw| raw.trim().is_empty())
    }

    /// The value of `name`, when it is set.
    pub fn optional(&self, name: &str) -> Result<Option<String>, ConfigError> {
        if !name.starts_with(PREFIX) {
            return Err(ConfigError::Unprefixed(name.to_owned()));
        }
        Ok(self.value(name))
    }

    /// The value of `name`, or a reason to stop.
    pub fn required(&self, name: &str) -> Result<String, ConfigError> {
        self.optional(name)?
            .ok_or_else(|| ConfigError::Missing(name.to_owned()))
    }

    /// `name` read as `T`, when it is set.
    pub fn parse<T>(&self, name: &str) -> Result<Option<T>, ConfigError>
    where
        T: FromStr,
        T::Err: std::fmt::Display,
    {
        self.optional(name)?
            .map(|raw| parse_value(name, &raw))
            .transpose()
    }

    /// `name` read as `T`, or `default` when it is not set.
    pub fn parse_or<T>(&self, name: &str, default: T) -> Result<T, ConfigError>
    where
        T: FromStr,
        T::Err: std::fmt::Display,
    {
        Ok(self.parse(name)?.unwrap_or(default))
    }

    /// A switch: `true`, `1`, `yes`, `on`, or `false`, `0`, `no`, `off`.
    pub fn switch(&self, name: &str, default: bool) -> Result<bool, ConfigError> {
        let Some(raw) = self.optional(name)? else {
            return Ok(default);
        };
        match raw.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(true),
            "false" | "0" | "no" | "off" => Ok(false),
            _ => Err(malformed(name, "it must be true or false")),
        }
    }

    /// A list separated by commas, in its order, without empty entries.
    pub fn list(&self, name: &str) -> Result<Vec<String>, ConfigError> {
        let raw = self.optional(name)?.unwrap_or_default();
        Ok(raw
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// An `http` or `https` address.
    pub fn url(&self, name: &str) -> Result<Option<Url>, ConfigError> {
        let Some(url) = self.parse::<Url>(name)? else {
            return Ok(None);
        };
        if !matches!(url.scheme(), "http" | "https") {
            return Err(malformed(name, "it must be an http or https address"));
        }
        Ok(Some(url))
    }

    /// Reads every variable a part declares. All that is wrong is reported at once, so an operator fixes it in one go.
    pub fn declared(&self, variables: &[EnvVar]) -> Result<DeclaredEnv, Vec<ConfigError>> {
        let mut values = BTreeMap::new();
        let mut problems = Vec::new();
        for variable in variables {
            if !variable.kept_name && !variable.name.starts_with(PREFIX) {
                problems.push(ConfigError::Unprefixed(variable.name.clone()));
                continue;
            }
            let value = self
                .value(&variable.name)
                .or_else(|| variable.default.clone());
            if value.is_none() && variable.required {
                problems.push(ConfigError::Missing(variable.name.clone()));
            }
            let declared = DeclaredValue {
                secret: variable.secret,
                emptied: self.is_emptied(&variable.name),
                value: value.map(Secret::new),
            };
            values.insert(variable.name.clone(), declared);
        }
        if problems.is_empty() {
            return Ok(DeclaredEnv { values });
        }
        Err(problems)
    }
}

fn malformed(name: &str, reason: impl Into<String>) -> ConfigError {
    ConfigError::Malformed {
        name: name.to_owned(),
        reason: reason.into(),
    }
}

fn parse_value<T>(name: &str, raw: &str) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: std::fmt::Display,
{
    raw.parse::<T>()
        .map_err(|error| malformed(name, error.to_string()))
}

/// A variable a module or a plugin reads, declared in its manifest. `ever-pinler-admin plugins env` prints them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvVar {
    /// The name.
    pub name: String,
    /// What it is for, in words for an operator.
    pub description: String,
    /// Whether the server refuses to start without it.
    #[serde(default)]
    pub required: bool,
    /// Whether the value is a secret. It is then read through the `secrets` contract and never shown.
    #[serde(default)]
    pub secret: bool,
    /// The value when it is not set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Whether the name lacks the prefix because operators set it under this name today.
    #[serde(default)]
    pub kept_name: bool,
}

impl EnvVar {
    /// A variable that may be absent.
    #[must_use]
    pub fn optional(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            required: false,
            secret: false,
            default: None,
            kept_name: false,
        }
    }

    /// A variable the server does not start without.
    #[must_use]
    pub fn required(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            required: true,
            ..Self::optional(name, description)
        }
    }

    /// Its value is a secret.
    #[must_use]
    pub const fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    /// Its value when it is not set.
    #[must_use]
    pub fn or(mut self, default: impl Into<String>) -> Self {
        self.default = Some(default.into());
        self
    }

    /// It keeps a name without the prefix.
    #[must_use]
    pub const fn kept_name(mut self) -> Self {
        self.kept_name = true;
        self
    }
}

#[derive(Debug, Clone)]
struct DeclaredValue {
    secret: bool,
    emptied: bool,
    value: Option<Secret>,
}

/// The values of the variables one part declared. It sees these and no others.
#[derive(Debug, Clone, Default)]
pub struct DeclaredEnv {
    values: BTreeMap<String, DeclaredValue>,
}

impl DeclaredEnv {
    /// The value of a declared variable that is not a secret. An undeclared name has no value.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        let declared = self.values.get(name)?;
        if declared.secret {
            return None;
        }
        declared.value.as_ref().map(Secret::reveal)
    }

    /// The value of a declared secret.
    #[must_use]
    pub fn secret(&self, name: &str) -> Option<&Secret> {
        let declared = self.values.get(name)?;
        if !declared.secret {
            return None;
        }
        declared.value.as_ref()
    }

    /// The same without the values of these variables.
    #[must_use]
    pub fn without<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut values = self.values.clone();
        for name in names {
            values.remove(name);
        }
        Self { values }
    }

    /// A declared variable read as `T`.
    pub fn parse<T>(&self, name: &str) -> Result<Option<T>, ConfigError>
    where
        T: FromStr,
        T::Err: std::fmt::Display,
    {
        self.get(name).map(|raw| parse_value(name, raw)).transpose()
    }

    /// The declared secrets that have a value.
    pub fn secrets(&self) -> impl Iterator<Item = &Secret> {
        let declared = self.values.values().filter(|one| one.secret);
        declared.filter_map(|one| one.value.as_ref())
    }

    /// Whether the operator set a declared variable to nothing. It has no value then, as one that is left out, but for a
    /// limit the two can differ.
    #[must_use]
    pub fn is_emptied(&self, name: &str) -> bool {
        self.values
            .get(name)
            .is_some_and(|declared| declared.emptied)
    }

    /// Whether a declared variable has a value. The value itself is not handed out.
    #[must_use]
    pub fn is_set(&self, name: &str) -> bool {
        self.values
            .get(name)
            .is_some_and(|declared| declared.value.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Env<HashMap<String, String>> {
        let values = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        Env::from_source(values)
    }

    #[test]
    fn a_name_without_the_prefix_is_refused() {
        let env = env(&[("DATABASE_URL", "postgres://example.com/x")]);
        assert_eq!(
            env.optional("DATABASE_URL"),
            Err(ConfigError::Unprefixed("DATABASE_URL".to_owned()))
        );
    }

    #[test]
    fn values_are_trimmed_and_an_empty_one_is_not_set() {
        let env = env(&[
            ("PINLER_API_PORT", " 4310 "),
            ("PINLER_EMPTY", "  "),
            ("PINLER_BAD", "x"),
        ]);
        assert_eq!(env.parse_or::<u16>("PINLER_API_PORT", 1), Ok(4310));
        assert_eq!(env.parse_or::<u16>("PINLER_MCP_PORT", 4312), Ok(4312));
        assert_eq!(env.optional("PINLER_EMPTY"), Ok(None));
        assert_eq!(
            env.required("PINLER_EMPTY"),
            Err(ConfigError::Missing("PINLER_EMPTY".to_owned()))
        );
        assert!(matches!(
            env.parse::<u16>("PINLER_BAD"),
            Err(ConfigError::Malformed { .. })
        ));
    }

    #[test]
    fn switches_lists_and_addresses() {
        let env = env(&[
            ("PINLER_ON", "Yes"),
            ("PINLER_HALF", "maybe"),
            ("PINLER_MODULES", "submissions, platform,,"),
            ("PINLER_PUBLIC_URL", "https://app.example.com/"),
            ("PINLER_FTP", "ftp://example.com"),
        ]);
        assert_eq!(env.switch("PINLER_ON", false), Ok(true));
        assert_eq!(env.switch("PINLER_OFF", false), Ok(false));
        assert!(env.switch("PINLER_HALF", false).is_err());
        assert_eq!(
            env.list("PINLER_MODULES"),
            Ok(vec!["submissions".to_owned(), "platform".to_owned()])
        );
        let url = env.url("PINLER_PUBLIC_URL").expect("an address");
        assert_eq!(url.expect("set").host_str(), Some("app.example.com"));
        assert!(env.url("PINLER_FTP").is_err());
    }

    #[test]
    fn a_part_sees_only_what_it_declared() {
        let env = env(&[
            ("EXAMPLE_API_KEY", "made-up-key"),
            ("PINLER_OTHER", "other"),
        ]);
        let declared = env
            .declared(&[
                EnvVar::optional("EXAMPLE_API_KEY", "The key of the example service.")
                    .secret()
                    .kept_name(),
                EnvVar::optional("PINLER_EXAMPLE_LIMIT", "How many a day.").or("50"),
            ])
            .expect("readable settings");
        assert_eq!(declared.parse("PINLER_EXAMPLE_LIMIT"), Ok(Some(50)));
        assert_eq!(declared.get("PINLER_OTHER"), None);
        assert_eq!(declared.get("EXAMPLE_API_KEY"), None);
        assert!(declared.secret("EXAMPLE_API_KEY").is_some());
        assert!(declared.is_set("EXAMPLE_API_KEY"));
        assert!(!format!("{declared:?}").contains("made-up-key"));
    }

    #[test]
    fn a_variable_set_to_nothing_can_be_told_from_one_left_out() {
        let limit = |name: &str| EnvVar::optional(name, "How many a day.").or("50");
        let names = ["PINLER_EMPTY", "PINLER_LEFT_OUT", "PINLER_SET"];
        let declared = env(&[("PINLER_EMPTY", " "), ("PINLER_SET", "7")])
            .declared(&names.map(limit))
            .expect("readable settings");
        let emptied = names.map(|name| declared.is_emptied(name));
        assert_eq!(emptied, [true, false, false]);
        assert!(!declared.is_emptied("PINLER_UNDECLARED"));
        assert_eq!(declared.parse("PINLER_EMPTY"), Ok(Some(50)), "as before");
    }

    #[test]
    fn every_missing_variable_is_named_at_once() {
        let problems = env(&[])
            .declared(&[
                EnvVar::required("PINLER_ONE", "One."),
                EnvVar::required("PINLER_TWO", "Two."),
                EnvVar::optional("BARE", "Without the prefix."),
            ])
            .expect_err("two are missing, one has a wrong name");
        assert_eq!(
            problems,
            vec![
                ConfigError::Missing("PINLER_ONE".to_owned()),
                ConfigError::Missing("PINLER_TWO".to_owned()),
                ConfigError::Unprefixed("BARE".to_owned()),
            ]
        );
    }
}

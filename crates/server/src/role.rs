// SPDX-License-Identifier: Apache-2.0
//! What a server does. One program does all of it; a large installation starts several, each with a part.

use std::collections::BTreeSet;
use std::str::FromStr;

/// A part of the work of a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// Answers the API.
    Api,
    /// Serves the web app.
    Web,
    /// Answers agents.
    Mcp,
    /// Runs what happens in the background.
    Worker,
}

impl Role {
    const ALL: [Self; 4] = [Self::Api, Self::Web, Self::Mcp, Self::Worker];

    /// Its name on the command line.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Api => "api",
            Self::Web => "web",
            Self::Mcp => "mcp",
            Self::Worker => "worker",
        }
    }
}

/// The roles of a server: at least one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roles(BTreeSet<Role>);

impl Roles {
    /// Every role.
    #[must_use]
    pub fn all() -> Self {
        Self(Role::ALL.into())
    }

    /// Whether this server has the role.
    #[must_use]
    pub fn has(&self, role: Role) -> bool {
        self.0.contains(&role)
    }

    /// All of them, in a fixed order.
    pub fn iter(&self) -> impl Iterator<Item = Role> + '_ {
        self.0.iter().copied()
    }
}

impl std::fmt::Display for Roles {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = self.iter().map(Role::as_str).collect();
        formatter.write_str(&names.join(","))
    }
}

impl FromStr for Roles {
    type Err = String;

    /// Reads `api,worker`, or `all`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut roles = BTreeSet::new();
        for name in text.split(',').map(str::trim) {
            if name == "all" {
                return Ok(Self::all());
            }
            let role = Role::ALL.into_iter().find(|role| role.as_str() == name);
            let unknown = || format!("\"{name}\" is no role: use api, web, mcp, worker or all");
            roles.insert(role.ok_or_else(unknown)?);
        }
        Ok(Self(roles))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_are_a_list_or_all() {
        let some: Roles = "worker, api".parse().expect("roles");
        assert_eq!(some.to_string(), "api,worker");
        assert!(some.has(Role::Api) && !some.has(Role::Web));
        assert_eq!("all".parse(), Ok(Roles::all()));
        for wrong in ["", "api,", "job"] {
            assert!(wrong.parse::<Roles>().is_err(), "{wrong}");
        }
    }
}

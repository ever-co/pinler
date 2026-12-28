// SPDX-License-Identifier: Apache-2.0
//! The account of a workspace at one of the two suppliers.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::secret::Secret;
use ever_pinler_host_rules::{belongs_to_site, is_host_name};
use ever_pinler_plugin_api::host::HostHandle;

use crate::property::{AnalyticsProperty, SearchProperty};
use crate::{
    ACCESS_FIELD, CLIENT_FIELD, CLIENT_SECRET_FIELD, DOMAIN_FIELD, Google, PROPERTY_FIELD,
    REFRESH_FIELD, SITE_FIELD,
};

const NOT_COVERED: &str =
    "The selected property is not configured for this tenant and project domain.";
pub(crate) const NO_SIGN_IN: &str = "Configure OAuth credentials for this tenant.";

/// A way to an access token.
#[derive(Debug, Clone)]
pub(crate) enum SignIn {
    /// One that lasts: every run asks for a new token.
    Lasting {
        client: String,
        secret: Secret,
        refresh: Secret,
    },
    /// A token for the next hour.
    Token(Secret),
}

/// Which figures are read.
#[derive(Debug, Clone)]
pub(crate) enum Property {
    /// A property of Search Console, with its name as it was saved.
    Search {
        name: String,
        property: SearchProperty,
    },
    /// The number of a property of Google Analytics.
    Analytics(String),
}

/// An account, as far as it was filled in.
#[derive(Debug, Clone)]
pub(crate) struct Account {
    /// The domain it is for, in small letters.
    domain: String,
    property: Property,
    sign_in: Option<SignIn>,
}

impl Account {
    /// The account of the handle.
    ///
    /// # Errors
    ///
    /// When it names no domain or no property.
    pub(crate) fn of(google: Google, host: &HostHandle) -> Answer<Self> {
        let domain = value(host, DOMAIN_FIELD).filter(|domain| is_host_name(domain));
        let property = match google {
            Google::SearchConsole => value(host, SITE_FIELD).and_then(|name| {
                let property = SearchProperty::read(name)?;
                let name = name.to_owned();
                Some(Property::Search { name, property })
            }),
            Google::Analytics => value(host, PROPERTY_FIELD)
                .and_then(AnalyticsProperty::read)
                .map(|property| Property::Analytics(property.number)),
        };
        let both = domain.zip(property);
        let (domain, property) =
            both.ok_or_else(|| CallError::halt("not_configured", NOT_COVERED))?;
        Ok(Self {
            domain: domain.to_lowercase(),
            property,
            sign_in: sign_in(host),
        })
    }

    /// Whether figures can be read with it: the property covers the domain it is for, and it has a sign-in.
    pub(crate) fn is_whole(&self) -> Answer<()> {
        self.property_for(&self.domain)?;
        self.sign_in().map(drop)
    }

    /// The property, when it holds the figures of this site.
    pub(crate) fn property_for(&self, site: &str) -> Answer<&Property> {
        let is_covered = match &self.property {
            Property::Search { property, .. } => property.covers(site),
            Property::Analytics(_) => true,
        };
        if is_covered && belongs_to_site(site, &self.domain) {
            return Ok(&self.property);
        }
        Err(CallError::permanent("not_configured", NOT_COVERED))
    }

    /// The way to an access token.
    pub(crate) fn sign_in(&self) -> Answer<&SignIn> {
        let sign_in = self.sign_in.as_ref();
        sign_in.ok_or_else(|| CallError::halt("not_configured", NO_SIGN_IN))
    }
}

/// The sign-in that lasts comes first. It needs the client it was given to.
pub(crate) fn sign_in(host: &HostHandle) -> Option<SignIn> {
    let lasting = (
        value(host, CLIENT_FIELD),
        value(host, CLIENT_SECRET_FIELD),
        value(host, REFRESH_FIELD),
    );
    if let (Some(client), Some(secret), Some(refresh)) = lasting {
        return Some(SignIn::Lasting {
            client: client.to_owned(),
            secret: Secret::new(secret),
            refresh: Secret::new(refresh),
        });
    }
    value(host, ACCESS_FIELD).map(|token| SignIn::Token(Secret::new(token)))
}

/// What a field holds. An empty one holds nothing.
fn value<'a>(host: &'a HostHandle, field: &str) -> Option<&'a str> {
    let value = host.secret(field).ok()?.reveal();
    (!value.is_empty()).then_some(value)
}

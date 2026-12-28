// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values the tables keep, each as its text in the database.

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_templates_api::TemplateKind;
use sea_orm::entity::prelude::*;

/// What a template is for, as its row says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum StoredKind {
    Confirmation,
    Welcome,
    EMail,
    Step,
    Letter,
}

impl From<TemplateKind> for StoredKind {
    fn from(kind: TemplateKind) -> Self {
        match kind {
            TemplateKind::Confirmation => Self::Confirmation,
            TemplateKind::Welcome => Self::Welcome,
            TemplateKind::EMail => Self::EMail,
            TemplateKind::Step => Self::Step,
            TemplateKind::Letter => Self::Letter,
        }
    }
}

impl From<StoredKind> for TemplateKind {
    fn from(kind: StoredKind) -> Self {
        match kind {
            StoredKind::Confirmation => Self::Confirmation,
            StoredKind::Welcome => Self::Welcome,
            StoredKind::EMail => Self::EMail,
            StoredKind::Step => Self::Step,
            StoredKind::Letter => Self::Letter,
        }
    }
}

/// What the messages of a version are sent for. The kind of its template decides it when the version is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "kebab-case")]
pub(crate) enum StoredPurpose {
    Service,
    Marketing,
    Outreach,
    Reply,
}

impl StoredPurpose {
    /// What a message of this kind is sent for.
    pub(crate) fn of(kind: StoredKind) -> Self {
        TemplateKind::from(kind).purpose().into()
    }
}

impl From<PurposeKind> for StoredPurpose {
    fn from(purpose: PurposeKind) -> Self {
        match purpose {
            PurposeKind::Service => Self::Service,
            PurposeKind::Marketing => Self::Marketing,
            PurposeKind::Outreach => Self::Outreach,
            PurposeKind::Reply => Self::Reply,
        }
    }
}

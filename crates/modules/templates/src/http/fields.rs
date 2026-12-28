// SPDX-License-Identifier: Apache-2.0
//! The fields a text may name.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::project_of;
use super::views::KindView;
use crate::fields::{Holds, Known, known};

#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(super) struct FieldFilter {
    /// Only the fields a text of this kind has values for. All of them when left out.
    #[param(inline)]
    kind: Option<KindView>,
}

/// What stands in the place of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateFieldHolds)]
pub(super) enum HoldsView {
    Words,
    /// Yes or no. It decides whether a part of the text shows.
    YesOrNo,
    /// The address of a page, for a link.
    Address,
}

/// A field a text may name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateField)]
pub(super) struct FieldView {
    /// How a text names it, such as contact.first_name.
    name: &'static str,
    /// What a person calls it.
    title: &'static str,
    /// A value it could have. It belongs to nobody.
    example: &'static str,
    holds: HoldsView,
    /// Whether some people have none, so that the text needs other words for them.
    can_be_empty: bool,
}

/// The fields a text may name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TemplateFields)]
pub(super) struct FieldsAnswer {
    fields: Vec<FieldView>,
}

impl From<&Known> for FieldView {
    fn from(field: &Known) -> Self {
        let holds = match field.holds {
            Holds::Words => HoldsView::Words,
            Holds::YesOrNo => HoldsView::YesOrNo,
            Holds::Address => HoldsView::Address,
        };
        Self {
            name: field.name,
            title: field.title,
            example: field.example,
            holds,
            can_be_empty: field.can_be_empty,
        }
    }
}

/// List the fields a text may name
///
/// Whoever sends a message puts a value of the person, the project or the audience in the place of each.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/templates/fields",
    operation_id = "listTemplateFields",
    tag = "Templates",
    params(("id" = Uuid, Path, description = "The project."), FieldFilter),
    responses((status = 200, description = "Successful response.", body = FieldsAnswer))
)]
pub(super) async fn list_template_fields(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(filter): Query<FieldFilter>,
) -> ApiResult<Json<FieldsAnswer>> {
    project_of(&cx, &caller, id).await?;
    let fields = known(filter.kind.map(Into::into));
    Ok(Json(FieldsAnswer {
        fields: fields.map(FieldView::from).collect(),
    }))
}

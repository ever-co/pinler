// SPDX-License-Identifier: Apache-2.0
//! What the document says about the answers every tool can give.

use std::collections::BTreeMap;

use utoipa::IntoResponses;
use utoipa::openapi::content::Content;
use utoipa::openapi::header::HeaderBuilder;
use utoipa::openapi::schema::{ObjectBuilder, Ref, Type};
use utoipa::openapi::{RefOr, Response, ResponseBuilder};

/// The answers of a tool that cannot run now: a limit is used up, or the server is busy.
pub(crate) struct AtLimit;

impl IntoResponses for AtLimit {
    fn responses() -> BTreeMap<String, RefOr<Response>> {
        let used_up = "The per-network, per-workspace or daily limit is used up. Retry-After gives the seconds to wait.";
        let busy = "As many of these checks run as may: Retry-After gives the seconds to wait. Without Retry-After the \
                    tool is not set up on this installation.";
        BTreeMap::from([
            ("429".to_owned(), wait(used_up)),
            ("503".to_owned(), wait(busy)),
        ])
    }
}

fn wait(description: &str) -> RefOr<Response> {
    let seconds = ObjectBuilder::new().schema_type(Type::Integer);
    let wait = HeaderBuilder::new().schema(Some(seconds));
    let problem = Content::new(Some(Ref::from_schema_name("Problem")));
    let answer = ResponseBuilder::new()
        .description(description)
        .header("Retry-After", wait.build())
        .content("application/problem+json", problem);
    answer.build().into()
}

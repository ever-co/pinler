// SPDX-License-Identifier: Apache-2.0
//! Pages the caller has instead of a site: the made-up sites of a demonstration workspace. Nothing leaves the server.

use ever_pinler_core::async_trait;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ever_pinler_research_provider_api::ServedPage;

/// Answers from these pages. Every other address of the site is not found.
pub(crate) struct ServedPages(Vec<ServedPage>);

impl ServedPages {
    pub(crate) const fn new(pages: Vec<ServedPage>) -> Self {
        Self(pages)
    }
}

struct Whole(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for Whole {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl Outbound for ServedPages {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let asked = request.url.as_str();
        let page = self.0.iter().find(|page| page.url == asked);
        let (status, kind, body) = page.map_or((404, "text/plain", ""), |page| {
            (page.status, &*page.content_type, &*page.body)
        });
        let longest = usize::try_from(request.options.max_bytes).unwrap_or(usize::MAX);
        if body.len() > longest {
            return Err(OutboundError::new(
                Reason::TooLarge,
                "the served page is too long",
            ));
        }
        Ok(HttpStream {
            status,
            url: request.url.clone(),
            headers: vec![("content-type".to_owned(), kind.to_owned())],
            body: Box::new(Whole(Some(body.as_bytes().to_vec()))),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

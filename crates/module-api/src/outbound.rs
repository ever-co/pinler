// SPDX-License-Identifier: Apache-2.0
//! Calls of a module to other servers for one workspace.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_plugin_api::outbound::{
    HttpAnswer, HttpRequest, HttpStream, Outbound, OutboundError,
};

/// The client of the host, for the calls of one workspace. They take the share of that workspace and no more, so a
/// server that never answers holds up nobody else.
#[derive(Clone)]
pub struct WorkspaceOutbound {
    client: Arc<dyn Outbound>,
    workspace: WorkspaceId,
}

impl WorkspaceOutbound {
    pub(crate) fn new(client: Arc<dyn Outbound>, workspace: WorkspaceId) -> Self {
        Self { client, workspace }
    }
}

impl std::fmt::Debug for WorkspaceOutbound {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "WorkspaceOutbound({:?})", self.workspace)
    }
}

#[async_trait]
impl Outbound for WorkspaceOutbound {
    async fn open(&self, mut request: HttpRequest) -> Result<HttpStream, OutboundError> {
        request.options.workspace = Some(self.workspace);
        self.client.open(request).await
    }

    /// The client below may answer a whole call in a way of its own.
    async fn send(&self, mut request: HttpRequest) -> Result<HttpAnswer, OutboundError> {
        request.options.workspace = Some(self.workspace);
        self.client.send(request).await
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        self.client.text_records(name).await
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::outbound::Reason;
    use url::Url;
    use uuid::Uuid;

    use super::*;

    /// Refuses every call and says how it was made and for whom.
    struct Refuses;

    fn refusal(how: &str, request: &HttpRequest) -> OutboundError {
        let whom = format!("{how} for {:?}", request.options.workspace);
        OutboundError::new(Reason::Other, whom)
    }

    #[async_trait]
    impl Outbound for Refuses {
        async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
            Err(refusal("open", &request))
        }

        async fn send(&self, request: HttpRequest) -> Result<HttpAnswer, OutboundError> {
            Err(refusal("send", &request))
        }

        async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn a_call_says_for_which_workspace_it_is_made() {
        let workspace = WorkspaceId(Uuid::from_u128(7));
        let outbound = WorkspaceOutbound::new(Arc::new(Refuses), workspace);
        let url = Url::parse("https://example.com/").expect("an address");
        let opened = outbound.open(HttpRequest::get(url.clone())).await.err();
        let sent = outbound.send(HttpRequest::get(url)).await.err();
        for (how, refused) in [("open", opened), ("send", sent)] {
            let refused = refused.expect("a refusal");
            assert_eq!(refused.log, format!("{how} for {:?}", Some(workspace)));
        }
    }
}

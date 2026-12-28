// SPDX-License-Identifier: Apache-2.0
//! From the modules to one router and one document.

use axum::Router;
use axum::middleware::from_fn;
use ever_pinler_auth::Guard;
use ever_pinler_core::name::ModuleId;
use ever_pinler_http::{ModuleRouter, Operations, answer_unchanged, no_operation};
use ever_pinler_module_api::{Module, ModuleContext};
use tower_http::decompression::RequestDecompressionLayer;
use utoipa::openapi::OpenApi;

use crate::document::{Described, joined};
use crate::plain::explain_plain_refusals;

/// The routes of one module with the state they work with.
pub struct ModuleRoutes {
    described: Described,
    router: Router,
}

impl ModuleRoutes {
    /// The routes of a module.
    #[must_use]
    pub fn of(module: &dyn Module, context: ModuleContext) -> Self {
        let routes = Self::new(module.id(), module.router(), context);
        Self {
            described: routes.described.titled(module),
            ..routes
        }
    }

    /// Routes that work with `state`.
    #[must_use]
    pub fn new<S>(module: ModuleId, router: ModuleRouter<S>, state: S) -> Self
    where
        S: Clone + Send + Sync + 'static,
    {
        let (router, document, problems) = router.into_parts();
        Self {
            described: Described::new(module, document, problems),
            router: router.with_state(state),
        }
    }
}

impl std::fmt::Debug for ModuleRoutes {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ModuleRoutes({})", self.described.module)
    }
}

/// The API of a server.
#[derive(Clone)]
pub struct Api {
    /// Every route, behind the guard.
    pub router: Router,
    /// What each operation declares.
    pub document: OpenApi,
}

impl std::fmt::Debug for Api {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let paths = self.document.paths.paths.keys();
        formatter.debug_list().entries(paths).finish()
    }
}

/// Why the routes of the modules do not fit together, all of it at once.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .0.join("\n"))]
pub struct ApiProblems(pub Vec<String>);

/// Puts the routes of the modules behind the guard and beside each other.
pub fn assemble(modules: Vec<ModuleRoutes>, guard: &Guard) -> Result<Api, ApiProblems> {
    let routers = modules
        .into_iter()
        .map(|routes| (routes.described, routes.router));
    let (described, routers): (Vec<Described>, Vec<Router>) = routers.unzip();
    let document = joined(&described)?;
    let mut router = Router::new();
    for (
        Described {
            module, document, ..
        },
        routes,
    ) in described.iter().zip(routers)
    {
        let operations = Operations::of(document, Some(module));
        router = router.merge(guard.around(routes, operations));
    }
    let router = router
        .layer(RequestDecompressionLayer::new())
        .layer(from_fn(answer_unchanged))
        .layer(from_fn(explain_plain_refusals))
        .fallback(no_operation)
        .method_not_allowed_fallback(no_operation);
    Ok(Api { router, document })
}

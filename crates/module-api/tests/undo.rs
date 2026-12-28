// SPDX-License-Identifier: Apache-2.0
//! The note that says how the work of a tool is taken back is checked before the server starts.

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::name::{ModuleId, ToolName};
use ever_pinler_http::{ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::{Module, ModuleContext, tools_of};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use utoipa::ToSchema;

#[derive(ToSchema, serde::Serialize)]
struct Loan {
    id: String,
    book: String,
}

/// A loan with one member more, put together from both in the document.
#[derive(ToSchema, serde::Serialize)]
struct Renewal {
    #[serde(flatten)]
    loan: Loan,
    until: String,
}

#[utoipa::path(post, path = "/v1/loans", operation_id = "lendBook", responses((status = 201, body = Loan)))]
async fn lend_book() {}

#[utoipa::path(delete, path = "/v1/loans/{loanId}", operation_id = "returnBook", params(("loanId" = String, Path)))]
async fn return_book() {}

#[utoipa::path(put, path = "/v1/loans/{loanId}", operation_id = "renewLoan", params(("loanId" = String, Path)), responses((status = 200, body = Renewal)))]
async fn renew_loan() {}

#[utoipa::path(get, path = "/v1/loans", operation_id = "listLoans")]
async fn list_loans() {}

struct Loans {
    lent: fn() -> Undo,
    renewed: fn() -> Undo,
}

impl Module for Loans {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("loans")
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), "Loans", "Lends.", Version::new(0, 1, 0))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        let of = |note| OperationPolicy::new(AccessRule::signed_in(), note);
        let note = |name| ToolNote::new(ToolName::from_static(name));
        ModuleRouter::new()
            .route(
                routes!(lend_book),
                of(note("lend_book").undone_by((self.lent)())),
            )
            .route(
                routes!(renew_loan),
                of(note("renew_loan").undone_by((self.renewed)())),
            )
            .route(routes!(return_book), of(note("return_book")))
            .route(routes!(list_loans), of(note("list_loans")))
    }
}

fn problems(lent: fn() -> Undo) -> Vec<String> {
    let renewed = by_id;
    tools_of(&Loans { lent, renewed }).1
}

fn by_id() -> Undo {
    by("return_book").answer("loanId", "id")
}

fn by(tool: &'static str) -> Undo {
    Undo::by(ToolName::from_static(tool))
}

#[test]
fn a_loan_is_taken_back_with_the_id_of_the_answer() {
    let found = problems(by_id);
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn only_a_tool_of_the_module_that_changes_something_takes_anything_back() {
    let refused = |tool: &str| {
        format!(
            "the tool lend_book is undone by {tool}, which is no tool of its module that changes something"
        )
    };
    assert_eq!(problems(|| by("burn_book")), [refused("burn_book")]);
    assert_eq!(problems(|| by("list_loans")), [refused("list_loans")]);
}

#[test]
fn every_input_comes_from_somewhere() {
    assert_eq!(
        problems(|| by("return_book")),
        ["the tool lend_book is undone by return_book, and nothing says what its loanId is"]
    );
    assert_eq!(
        problems(|| by("return_book").answer("loanId", "number")),
        ["the tool lend_book is undone with number of its answer, which does not have it"]
    );
    assert_eq!(
        problems(|| by("return_book").answer("loanId", "id").fixed("late", true)),
        ["the tool lend_book is undone by return_book with late, which that tool does not take"]
    );
}

#[test]
fn an_answer_put_together_from_two_schemas_has_the_members_of_both() {
    let lent = by_id;
    let found = |renewed| tools_of(&Loans { lent, renewed }).1;
    let known = found(|| by("return_book").answer("loanId", "until"));
    assert_eq!(known, Vec::<String>::new());
    assert_eq!(
        found(|| by("return_book").answer("loanId", "number")),
        ["the tool renew_loan is undone with number of its answer, which does not have it"]
    );
}

#[derive(ToSchema)]
#[expect(dead_code, reason = "only its schema is looked at")]
struct Book {
    id: String,
    title: String,
}

#[derive(ToSchema)]
#[expect(dead_code, reason = "only its schema is looked at")]
#[schema(rename_all = "camelCase")]
struct Shown {
    enabled: bool,
    shelf_id: Option<String>,
}

#[derive(ToSchema)]
#[expect(dead_code, reason = "only its schema is looked at")]
#[schema(rename_all = "camelCase")]
struct Shelf {
    shelf_id: Option<String>,
}

#[derive(ToSchema)]
#[expect(dead_code, reason = "only its schema is looked at")]
#[schema(rename_all = "camelCase")]
struct Discarded {
    book_id: String,
}

#[utoipa::path(post, path = "/v1/projects/{id}/books/{bookId}/copy", operation_id = "copyBook", params(("id" = String, Path), ("bookId" = String, Path)), request_body = Shelf, responses((status = 201, body = Book)))]
async fn copy_book() {}

#[utoipa::path(delete, path = "/v1/projects/{id}/books/{bookId}", operation_id = "removeBook", params(("id" = String, Path), ("bookId" = String, Path)))]
async fn remove_book() {}

#[utoipa::path(post, path = "/v1/projects/{id}/books/discard", operation_id = "discardBook", params(("id" = String, Path)), request_body = Discarded)]
async fn discard_book() {}

#[utoipa::path(post, path = "/v1/projects/{id}/books/{bookId}/archive", operation_id = "archiveBook", params(("id" = String, Path), ("bookId" = String, Path)))]
async fn archive_book() {}

#[utoipa::path(post, path = "/v1/projects/{id}/books/{bookId}/restore", operation_id = "restoreBook", params(("id" = String, Path), ("bookId" = String, Path)))]
async fn restore_book() {}

#[utoipa::path(patch, path = "/v1/projects/{id}/books/{bookId}", operation_id = "updateBook", params(("id" = String, Path), ("bookId" = String, Path)), request_body = Shown)]
async fn update_book() {}

#[utoipa::path(delete, path = "/v1/projects/{id}/books/{bookId}/copy", operation_id = "revokeCopy", params(("id" = String, Path), ("bookId" = String, Path)))]
async fn revoke_copy() {}

struct Books(fn() -> Undo);

impl Module for Books {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("books")
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), "Books", "Copies.", Version::new(0, 1, 0))
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        let of = |note| OperationPolicy::new(AccessRule::signed_in(), note);
        let note = |name| {
            let note = ToolNote::new(ToolName::from_static(name));
            note.rename(Member::path("id"), "projectId")
        };
        // Its own mark says that nothing is lost, as with everything that goes into an archive.
        let gentle = ToolHints::writes().destructive(false);
        ModuleRouter::new()
            .route(
                routes!(copy_book),
                of(note("copy_book").undone_by((self.0)())),
            )
            .route(routes!(remove_book), of(note("remove_book")))
            .route(routes!(discard_book), of(note("discard_book")))
            .route(
                routes!(archive_book),
                of(note("archive_book").hints(gentle)),
            )
            .route(routes!(restore_book), of(note("restore_book")))
            .route(routes!(update_book), of(note("update_book")))
            .route(routes!(revoke_copy), of(note("revoke_copy")))
    }
}

fn copied(undo: fn() -> Undo) -> Vec<String> {
    tools_of(&Books(undo)).1
}

/// The original has the id the copy was made from, and the copy has the id of the answer.
#[test]
fn what_takes_a_copy_away_never_gets_the_id_of_the_original() {
    let refused = |tool: &str| {
        [format!(
            "the tool copy_book is undone by {tool}, which takes something away, and does not say that its bookId comes from the answer: it could take away what the call was given"
        )]
    };
    assert_eq!(copied(|| by("remove_book")), refused("remove_book"));
    assert_eq!(copied(|| by("discard_book")), refused("discard_book"));
    assert_eq!(copied(|| by("archive_book")), refused("archive_book"));
    assert_eq!(
        copied(|| by("update_book").fixed("enabled", false)),
        refused("update_book")
    );
    assert_eq!(
        copied(|| by("remove_book").fixed("bookId", "the first")),
        refused("remove_book")
    );
    // The shelf of the copy comes from the call: it is a detail of the book, and no shelf goes away.
    let said: [fn() -> Undo; 4] = [
        || by("remove_book").answer("bookId", "id"),
        || by("discard_book").answer("bookId", "id"),
        || by("archive_book").answer("bookId", "id"),
        || {
            by("update_book")
                .answer("bookId", "id")
                .fixed("enabled", false)
        },
    ];
    for undo in said {
        assert_eq!(copied(undo), Vec::<String>::new());
    }
}

#[test]
fn what_takes_nothing_away_may_get_the_id_of_the_call() {
    let kept: [fn() -> Undo; 3] = [
        || by("restore_book"),
        || by("update_book").fixed("enabled", true),
        // It has the address of the copy, so it cannot reach the book.
        || by("revoke_copy"),
    ];
    for undo in kept {
        assert_eq!(copied(undo), Vec::<String>::new());
    }
}

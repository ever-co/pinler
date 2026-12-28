// SPDX-License-Identifier: Apache-2.0
//! What people read when something is refused, with the codes the screens know.

use ever_pinler_core::problem::Problem;

/// A return address that leads to another site.
pub(crate) fn foreign_destination() -> Problem {
    Problem::bad_request("Use a destination on this workspace.")
}

pub(crate) fn store_is_down() -> Problem {
    let message = "The sign-in service is unavailable.";
    Problem::unavailable("sign_in_unavailable", message)
}

pub(crate) fn too_many_tries() -> Problem {
    let message = "Too many requests. Please try again later.";
    Problem::new(429, "too_many_requests", message)
}

/// Nobody, or a session that ended.
pub(crate) fn no_session() -> Problem {
    Problem::unauthorized("Sign in to your workspace.")
}

pub(crate) fn no_method_id() -> Problem {
    Problem::bad_request("Supply a sign-in method identifier.")
}

/// Also for a method of somebody else.
pub(crate) fn no_method() -> Problem {
    Problem::not_found("This sign-in method was not found.")
}

pub(crate) fn password_stays() -> Problem {
    Problem::bad_request("Use password recovery to manage your password.")
}

pub(crate) fn last_method() -> Problem {
    let message = "Keep one available sign-in method.";
    Problem::conflict("LAST_SIGN_IN_METHOD", message)
}

/// One sentence for an address nobody has, a wrong password and a person without one.
pub(crate) fn wrong_password() -> Problem {
    let message = "Invalid email or password";
    Problem::new(401, "INVALID_EMAIL_OR_PASSWORD", message)
}

pub(crate) fn address_not_proven() -> Problem {
    Problem::forbidden("EMAIL_NOT_VERIFIED", "Email not verified")
}

pub(crate) fn no_address() -> Problem {
    Problem::new(400, "INVALID_EMAIL", "Invalid email")
}

pub(crate) fn password_is_short() -> Problem {
    Problem::new(400, "PASSWORD_TOO_SHORT", "Password too short")
}

pub(crate) fn password_is_long() -> Problem {
    Problem::new(400, "PASSWORD_TOO_LONG", "Password too long")
}

/// One sentence for a link to a new password that was used, has ended or never existed.
pub(crate) fn reset_link_is_spent() -> Problem {
    Problem::new(400, "INVALID_TOKEN", "Invalid token")
}

pub(crate) fn passwords_are_off() -> Problem {
    let message = "Email and password is not enabled";
    Problem::new(400, "EMAIL_PASSWORD_DISABLED", message)
}

pub(crate) fn registration_is_off() -> Problem {
    let message = "Email and password sign up is not enabled";
    Problem::new(400, "EMAIL_PASSWORD_SIGN_UP_DISABLED", message)
}

/// No mail server is set, or the operator switched links by mail off. The old server answered with nothing.
pub(crate) fn mail_links_are_off() -> Problem {
    let message = "Signing in with a link by mail is not enabled";
    Problem::new(404, "MAIL_LINK_DISABLED", message)
}

pub(crate) fn provider_is_off() -> Problem {
    Problem::new(404, "PROVIDER_NOT_FOUND", "Provider not found")
}

/// `GET /v1/demo` on an installation that is no demo.
pub(crate) fn no_demo() -> Problem {
    Problem::not_found("This deployment is not a demo.")
}

/// The operator closed the door for visitors.
pub(crate) fn visitors_are_off() -> Problem {
    let message = "Starting without an account is unavailable. Sign in or create an account.";
    Problem::not_found(message)
}

pub(crate) fn unreadable_start() -> Problem {
    Problem::bad_request("Invalid start request.")
}

/// A calculation that is wrong or was never asked for.
pub(crate) fn wrong_calculation() -> Problem {
    Problem::bad_request("Start again from the home page.")
}

pub(crate) fn start_has_ended() -> Problem {
    Problem::bad_request("This start link expired. Start again from the home page.")
}

pub(crate) fn start_is_spent() -> Problem {
    let message = "This start link was already used. Start again from the home page.";
    Problem::bad_request(message)
}

pub(crate) fn network_is_full() -> Problem {
    let message = "Too many new workspaces from this network. Sign in, or try again later.";
    Problem::new(429, START_LIMIT, message)
}

pub(crate) fn day_is_full() -> Problem {
    let message = "New workspaces are paused for today. Sign in, or try again tomorrow.";
    Problem::new(429, START_LIMIT, message)
}

/// A start that stopped halfway and left nothing behind.
pub(crate) fn start_failed() -> Problem {
    let message = "Your workspace could not be opened. Try again in a moment.";
    Problem::unavailable("start_failed", message)
}

const START_LIMIT: &str = "ANONYMOUS_START_LIMIT";

#[cfg(test)]
mod tests {
    use ever_pinler_test_utils::is_old_sentence;

    use super::*;

    #[test]
    fn every_sentence_is_the_one_people_know() {
        let own = [
            foreign_destination(),
            store_is_down(),
            no_session(),
            no_method_id(),
            no_method(),
            password_stays(),
            last_method(),
            no_demo(),
            visitors_are_off(),
            unreadable_start(),
            wrong_calculation(),
            start_has_ended(),
            start_is_spent(),
            network_is_full(),
            day_is_full(),
            start_failed(),
        ];
        let new = own.iter().map(|refusal| refusal.message.as_str());
        let new: Vec<_> = new.filter(|one| !is_old_sentence(one)).collect();
        assert_eq!(new, Vec::<&str>::new());
    }

    /// These came from a library of the old product, so its ledger does not have them.
    #[test]
    fn the_library_said_the_others() {
        let said = |refusal: Problem| (refusal.status, refusal.code.into_owned());
        assert_eq!(
            said(wrong_password()),
            (401, "INVALID_EMAIL_OR_PASSWORD".to_owned())
        );
        assert_eq!(
            said(address_not_proven()),
            (403, "EMAIL_NOT_VERIFIED".to_owned())
        );
        assert_eq!(said(no_address()), (400, "INVALID_EMAIL".to_owned()));
        assert_eq!(
            said(password_is_short()),
            (400, "PASSWORD_TOO_SHORT".to_owned())
        );
        assert_eq!(
            said(password_is_long()),
            (400, "PASSWORD_TOO_LONG".to_owned())
        );
        assert_eq!(
            said(reset_link_is_spent()),
            (400, "INVALID_TOKEN".to_owned())
        );
        assert_eq!(
            said(passwords_are_off()),
            (400, "EMAIL_PASSWORD_DISABLED".to_owned())
        );
        let off = (400, "EMAIL_PASSWORD_SIGN_UP_DISABLED".to_owned());
        assert_eq!(said(registration_is_off()), off);
        let off = (404, "MAIL_LINK_DISABLED".to_owned());
        assert_eq!(said(mail_links_are_off()), off);
        assert_eq!(
            said(provider_is_off()),
            (404, "PROVIDER_NOT_FOUND".to_owned())
        );
        assert_eq!(said(too_many_tries()).0, 429);
    }
}

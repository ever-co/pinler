// SPDX-License-Identifier: Apache-2.0
//! The talk itself, step by step.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::outbound::OutboundError;
use ever_pinler_plugin_api::wire::{PlainWire, Wire, WireOptions, WireTarget, Wires};

use crate::mail::{END, is_address, stuffed};
use crate::reply::{Answer, Heard};
use crate::{Step, Trouble};

/// A line of a server that is longer than this is none. RFC 5321 allows 512, and some write more.
const LONGEST_LINE: usize = 4096;
/// What a computer without a name of its own says of itself.
const NO_NAME: &str = "[127.0.0.1]";

/// When a server encrypts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encryption {
    /// From the first byte, as on port 465.
    FromTheStart,
    /// When it is asked to, as on port 587. One that offers none is not used.
    WhenAsked,
}

/// A mail server.
#[derive(Debug, Clone, Copy)]
pub struct Server<'a> {
    /// Its name.
    pub host: &'a str,
    /// Its port.
    pub port: u16,
    /// When it encrypts.
    pub encryption: Encryption,
    /// The name we say for ourselves: a domain of the sender. Anything else is said as an address.
    pub our_name: &'a str,
    /// The longest life of the talk, in milliseconds.
    pub timeout_ms: u64,
}

/// An encrypted talk with a server that has greeted us.
pub struct Talk {
    wire: Box<dyn Wire>,
    /// What came and was not read yet.
    heard: Vec<u8>,
    abilities: Vec<String>,
}

impl Talk {
    /// Connects, encrypts and greets. Before the encryption stands, only the greeting and the wish for it leave.
    pub async fn begin(wires: &dyn Wires, server: &Server<'_>) -> Result<Self, Trouble> {
        let to = WireTarget::new(server.host, server.port).options(WireOptions {
            timeout_ms: server.timeout_ms,
            ..WireOptions::default()
        });
        let greeting = format!("EHLO {}", said_name(server.our_name));
        let wire = match server.encryption {
            Encryption::FromTheStart => wires.open(to).await.map_err(Trouble::NotOpened)?,
            Encryption::WhenAsked => {
                let open = wires.open_plainly(to).await.map_err(Trouble::NotOpened)?;
                encrypted(open, &greeting).await?
            }
        };
        let mut talk = Self {
            wire,
            heard: Vec::new(),
            abilities: Vec::new(),
        };
        // After it was asked to encrypt, a server waits for our greeting and says nothing first.
        if server.encryption == Encryption::FromTheStart {
            talk.expect(Step::Greeting, 220).await?;
        }
        let answer = talk.ask(Step::Greeting, &greeting, 250).await?;
        talk.abilities = answer.lines;
        Ok(talk)
    }

    /// Signs in with the first way the server offers that we know.
    pub async fn sign_in(&mut self, user: &str, password: &Secret) -> Result<(), Trouble> {
        let password = password.reveal();
        if user.contains('\0') || password.contains('\0') {
            return Err(Trouble::NoSignIn);
        }
        if self.signs_in_with("PLAIN") {
            let both = STANDARD.encode(format!("\0{user}\0{password}"));
            self.ask(Step::SignIn, &format!("AUTH PLAIN {both}"), 235)
                .await?;
            return Ok(());
        }
        if !self.signs_in_with("LOGIN") {
            return Err(Trouble::NoSignIn);
        }
        self.ask(Step::SignIn, "AUTH LOGIN", 334).await?;
        self.ask(Step::SignIn, &STANDARD.encode(user), 334).await?;
        let password = STANDARD.encode(password);
        self.ask(Step::SignIn, &password, 235).await?;
        Ok(())
    }

    /// Hands one mail over for one person. The bytes are a whole mail with its heads.
    pub async fn hand_over(&mut self, from: &str, to: &str, mail: &[u8]) -> Result<(), Trouble> {
        let mail = stuffed(mail).filter(|_| is_address(from) && is_address(to));
        let mail = mail.ok_or(Trouble::NotAMail)?;
        self.ask(Step::Sender, &format!("MAIL FROM:<{from}>"), 250)
            .await?;
        self.ask(Step::Recipient, &format!("RCPT TO:<{to}>"), 250)
            .await?;
        self.ask(Step::Text, "DATA", 354).await?;
        let sent = self.wire.send(&mail).await;
        sent.map_err(|_| Trouble::Broken(Step::Text))?;
        // From here on the server may take the mail.
        let ended = self.wire.send(END).await;
        ended.map_err(|_| Trouble::Lost)?;
        let answer = self.answer().await.ok_or(Trouble::Lost)?;
        match answer.code() {
            200..300 => Ok(()),
            400..600 => Err(Trouble::Refused(Step::End, answer.reply())),
            _ => Err(Trouble::Lost),
        }
    }

    /// Says goodbye. What happens now changes nothing any more.
    pub async fn end(mut self) {
        let _said = self.wire.send(b"QUIT\r\n").await;
    }

    fn signs_in_with(&self, way: &str) -> bool {
        let ways = self.abilities.iter().filter_map(|line| {
            let (word, ways) = line.split_once([' ', '='])?;
            word.eq_ignore_ascii_case("AUTH").then_some(ways)
        });
        let mut ways = ways.flat_map(|ways| ways.split(' '));
        ways.any(|one| one.eq_ignore_ascii_case(way))
    }

    /// Says one line and waits for the answer with this number.
    async fn ask(&mut self, step: Step, line: &str, wanted: u16) -> Result<Answer, Trouble> {
        let sent = self.wire.send(format!("{line}\r\n").as_bytes()).await;
        sent.map_err(|_| Trouble::Broken(step))?;
        self.expect(step, wanted).await
    }

    async fn expect(&mut self, step: Step, wanted: u16) -> Result<Answer, Trouble> {
        let answer = self.answer().await.ok_or(Trouble::Broken(step))?;
        as_wanted(answer, step, wanted)
    }

    /// The next whole answer. None when the line ends first, or when it is no answer.
    async fn answer(&mut self) -> Option<Answer> {
        let mut answer = Answer::default();
        loop {
            let line = self.line().await?;
            match answer.add(&line) {
                Heard::More => {}
                Heard::Whole => return Some(answer),
                Heard::Nonsense => return None,
            }
        }
    }

    async fn line(&mut self) -> Option<String> {
        loop {
            if let Some(end) = self.heard.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.heard.drain(..=end).collect();
                let line = String::from_utf8_lossy(&line);
                return Some(line.trim_end_matches(['\r', '\n']).to_owned());
            }
            if self.heard.len() > LONGEST_LINE {
                return None;
            }
            let more = self.wire.receive().await.ok()??;
            self.heard.extend_from_slice(&more);
        }
    }
}

/// The name in the form an open line may carry.
fn said_name(name: &str) -> &str {
    let is_part = |sign: char| sign.is_ascii_alphanumeric() || ".-".contains(sign);
    let is_name = name.contains('.') && name.chars().all(is_part);
    if is_name { name } else { NO_NAME }
}

fn as_wanted(answer: Answer, step: Step, wanted: u16) -> Result<Answer, Trouble> {
    // 251 and 252 at a recipient are a yes too: the server hands the mail on, or did not check.
    let is_yes = answer.code() == wanted || (wanted == 250 && matches!(answer.code(), 251 | 252));
    if is_yes {
        return Ok(answer);
    }
    let reply = answer.reply();
    if reply.is_for_now() || reply.is_for_good() {
        return Err(Trouble::Refused(step, reply));
    }
    Err(Trouble::Broken(step))
}

/// Asks an open server for its encryption. Whoever stands on the way can change what is heard here, so the only thing
/// taken from it is that the encryption is offered.
async fn encrypted(mut open: Box<dyn PlainWire>, greeting: &str) -> Result<Box<dyn Wire>, Trouble> {
    heard_openly(open.as_mut(), Step::Greeting, 220).await?;
    say_openly(open.as_mut(), Step::Greeting, greeting).await?;
    let abilities = heard_openly(open.as_mut(), Step::Greeting, 250).await?;
    let offers_it = |line: &String| line.trim().eq_ignore_ascii_case("STARTTLS");
    if !abilities.lines.iter().any(offers_it) {
        let _said = open.say("QUIT").await;
        return Err(Trouble::NoEncryption);
    }
    say_openly(open.as_mut(), Step::Encryption, "STARTTLS").await?;
    heard_openly(open.as_mut(), Step::Encryption, 220).await?;
    open.encrypt().await.map_err(Trouble::NotOpened)
}

async fn say_openly(open: &mut dyn PlainWire, step: Step, line: &str) -> Result<(), Trouble> {
    let broken = |_: OutboundError| Trouble::Broken(step);
    open.say(line).await.map_err(broken)
}

async fn heard_openly(
    open: &mut dyn PlainWire,
    step: Step,
    wanted: u16,
) -> Result<Answer, Trouble> {
    let mut answer = Answer::default();
    loop {
        let line = open.hear().await.map_err(|_| Trouble::Broken(step))?;
        match answer.add(&line) {
            Heard::More => {}
            Heard::Whole => return as_wanted(answer, step, wanted),
            Heard::Nonsense => return Err(Trouble::Broken(step)),
        }
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::outbound::Reason;

    use super::*;
    use crate::Reply;
    use crate::testing::{Does, PlayedServer};

    const MAIL: &[u8] = b"Subject: News\r\n\r\nOne line.\r\n.hidden\r\n";
    const FROM: &str = "news@example.com";
    const TO: &str = "bo@example.com";
    const BOTH: [Encryption; 2] = [Encryption::FromTheStart, Encryption::WhenAsked];

    fn at(encryption: Encryption) -> Server<'static> {
        Server {
            host: "mail.test",
            port: 587,
            encryption,
            our_name: "example.com",
            timeout_ms: 1000,
        }
    }

    async fn talk(server: &PlayedServer, encryption: Encryption) -> Result<(), Trouble> {
        let password = Secret::new("made-up");
        let mut talk = Talk::begin(server, &at(encryption)).await?;
        talk.sign_in("ada", &password).await?;
        talk.hand_over(FROM, TO, MAIL).await?;
        talk.end().await;
        Ok(())
    }

    #[tokio::test]
    async fn a_mail_goes_over_an_encrypted_line() {
        for encryption in BOTH {
            let server = PlayedServer::default();
            assert_eq!(talk(&server, encryption).await, Ok(()));
            let received = server.received();
            let [mail] = received.as_slice() else {
                panic!("one mail, not {}", received.len());
            };
            assert_eq!(
                (mail.from.as_str(), mail.to.as_slice()),
                (FROM, &[TO.to_owned()][..])
            );
            assert_eq!(mail.mail, MAIL, "without the dots of the way");
            assert!(mail.was_encrypted);
            assert_eq!(server.logins(), [("ada".to_owned(), "made-up".to_owned())]);
        }
    }

    #[tokio::test]
    async fn only_the_wish_for_encryption_leaves_openly() {
        let server = PlayedServer::default();
        assert_eq!(talk(&server, Encryption::WhenAsked).await, Ok(()));
        assert_eq!(server.heard_openly(), ["EHLO example.com", "STARTTLS"]);
        let from_the_start = PlayedServer::default();
        assert_eq!(
            talk(&from_the_start, Encryption::FromTheStart).await,
            Ok(())
        );
        assert_eq!(from_the_start.heard_openly(), Vec::<String>::new());
    }

    /// The server offers the sign-in, and it still learns nothing.
    #[tokio::test]
    async fn without_encryption_there_is_no_talk() {
        let server = PlayedServer::without_encryption();
        let ended = talk(&server, Encryption::WhenAsked).await;
        assert_eq!(ended, Err(Trouble::NoEncryption));
        assert_eq!(server.heard_openly(), ["EHLO example.com", "QUIT"]);
        assert_eq!((server.logins().len(), server.received().len()), (0, 0));
        let refuses = PlayedServer::default();
        refuses.next(Does::Says(Step::Encryption, "454 4.7.0 not now"));
        let ended = talk(&refuses, Encryption::WhenAsked).await;
        assert!(matches!(ended, Err(Trouble::Refused(Step::Encryption, _))));
        assert_eq!(refuses.logins().len(), 0);
    }

    #[tokio::test]
    async fn a_line_that_ends_before_the_mail_does_has_taken_nothing() {
        let steps = [
            Step::Greeting,
            Step::Encryption,
            Step::SignIn,
            Step::Sender,
            Step::Recipient,
            Step::Text,
        ];
        for encryption in BOTH {
            for step in steps {
                if step == Step::Encryption && encryption == Encryption::FromTheStart {
                    continue;
                }
                let server = PlayedServer::default();
                server.next(Does::Ends(step));
                let ended = talk(&server, encryption).await;
                assert_eq!(ended, Err(Trouble::Broken(step)), "{encryption:?}");
                assert_eq!(server.received().len(), 0, "{step:?}");
            }
            let server = PlayedServer::default();
            server.next(Does::BreaksInside);
            let ended = talk(&server, encryption).await;
            assert_eq!(ended, Err(Trouble::Broken(Step::Text)));
            assert_eq!(server.received().len(), 0);
        }
    }

    #[tokio::test]
    async fn after_the_end_of_the_mail_nobody_knows() {
        let server = PlayedServer::default();
        server.next(Does::Ends(Step::End));
        let ended = talk(&server, Encryption::FromTheStart).await;
        assert_eq!(ended, Err(Trouble::Lost));
        assert_eq!(server.received().len(), 1, "it was taken");
        for nonsense in ["354 go on", "hello", "299999", "250-more and no end"] {
            let server = PlayedServer::default();
            server.next(Does::Says(Step::End, nonsense));
            let ended = talk(&server, Encryption::FromTheStart).await;
            assert_eq!(ended, Err(Trouble::Lost), "{nonsense}");
        }
    }

    #[tokio::test]
    async fn a_no_is_told_with_its_step_and_its_numbers() {
        for (step, words, code, reason) in [
            (Step::Greeting, "554 no service here", 554, None),
            (Step::SignIn, "535 5.7.8 not you", 535, Some("5.7.8")),
            (Step::Sender, "550 5.7.1 not yours", 550, Some("5.7.1")),
            (Step::Recipient, "450 4.2.1 later", 450, Some("4.2.1")),
            (Step::Text, "421 closing", 421, None),
            (Step::End, "552 5.3.4 too large", 552, Some("5.3.4")),
        ] {
            let server = PlayedServer::default();
            server.next(Does::Says(step, words));
            let reply = Reply {
                code,
                reason: reason.map(str::to_owned),
            };
            let ended = talk(&server, Encryption::FromTheStart).await;
            assert_eq!(ended, Err(Trouble::Refused(step, reply)));
            assert_eq!(server.received().len(), 0, "{step:?}");
        }
        let elsewhere = PlayedServer::default();
        elsewhere.next(Does::Says(Step::Greeting, "HTTP/1.1 400 Bad Request"));
        let ended = talk(&elsewhere, Encryption::FromTheStart).await;
        assert_eq!(ended, Err(Trouble::Broken(Step::Greeting)));
        let nobody = PlayedServer::default();
        nobody.next(Does::NotOpen(Reason::ConnectionRefused));
        let ended = talk(&nobody, Encryption::WhenAsked).await;
        let Err(Trouble::NotOpened(error)) = ended else {
            panic!("it was not opened: {ended:?}");
        };
        assert_eq!(error.reason, Reason::ConnectionRefused);
    }

    #[tokio::test]
    async fn it_signs_in_the_way_the_server_knows() {
        for ways in ["PLAIN", "LOGIN", "XOAUTH2 login"] {
            let server = PlayedServer::with_ways(ways);
            assert_eq!(
                talk(&server, Encryption::FromTheStart).await,
                Ok(()),
                "{ways}"
            );
            assert_eq!(server.logins(), [("ada".to_owned(), "made-up".to_owned())]);
        }
        let other = PlayedServer::with_ways("XOAUTH2 GSSAPI");
        let ended = talk(&other, Encryption::FromTheStart).await;
        assert_eq!(ended, Err(Trouble::NoSignIn));
        assert_eq!(other.logins().len(), 0);
    }

    #[tokio::test]
    async fn an_address_or_a_mail_cannot_add_a_command() {
        let server = PlayedServer::default();
        let begun = Talk::begin(&server, &at(Encryption::FromTheStart)).await;
        let mut talk = begun.expect("a talk");
        let two = "bo@example.com>\r\nRCPT TO:<x@example.com";
        let ends_early = b"One.\n.\nMAIL FROM:<x@example.com>\r\n";
        for (from, to, mail) in [(FROM, two, MAIL), (two, TO, MAIL), (FROM, TO, ends_early)] {
            let refused = talk.hand_over(from, to, mail).await;
            assert_eq!(refused, Err(Trouble::NotAMail));
        }
        assert_eq!(talk.hand_over(FROM, TO, MAIL).await, Ok(()));
        assert_eq!(server.received().len(), 1, "nothing of the others was said");
        assert_eq!(server.received()[0].to, [TO]);
    }

    #[test]
    fn a_name_that_is_none_is_said_as_an_address() {
        assert_eq!(said_name("example.com"), "example.com");
        for other in [
            "",
            "localhost",
            "ex ample.com",
            "a.b\r\nAUTH",
            "bücher.example",
        ] {
            assert_eq!(said_name(other), "[127.0.0.1]", "{other:?}");
        }
    }
}

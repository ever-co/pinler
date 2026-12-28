// SPDX-License-Identifier: Apache-2.0
//! The cover of a post. The site keeps one copy of each picture, found again by its name. What it shows and who made it
//! are written each time, so a changed description reaches the site, unless the copy belongs to another account.

use std::fmt::Write as _;

use ever_pinler_article_output::escape_html;
use ever_pinler_cms_wire::{id, part};
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::outbound::{Bytes, HttpAnswer, HttpRequest, Method};
use ever_pinler_publish_target_api::failure::codes;
use ever_pinler_publish_target_api::{Cover, Step};
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use time::OffsetDateTime;
use url::Url;

use crate::CMS;
use crate::site::{WordPressSite, quoted};

/// The largest picture that is copied to a site.
const COVER_BYTES: u64 = 10_000_000;
/// How a library of pictures knows who asks.
const AGENT: &str = "EverPinler/0.1 (https://github.com/ever-co/pinler)";
const TYPES: [(&str, &str); 3] = [
    ("image/jpeg", "jpg"),
    ("image/png", "png"),
    ("image/webp", "webp"),
];

/// A picture on its way to the site.
struct Picture {
    bytes: Vec<u8>,
    kind: &'static str,
    extension: &'static str,
}

#[derive(Serialize)]
struct Described {
    alt_text: String,
    /// HTML there.
    caption: String,
}

/// The name of the copy: the same picture has the same name on every site.
fn file_name(url: &str) -> String {
    let hash = Sha256::digest(url.as_bytes());
    let mut name = "pinler-cover-".to_owned();
    for byte in hash.iter().take(8) {
        let _ = write!(name, "{byte:02x}");
    }
    name
}

/// The picture cannot be a cover, and another try would not change that.
fn unfit(log: String, sentence: &str) -> CallError {
    let sentence = format!("{sentence} Choose another cover in Pinler, then send this again.");
    CallError::permanent(codes::COVER_REFUSED, log).person(sentence)
}

fn not_read(log: impl Into<String>, sentence: impl Into<String>) -> CallError {
    CallError::retry(codes::COVER_NOT_READ, log.into()).person(sentence)
}

fn picture(answer: HttpAnswer) -> Answer<Picture> {
    let status = answer.status;
    if status != 200 {
        let log = format!("the picture answered {status}");
        let sentence = format!("The cover image answered {status} when Pinler downloaded it.");
        let is_busy = status == 429 || status >= 500;
        return Err(if is_busy {
            not_read(log, sentence)
        } else {
            unfit(log, &sentence)
        });
    }
    let kind = answer.header("content-type").unwrap_or_default();
    let kind = kind.split(';').next().unwrap_or_default().trim();
    let known = TYPES
        .into_iter()
        .find(|(one, _)| one.eq_ignore_ascii_case(kind));
    let Some((kind, extension)) = known else {
        let sentence = "The cover image is not a JPEG, PNG or WebP file.";
        return Err(unfit("the picture has another type".to_owned(), sentence));
    };
    Ok(Picture {
        bytes: answer.body.0,
        kind,
        extension,
    })
}

impl WordPressSite {
    /// The id of the copy of a cover, made when it is not there, with its description written.
    pub(crate) async fn featured(&self, deadline: OffsetDateTime, cover: &Cover) -> Answer<String> {
        let name = file_name(&cover.url);
        let step = Step::FindCover;
        let path = format!("media?_fields=id&slug={name}");
        let found = self.read(deadline, &step, &path).await?;
        if found.status != 200 {
            return Err(found.refused(&step));
        }
        // Only an empty list says that there is no copy. Anything else would copy the picture again at every attempt.
        let copies = found.body.as_array().ok_or_else(|| CMS.no_post(&step))?;
        let copy = match copies.first() {
            Some(copy) => id(CMS, &step, copy)?,
            None => self.upload(deadline, cover, &name).await?,
        };
        let step = Step::DescribeCover;
        let words = Described {
            alt_text: quoted(&cover.alt),
            caption: quoted(&escape_html(&cover.credit)),
        };
        let path = format!("media/{}", part(&copy));
        let described = self.write(deadline, &step, &path, &words).await?;
        // An author may show a picture another account copied, and may not change its words. The article goes out with
        // the words that stand there.
        let is_of_somebody_else = described.status == 403;
        if described.status != 200 && !is_of_somebody_else {
            return Err(described.refused(&step));
        }
        Ok(copy)
    }

    /// Reads the picture where it stands, without the sign-in.
    async fn download(&self, deadline: OffsetDateTime, cover: &Cover) -> Answer<Picture> {
        let sentence = "Pinler could not download the cover image.";
        let address = Url::parse(&cover.url);
        let address = address.map_err(|_| not_read("the cover has no address", sentence))?;
        let request = HttpRequest::get(address)
            .header("user-agent", AGENT)
            .header("accept", "image/*");
        let answer = self.site.fetch(deadline, COVER_BYTES, request).await?;
        picture(answer.map_err(|error| not_read(error.log, sentence))?)
    }

    async fn upload(&self, deadline: OffsetDateTime, cover: &Cover, name: &str) -> Answer<String> {
        let picture = self.download(deadline, cover).await?;
        let step = Step::UploadCover;
        let file = format!("attachment; filename=\"{name}.{}\"", picture.extension);
        let mut request = self.request(Method::Post, "media")?;
        request = request
            .header("content-type", picture.kind)
            .header("content-disposition", file);
        request.body = Bytes(picture.bytes);
        let answer = self.send(deadline, &step, request).await?;
        if !answer.is_made() {
            return Err(answer.refused(&step));
        }
        id(CMS, &step, &answer.body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_has_one_name_that_comes_from_its_address() {
        let name = file_name("https://pictures.example.com/salon-chair.jpg");
        assert_eq!(name.len(), "pinler-cover-".len() + 16);
        assert_eq!(
            name,
            file_name("https://pictures.example.com/salon-chair.jpg")
        );
        assert_ne!(name, file_name("https://pictures.example.com/other.jpg"));
    }
}

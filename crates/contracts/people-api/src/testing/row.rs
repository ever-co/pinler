// SPDX-License-Identifier: Apache-2.0
//! How the details of a person change: filled, cleared, merged.

use crate::{
    Contact, FillRule, FoundPerson, GivenPerson, Known, KnownSource, MAX_ALSO, MAX_TAGS, Profile,
    Source, is_same_tag,
};

/// Puts new details into the known ones. An empty text clears one when it may be written over.
pub(super) fn fill(known: &mut Profile, mut new: Profile, rule: FillRule) {
    for (known, new) in known.single().into_iter().zip(new.single()) {
        let may_write = rule == FillRule::Overwrite || known.is_none();
        if may_write && new.is_some() {
            *known = new.take().filter(|text| !text.is_empty());
        }
    }
    for (name, value) in new.custom {
        if rule == FillRule::EmptyOnly && known.custom.contains_key(&name) {
            continue;
        }
        if value.is_empty() {
            known.custom.remove(&name);
        } else {
            known.custom.insert(name, value);
        }
    }
}

/// Writes down where somebody comes from, once.
pub(super) fn note_source(contact: &mut Contact, source: Source, brought_address: bool) {
    let source = KnownSource {
        source,
        brought_address,
    };
    if !contact.sources.contains(&source) {
        contact.sources.push(source);
        contact.sources.sort_by_key(|one| one.source.at);
    }
}

/// From now on none of the sources so far speaks for the address.
pub(super) fn part_sources_from_address(contact: &mut Contact) {
    for source in &mut contact.sources {
        source.brought_address = false;
    }
}

/// What `find-or-create` changes in a row that is there.
pub(super) fn bring_up_to_date(
    contact: &mut Contact,
    given: GivenPerson,
    rule: FillRule,
    new_here: bool,
) -> FoundPerson {
    fill(&mut contact.profile, given.profile, rule);
    let has_address = match given.whom {
        Known::Address(address) => {
            let known = contact.address.get_or_insert_with(|| address.clone());
            *known == address
        }
        Known::Elsewhere(person) => {
            if !contact.elsewhere.iter().any(|one| one.is_same(&person)) {
                contact.elsewhere.push(person);
            }
            false
        }
    };
    note_source(contact, given.source, has_address);
    FoundPerson {
        contact: contact.clone(),
        new_here,
    }
}

/// The tags of somebody after a change, or nothing when they would be too many.
pub(super) fn tags_after(
    known: &[String],
    add: &[String],
    take_off: &[String],
) -> Option<Vec<String>> {
    let mut tags = known.to_vec();
    for tag in add {
        if !tags.iter().any(|one| is_same_tag(one, tag)) {
            tags.push(tag.clone());
        }
    }
    tags.retain(|one| !take_off.iter().any(|tag| is_same_tag(one, tag)));
    tags.sort_by_key(|tag| tag.to_lowercase());
    let grew = tags.len() > known.len();
    (!grew || tags.len() <= MAX_TAGS).then_some(tags)
}

/// Puts everything of `goes` into `stays`, or answers false when that would be too many ids.
pub(super) fn take_in(stays: &mut Contact, mut goes: Contact) -> bool {
    let ids = 1 + goes.also.len() + stays.also.len();
    if ids > MAX_ALSO {
        return false;
    }
    stays.also.push(goes.id);
    stays.also.append(&mut goes.also);
    if stays.address.is_none() {
        stays.address = goes.address.take();
    } else if stays.address != goes.address {
        part_sources_from_address(&mut goes);
    }
    for person in goes.elsewhere {
        if !stays.elsewhere.iter().any(|one| one.is_same(&person)) {
            stays.elsewhere.push(person);
        }
    }
    fill(&mut stays.profile, goes.profile, FillRule::EmptyOnly);
    for source in goes.sources {
        note_source(stays, source.source, source.brought_address);
    }
    let every_tag = goes.tags.into_iter().filter(|tag| {
        let mut known = stays.tags.iter();
        !known.any(|one| is_same_tag(one, tag))
    });
    let more: Vec<String> = every_tag.collect();
    stays.tags.extend(more);
    stays.tags.sort_by_key(|tag| tag.to_lowercase());
    stays.example &= goes.example;
    stays.known_since = stays.known_since.min(goes.known_since);
    true
}

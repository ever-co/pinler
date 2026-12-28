// SPDX-License-Identifier: Apache-2.0
//! Parts of a page that can be left out.

use std::collections::{HashMap, HashSet};
use std::slice;

use serde::{Deserialize, Serialize};

use crate::line::{lines, shape};

/// A part of a page that can be left out. Numbers in it do not matter, so it fits at every look.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Part {
    /// A line whose words stay and whose numbers change, below another line.
    Line {
        /// The line above, or nothing at the top of the page.
        below: Option<String>,
        /// The line, with `#` for each number.
        says: String,
    },
    /// Whatever stands between two lines that stay.
    Between {
        /// The line above, or nothing at the top of the page.
        below: Option<String>,
        /// The line that follows, or nothing at the end of the page.
        above: Option<String>,
    },
}

impl Part {
    /// The lines of this part in a text, to show what would be left out.
    #[must_use]
    pub fn lines<'a>(&self, text: &'a str) -> Vec<&'a str> {
        let lines = lines(text);
        let shapes: Vec<String> = lines.iter().map(|line| shape(line)).collect();
        let mut is_in = marked(slice::from_ref(self), &shapes).into_iter();
        lines
            .into_iter()
            .filter(|_| is_in.next().unwrap_or_default())
            .collect()
    }
}

/// Which lines belong to one of the parts, in lines without their numbers. A page can have as many parts as lines, so this
/// goes through the lines once and not once for each part.
pub(crate) fn marked(parts: &[Part], shapes: &[String]) -> Vec<bool> {
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (place, shape) in shapes.iter().enumerate() {
        places.entry(shape).or_default().push(place);
    }
    let next = |from: usize, line: &str| {
        let places = places.get(line)?;
        let after = places.partition_point(|place| *place < from);
        places.get(after).copied()
    };
    let mut single: HashSet<(Option<&str>, &str)> = HashSet::new();
    // How many parts begin before a line and how many end there.
    let mut edges = vec![(0_usize, 0_usize); shapes.len() + 1];
    for part in parts {
        match part {
            Part::Line { below, says } => {
                single.insert((below.as_deref(), says));
            }
            Part::Between { below, above } => {
                let top = |line: &String| next(0, line).map(|place| place + 1);
                let from = below.as_ref().map_or(Some(0), top);
                let to = from.and_then(|from| {
                    let end = Some(shapes.len());
                    above.as_ref().map_or(end, |line| next(from, line))
                });
                if let Some((from, to)) = from.zip(to) {
                    edges[from].0 += 1;
                    edges[to].1 += 1;
                }
            }
        }
    }
    let mut open = 0;
    let lines = shapes.iter().zip(&edges).enumerate();
    lines
        .map(|(place, (shape, (begin, end)))| {
            open = open + begin - end;
            let above = place.checked_sub(1).map(|place| shapes[place].as_str());
            open > 0 || single.contains(&(above, shape.as_str()))
        })
        .collect()
}

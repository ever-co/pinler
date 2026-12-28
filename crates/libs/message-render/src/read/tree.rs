// SPDX-License-Identifier: Apache-2.0
//! Puts the pieces between a condition and its end inside each other.

use std::vec::IntoIter;

use ever_pinler_templates_api::{Condition, MAX_DEPTH};

use super::fault::{Fault, fault};
use super::token::{Place, Token, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Node {
    Words(String, Place),
    Value(Value, Place),
    When(When),
}

/// Something that shows only sometimes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct When {
    pub condition: Condition,
    pub then: Vec<Node>,
    pub otherwise: Vec<Node>,
    pub at: Place,
}

/// What ends a row of nodes.
enum Stop {
    Text,
    Elif(Condition, Place),
    Else(Place),
    End(Place),
}

pub(super) fn tree_of(tokens: Vec<(Token, Place)>) -> Result<Vec<Node>, Fault> {
    let mut making = Making(tokens.into_iter());
    let (nodes, stop) = making.nodes(1)?;
    let (sign, at) = match stop {
        Stop::Text => return Ok(nodes),
        Stop::Elif(_, at) => ("elif", at),
        Stop::Else(at) => ("else", at),
        Stop::End(at) => ("endif", at),
    };
    let sentence = format!("has {{% {sign} %}} without an if before it");
    Err(fault(at.line, sentence))
}

/// A line may have [`MAX_DEPTH`] conditions inside each other. Its block and the columns around that have one more each.
const MAX_INSIDE: usize = MAX_DEPTH + 2;

struct Making(IntoIter<(Token, Place)>);

impl Making {
    /// The nodes up to the next sign that ends them. A condition among them stands this deep.
    fn nodes(&mut self, depth: usize) -> Result<(Vec<Node>, Stop), Fault> {
        let mut nodes = Vec::new();
        while let Some((token, at)) = self.0.next() {
            let node = match token {
                Token::Words(words) => Node::Words(words, at),
                Token::Value(value) => Node::Value(value, at),
                Token::If(condition) => Node::When(self.when(condition, at, depth)?),
                Token::Elif(condition) => return Ok((nodes, Stop::Elif(condition, at))),
                Token::Else => return Ok((nodes, Stop::Else(at))),
                Token::End => return Ok((nodes, Stop::End(at))),
            };
            nodes.push(node);
        }
        Ok((nodes, Stop::Text))
    }

    fn when(&mut self, condition: Condition, at: Place, depth: usize) -> Result<When, Fault> {
        if depth > MAX_INSIDE {
            let sentence = format!("must have at most {MAX_DEPTH} conditions inside each other");
            return Err(fault(at.line, sentence));
        }
        let (then, stop) = self.nodes(depth + 1)?;
        let otherwise = match stop {
            Stop::End(_) => Vec::new(),
            Stop::Elif(next, at) => vec![Node::When(self.when(next, at, depth + 1)?)],
            Stop::Else(_) => {
                let (otherwise, stop) = self.nodes(depth + 1)?;
                if !matches!(stop, Stop::End(_)) {
                    return Err(unclosed(at));
                }
                otherwise
            }
            Stop::Text => return Err(unclosed(at)),
        };
        Ok(When {
            condition,
            then,
            otherwise,
            at,
        })
    }
}

fn unclosed(at: Place) -> Fault {
    let sentence = "opens a condition that does not end with {% endif %}";
    fault(at.line, sentence)
}

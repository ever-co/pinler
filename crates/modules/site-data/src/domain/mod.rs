// SPDX-License-Identifier: Apache-2.0
//! The rules of the module as plain functions: which days an import reads, which pages it keeps, which channel a visit
//! came from, which queries name the brand, how search figures are summed and compared, why a query moved, what to do
//! next, and when a fall of clicks is told.

pub(crate) mod brand;
pub(crate) mod channels;
pub(crate) mod days;
pub(crate) mod falls;
pub(crate) mod figures;
pub(crate) mod movers;
pub(crate) mod opportunities;
pub(crate) mod pages;
pub(crate) mod quota;
pub(crate) mod visits;

pub(crate) use ever_pinler_visit_channels as engines;

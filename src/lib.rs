//! marstable: a framework-agnostic server-side data table engine in Rust.
//!
//! Three modules, independent by design:
//!
//! - [`core`]: table definitions, request parsing (simple and native
//!   DataTables form format), in-memory processing. No SQL, no HTML, no JSON.
//! - [`sql`]: SQL fragment building with bind parameters, per-dialect
//!   placeholders, allowlisted projection. Execution stays with the caller's
//!   driver.
//! - [`json`]: DataTables-compatible JSON responses for AJAX frontends
//!   (array and object row formats).
//! - [`render`]: optional semantic HTML renderer. Skip it entirely if your
//!   frontend consumes JSON.
//!
//! Security model: table and column identifiers always come from the
//! [`core::Table`] allowlist; user input only ever travels as bind values or
//! escaped text.

pub mod core;
pub mod json;
pub mod render;
pub mod sql;

pub use core::{apply_in_memory, parse_datatables_form, Column, Direction, Order, Request, Table};
pub use json::{build as build_json_response, DataTablesResponse};
pub use render::{escape_html, render, RenderOptions, TableState};
pub use sql::{build_query, build_select, Dialect, Query, UnknownColumn};

# marstable

[![GitHub Pages](https://img.shields.io/badge/docs-muamars.github.io%2Fmarstable-2ea44f)](https://muamars.github.io/marstable/)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

Framework-agnostic server-side data table engine written in Rust.

marstable handles sorting, searching, filtering, and pagination on the
server, then hands the result to your application. It is not tied to any
framework, database driver, or frontend library: Rust runs the query
engine, and everything else stays yours.

## Why marstable?

The problem marstable solves shows up the moment a data table outgrows the
browser:

- **Client-side tables stop scaling.** A front-end table library sends every
  row to the browser, then sorts and filters there. With tens of thousands
  of records, that means heavy payloads, slow first paint, and sorting logic
  that cannot use a database index.
- **Moving the work to the server creates a second problem.** Server-side
  processing needs parsing of table requests, safe WHERE/ORDER BY
  construction, pagination, and response shaping — hand-written per
  endpoint, per project. This is exactly where SQL injection bugs come from:
  a sort column pasted into a query string, a filter interpolated instead of
  bound.
- **Every framework rewrites the same glue.** An Axum app, a Laravel
  controller, and an ASP.NET service all end up re-implementing the same
  request parsing and query assembly, badly, once each.

marstable fills that gap. It is the missing server half of a data table: one
library that turns "a table request" into "safe SQL, a JSON response, or
rendered HTML", so the application stays responsible for execution and
authorization, and nothing else.

| | Client-side tables | Server-side, hand-written | marstable |
|---|---|---|---|
| Sort/search/pagination logic | In the browser | Hand-written per endpoint | One library |
| Data sent to the browser | Whole dataset | Current page | Current page |
| Injection-safe by construction | N/A | Your responsibility | Allowlist + bind parameters |
| Works with any backend | Yes | Yes | Yes |

## Outputs

1. **SQL builder** (`marstable::sql`) — WHERE / ORDER BY / LIMIT OFFSET
   fragments with ordered bind parameters, in the placeholder style of your
   database (`?` for MySQL, MariaDB, SQLite; `$1, $2, ...` for PostgreSQL).
2. **DataTables JSON response** (`DataTablesResponse`) — the classic
   `draw`, `recordsTotal`, `recordsFiltered`, `data` structure, so marstable
   can replace a jQuery DataTables backend or feed a modern frontend.
3. **HTML renderer** (`marstable::render`, optional) — semantic, accessible
   table markup. Skip it entirely if you only need JSON.

The application stays responsible for executing queries, authentication,
and authorization. marstable handles the data table logic.

## Install

```bash
cargo add marstable
```

## Architecture

```
HTTP Request
     |
Request Parser (core)
     |
Query Engine (core / sql)
     |                  \
SQL Builder         HTML Renderer (optional)
     |                  |
Database Driver    HTML Output
     |
Database
     |
Rows -> JSON (DataTablesResponse) and/or HTML
```

Modules are independent: use `core` + `sql` without `render`, or `core`
alone with `apply_in_memory` for data already in memory.

## Quick start

### 1. Define a table

The definition is an allowlist: requests can never introduce identifiers
that are not listed here.

```rust
use marstable::{Column, Table};

let table = Table::new(
    "Pengguna",
    vec![
        Column::new("nama", "Nama", "Nama"),
        Column::new("email", "Email", "Email"),
        Column::new("aksi", "Aksi", "").not_searchable().not_sortable(),
    ],
)
.quoted('"'); // PostgreSQL; '`' for MySQL/MariaDB; omit for plain
```

### 2. Parse the request

```rust
use marstable::Request;

// Axum: Request::parse_query(req.uri().query().unwrap_or(""))
let req = Request::parse_query(
    "draw=1&searudi&order_column=email&order_dir=desc&start=0&length=10",
);
```

Unknown or malformed parameters are ignored, never executed.

### 3. Build SQL

```rust
use marstable::{build_query, build_select, Dialect};

let query = build_query(&table, &req, Dialect::DollarNumber);
let sql = build_select(&table, &query, &["nama", "email"])?;
// SELECT "Nama", "Email" FROM "Pengguna"
// WHERE ("Nama" LIKE $1 OR "Email" LIKE $2)
// ORDER BY "Email" DESC LIMIT $3 OFFSET $4
// query.params = ["%budi%", "%budi%", "10", "0"]
```

The projection is allowlisted too: names are resolved through the table
definition and quoted, and `build_select` returns an error for any unknown
column instead of interpolating it.

### 4. Execute with any driver

sqlx, rusqlite, postgres, mysql_native, or your own adapter. The host
application runs the total count, the filtered count, and the data query,
then builds rows.

### 5. Respond

Two JSON shapes, both DataTables-compatible.

Object format, keyed by logical column names, for `columns: { data: 'nama' }`:

```rust
use marstable::build_json_response;

// {"draw":1,"recordsTotal":...,"recordsFiltered":...,
//  "data":[{"nama":"Budi","email":"budi@mail.com","aksi":"..."}]}
let json = build_json_response(&table, &req, total, filtered, &rows);
```

Array format, via `DataTablesResponse::to_json()`:

```rust
use marstable::DataTablesResponse;

let response = DataTablesResponse::new(req.draw, total, filtered, rows);
// {"draw":1,"recordsTotal":...,"recordsFiltered":...,"data":[["Budi","budi@mail.com","..."]]}
```

### Accepting native DataTables POST bodies

jQuery DataTables with `serverSide: true` and `type: 'POST'` sends
`draw`, `search[value]`, and `order[0][column]` as a column index resolved
through `columns[i][data]`. Parse that form body with:

```rust
use marstable::parse_datatables_form;

let req = parse_datatables_form(&form_body, &table);
```

The same `Table` allowlist guards both formats; unknown indices and
parameters are ignored.

### In-memory data

For data already in memory (same cell order as the table definition):

```rust
use marstable::apply_in_memory;

let page = apply_in_memory(&table, &req, &all_rows);
```

### Render HTML (optional)

```rust
use marstable::{render, RenderOptions, TableState};

let html = render(
    &table, &req, total, filtered, &rows,
    &TableState::Ready, // or Empty / NoMatch / Loading / Error
    &RenderOptions::new("/pengguna"),
);
```

The renderer produces semantic markup only: no inline styles, no frontend
dependency. Styling hooks are `marstable-*` classes, `data-state`,
`data-disabled`, and `aria-sort`; style them with plain CSS, Tailwind, or
your own design system. Sorting and pagination are real links and search is
a GET form, so the table works without JavaScript (progressive
enhancement); fetch, HTMX, or any JS framework can reuse the same query
string contract for dynamic updates.

## Wire format

Query string: `draw`, `search`, `order_column`, `order_dir` (`asc`/`desc`),
`start`, `length`. JSON response: `draw`, `recordsTotal`, `recordsFiltered`,
`data` (rows of string cells).

## Security

- Identifiers (table, sort column, projection) always come from the `Table`
  allowlist; unknown names are dropped or rejected, never interpolated.
- Values travel only as bind parameters.
- HTML cells are always escaped; marstable does not accept or render HTML
  from data.
- Still yours: authentication, authorization, row-level access, tenant
  isolation, rate limiting.

## Database compatibility

| Database | Identifier quoting | Placeholder |
|---|---|---|
| PostgreSQL | `"` (`Table::quoted('"')`) | `$1, $2, ...` |
| MySQL / MariaDB | `` ` `` (`Table::quoted('`')`) | `?` |
| SQLite | `"` | `?` |

## Roadmap

Done:

- Core: table/column definitions, request parsing (simple + native
  DataTables form), global search, sorting, pagination, bind parameters,
  SQL dialects (`?` and `$n`), allowlisted projection, in-memory engine.
- JSON: DataTables-compatible responses (array and object formats), draw
  counter, serialization without dependencies.
- Renderer: sortable headers, pagination, search form, empty/no-match/
  loading/error states, accessible markup.
- Unit tests (29).

Next:

- Core: multiple search operators, per-column filtering, multi-column
  sorting, typed bind parameters, query validation.
- Renderer: customizable templates, pagination options, column visibility,
  responsive helpers, custom cell render hooks.
- Integrations: Axum and Actix examples, sqlx and SQLite examples, PHP FFI,
  Python bindings, HTTP service mode, C ABI.
- DX: integration tests, benchmarks, CI, crates.io release.

## License

MIT OR Apache-2.0

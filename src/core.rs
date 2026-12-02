//! Core engine: request model, table definitions, in-memory processing.
//!
//! This module has no SQL and no HTML: it only knows what a table looks
//! like, what a client asked for, and how to slice in-memory rows. SQL
//! generation lives in [`crate::sql`], rendering in [`crate::render`].

/// Sort direction, kept as an enum so raw request text never reaches SQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Asc,
    Desc,
}

impl Direction {
    pub fn as_sql(self) -> &'static str {
        match self {
            Direction::Asc => "ASC",
            Direction::Desc => "DESC",
        }
    }
}

/// One table column: how the request names it, how SQL references it, and
/// what the header shows.
#[derive(Debug, Clone)]
pub struct Column {
    /// Key used by clients in the request (stable identifier).
    pub name: String,
    /// SQL identifier, quoted exactly as written into the query.
    pub sql: String,
    /// Human label for the rendered header.
    pub label: String,
    pub searchable: bool,
    pub sortable: bool,
}

impl Column {
    pub fn new(name: &str, sql: &str, label: &str) -> Self {
        Column {
            name: name.to_string(),
            sql: sql.to_string(),
            label: label.to_string(),
            searchable: true,
            sortable: true,
        }
    }

    pub fn not_searchable(mut self) -> Self {
        self.searchable = false;
        self
    }

    pub fn not_sortable(mut self) -> Self {
        self.sortable = false;
        self
    }
}

/// Column definition set plus the SQL identifier quoting style per dialect.
#[derive(Debug, Clone)]
pub struct Table {
    /// Logical table name, used in error messages and the HTML caption.
    pub name: String,
    pub columns: Vec<Column>,
    /// How identifiers are quoted: None (plain), `"x"`, or backticks.
    pub quote_char: Option<char>,
}

impl Table {
    pub fn new(name: &str, columns: Vec<Column>) -> Self {
        Table {
            name: name.to_string(),
            columns,
            quote_char: None,
        }
    }

    /// Quote identifiers, e.g. for PostgreSQL (`"`), MySQL (`` ` ``), or plain.
    pub fn quoted(mut self, quote_char: char) -> Self {
        self.quote_char = Some(quote_char);
        self
    }

    pub(crate) fn quote(&self, sql: &str) -> String {
        match self.quote_char {
            Some(q) => {
                let escaped = sql.replace(q, &format!("{q}{q}"));
                format!("{q}{escaped}{q}")
            }
            None => sql.to_string(),
        }
    }

    pub(crate) fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name == name)
    }
}

/// A parsed client request, matching the DataTables wire format loosely:
/// draw, search, order[0].column, order[0].dir, start, length.
#[derive(Debug, Clone)]
pub struct Request {
    /// Echo counter so clients can match responses to requests.
    pub draw: u64,
    /// Global search text.
    pub search: String,
    /// Primary sort: request column name plus direction.
    pub order: Option<Order>,
    pub start: u64,
    pub length: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub column: String,
    pub direction: Direction,
}

impl Request {
    /// Defaults for a request without explicit controls.
    pub fn new() -> Self {
        Request {
            draw: 0,
            search: String::new(),
            order: None,
            start: 0,
            length: 10,
        }
    }

    /// Parse from a URL query string (`a=1&b=2`, already percent-encoded).
    /// Unknown or malformed entries are ignored, not errors: a table keeps
    /// working with a bad client.
    pub fn parse_query(query: &str) -> Self {
        let mut req = Request::new();
        let mut order_column: Option<String> = None;
        let mut order_dir = Direction::Asc;

        for pair in query.split('&') {
            let Some((raw_key, raw_value)) = pair.split_once('=') else {
                continue;
            };
            let key = percent_decode(raw_key);
            let value = percent_decode(raw_value);
            match key.as_str() {
                "draw" => req.draw = value.parse().unwrap_or(req.draw),
                "search" => req.search = value,
                "order_column" => order_column = Some(value),
                "order_dir" => {
                    order_dir = if value.eq_ignore_ascii_case("desc") {
                        Direction::Desc
                    } else {
                        Direction::Asc
                    };
                }
                "start" => req.start = value.parse().unwrap_or(req.start),
                "length" => req.length = value.parse().unwrap_or(req.length),
                _ => {}
            }
        }

        if let Some(column) = order_column {
            req.order = Some(Order {
                column,
                direction: order_dir,
            });
        }
        req
    }
}

/// Parse a jQuery DataTables native form body (`type: 'POST'` with
/// `serverSide: true`): `draw`, `search[value]`, `order[0][column]` as a
/// column *index* resolved through `columns[i][data]`/`columns[i][name]`,
/// `order[0][dir]`, `start`, `length`. Unknown entries are ignored.
/// Falls back to the simple wire format (`search`, `order_column`) when the
/// native keys are absent.
pub fn parse_datatables_form(query: &str, _table: &Table) -> Request {
    let mut req = Request::new();
    let mut column_names: Vec<Option<String>> = Vec::new();
    let mut order_index: Option<usize> = None;
    let mut order_dir = Direction::Asc;

    for pair in query.split('&') {
        let Some((raw_key, raw_value)) = pair.split_once('=') else {
            continue;
        };
        let key = percent_decode(raw_key);
        let value = percent_decode(raw_value);
        match key.as_str() {
            "draw" => req.draw = value.parse().unwrap_or(req.draw),
            "search" | "search[value]" => req.search = value,
            "start" => req.start = value.parse().unwrap_or(req.start),
            "length" => req.length = value.parse().unwrap_or(req.length),
            "order_column" => {
                req.order = Some(Order { column: value, direction: order_dir });
            }
            "order_dir" | "order[0][dir]" => {
                order_dir = if value.eq_ignore_ascii_case("desc") {
                    Direction::Desc
                } else {
                    Direction::Asc
                };
            }
            "order[0][column]" => {
                order_index = value.parse().ok();
            }
            k if k.starts_with("columns[") && k.contains("][data]")
                || k.starts_with("columns[") && k.contains("][name]") =>
            {
                let index: usize = k
                    .trim_start_matches("columns[")
                    .split(']')
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(usize::MAX);
                if index != usize::MAX {
                    if column_names.len() <= index {
                        column_names.resize(index + 1, None);
                    }
                    column_names[index] = Some(value);
                }
            }
            _ => {}
        }
    }

    if let Some(index) = order_index {
        if let Some(Some(name)) = column_names.get(index) {
            req.order = Some(Order {
                column: name.clone(),
                direction: order_dir,
            });
        }
    } else if let Some(existing) = req.order.take() {
        // order_column form: direction was set before the order_column key
        // only if order_dir came first; re-apply the parsed direction.
        req.order = Some(Order {
            direction: order_dir,
            ..existing
        });
    }
    req
}

impl Default for Request {
    fn default() -> Self {
        Request::new()
    }
}

/// In-memory engine: filter, sort, and paginate rows the same way the SQL
/// builder would. Rows are plain text cells in `Table` column order, so the
/// same [`Table`] definition drives both paths.
///
/// Matching is case-insensitive substring on searchable columns, mirroring
/// the `LIKE ?` behavior of the SQL builder.
pub fn apply_in_memory(table: &Table, req: &Request, rows: &[Vec<String>]) -> Vec<Vec<String>> {
    let search = req.search.to_lowercase();

    let mut matched: Vec<&Vec<String>> = rows
        .iter()
        .filter(|row| {
            if search.is_empty() {
                true
            } else {
                table.columns.iter().enumerate().any(|(i, col)| {
                    col.searchable
                        && row
                            .get(i)
                            .map(|cell| cell.to_lowercase().contains(&search))
                            .unwrap_or(false)
                })
            }
        })
        .collect();

    // Sort happens after filtering, on the allowlisted column only.
    if let Some(order) = &req.order {
        if let Some(col) = table.column(&order.column) {
            if col.sortable {
                let Some(index) = table.columns.iter().position(|c| c.name == col.name) else {
                    unreachable!("column found by name must have a position")
                };
                matched.sort_by(|a, b| {
                    let key = |row: &Vec<String>| {
                        row.get(index).cloned().unwrap_or_default()
                    };
                    let (ka, kb) = (key(a), key(b));
                    let cmp = ka.to_lowercase().cmp(&kb.to_lowercase());
                    match order.direction {
                        Direction::Asc => cmp,
                        Direction::Desc => cmp.reverse(),
                    }
                });
            }
        }
    }

    let start = (req.start as usize).min(matched.len());
    let end = (start + req.length as usize).min(matched.len());
    matched[start..end].iter().map(|r| (*r).clone()).collect()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = &input[i + 1..i + 3];
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table::new(
            "Pengguna",
            vec![
                Column::new("nama", "Nama", "Nama"),
                Column::new("email", "Email", "Email"),
                Column::new("aksi", "Aksi", "").not_searchable().not_sortable(),
            ],
        )
    }

    #[test]
    fn parse_reads_fields_and_ignores_unknown() {
        let req = Request::parse_query("draw=3&search=budi&order_column=email&order_dir=desc&start=20&length=15&x=1");
        assert_eq!(req.draw, 3);
        assert_eq!(req.search, "budi");
        assert_eq!(req.order.as_ref().unwrap().column, "email");
        assert_eq!(req.order.as_ref().unwrap().direction, Direction::Desc);
        assert_eq!(req.start, 20);
        assert_eq!(req.length, 15);
    }

    #[test]
    fn parse_decodes_percent_and_plus() {
        let req = Request::parse_query("search=jakarta+selatan%21");
        assert_eq!(req.search, "jakarta selatan!");
    }

    #[test]
    fn parse_survives_garbage() {
        let req = Request::parse_query("draw=abc&start=xyz&length=&order_dir=sideways");
        assert_eq!(req.draw, 0);
        assert_eq!(req.start, 0);
        assert_eq!(req.order, None);
    }

    #[test]
    fn in_memory_filters_sorts_and_paginates() {
        let t = table();
        let rows = vec![
            vec!["Budi".into(), "budi@mail.com".into(), "-".into()],
            vec!["Ani".into(), "ani@mail.com".into(), "-".into()],
            vec!["Budi Santoso".into(), "bs@mail.com".into(), "-".into()],
            vec!["Citra".into(), "citra@mail.com".into(), "-".into()],
        ];

        let mut req = Request::new();
        req.search = "BUDI".into();
        req.order = Some(Order { column: "nama".into(), direction: Direction::Asc });
        req.length = 1;
        req.start = 1;

        let page = apply_in_memory(&t, &req, &rows);
        // Two matches sorted asc: "Budi", "Budi Santoso"; page 2 = the second.
        assert_eq!(page, vec![vec!["Budi Santoso".to_string(), "bs@mail.com".to_string(), "-".to_string()]]);

        req.start = 5;
        assert!(apply_in_memory(&t, &req, &rows).is_empty());
    }

    #[test]
    fn in_memory_search_hits_searchable_columns_only() {
        let t = table();
        let mut req = Request::new();
        // "email" is searchable: a hit there matches.
        req.search = "mail.com".into();
        assert_eq!(
            apply_in_memory(&t, &req, &[vec!["Budi".into(), "b@mail.com".into(), "-".into()]]).len(),
            1
        );
        // "aksi" is not searchable: a hit only there does not match.
        req.search = "hapus".into();
        assert!(apply_in_memory(&t, &req, &[vec!["Budi".into(), "b@mail.com".into(), "hapus".into()]]).is_empty());
    }

    #[test]
    fn parse_datatables_native_form_maps_order_index_via_columns() {
        let t = table();
        let body = "draw=2&search[value]=budi&order[0][column]=1&order[0][dir]=desc&start=5&length=20&columns[0][data]=nama&columns[1][data]=email&columns[2][data]=aksi";
        let req = parse_datatables_form(body, &t);
        assert_eq!(req.draw, 2);
        assert_eq!(req.search, "budi");
        let order = req.order.as_ref().unwrap();
        assert_eq!(order.column, "email"); // index 1 -> columns[1][data]
        assert_eq!(order.direction, Direction::Desc);
        assert_eq!(req.start, 5);
        assert_eq!(req.length, 20);
    }

    #[test]
    fn parse_datatables_native_form_ignores_unknown_order_index() {
        let t = table();
        let req = parse_datatables_form("order[0][column]=9&order[0][dir]=asc&columns[0][data]=nama", &t);
        assert_eq!(req.order, None);
    }

    #[test]
    fn parse_datatables_native_form_falls_back_to_simple_keys() {
        let t = table();
        let req = parse_datatables_form("draw=1&search=x&order_column=email&order_dir=desc", &t);
        assert_eq!(req.search, "x");
        assert_eq!(req.order.as_ref().unwrap().column, "email");
        assert_eq!(req.order.as_ref().unwrap().direction, Direction::Desc);
    }

    #[test]
    fn quoted_identifiers_escape_the_quote_char() {
        let t = Table::new("Order", vec![Column::new("tanggal", "Tang`gal", "Tanggal")]).quoted('`');
        assert_eq!(t.quote("Tang`gal"), "`Tang``gal`");
    }
}

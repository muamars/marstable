//! SQL builder: turns a parsed request into SQL fragments plus ordered bind
//! parameters, for the caller's driver to execute.
//!
//! Safety model: every identifier (table and column) comes from the
//! [`Table`] definition, never from the request. Projection columns are also
//! resolved through the allowlist, and [`build_select`] fails instead of
//! emitting an unknown name. User input only appears as bind values.

use crate::core::{Request, Table};

/// Parameter placeholder style per database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// MySQL, MariaDB, SQLite: `?` in order.
    QuestionMark,
    /// PostgreSQL: `$1`, `$2`, ... numbered by appearance.
    DollarNumber,
}

impl Dialect {
    fn placeholder(self, index: usize) -> String {
        match self {
            Dialect::QuestionMark => "?".to_string(),
            Dialect::DollarNumber => format!("${index}"),
        }
    }
}

impl Default for Dialect {
    fn default() -> Self {
        Dialect::QuestionMark
    }
}

/// SQL fragments plus bind values, ready for the caller's driver.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    /// Empty or `WHERE (col LIKE $1 OR col LIKE $2 ...)`.
    pub where_sql: String,
    /// Empty or `ORDER BY col ASC`.
    pub order_sql: String,
    /// Always present: `LIMIT $n OFFSET $m` (or `?` placeholders).
    pub limit_sql: String,
    /// Bind values in the order the placeholders appear.
    pub params: Vec<String>,
    pub offset: u64,
    pub limit: u64,
}

/// Build the query for `table` from `req`. Panics never: an unknown sort
/// column falls back to no sort, a bad page falls back to page 0.
pub fn build_query(table: &Table, req: &Request, dialect: Dialect) -> Query {
    let mut params = Vec::new();
    let mut placeholder_index = 1usize;

    // Search: one LIKE placeholder per searchable column, values bound.
    let mut where_sql = String::new();
    let searchable: Vec<&crate::core::Column> = table
        .columns
        .iter()
        .filter(|c| c.searchable)
        .collect();
    if !req.search.is_empty() && !searchable.is_empty() {
        let clauses: Vec<String> = searchable
            .iter()
            .map(|c| {
                let p = dialect.placeholder(placeholder_index);
                placeholder_index += 1;
                format!("{} LIKE {}", table.quote(&c.sql), p)
            })
            .collect();
        where_sql = format!("WHERE ({})", clauses.join(" OR "));
        for _ in &searchable {
            params.push(format!("%{}%", req.search));
        }
    }

    // Sort: allowlist lookup; the direction comes from the enum.
    let mut order_sql = String::new();
    if let Some(order) = &req.order {
        if let Some(col) = table.column(&order.column) {
            if col.sortable {
                order_sql = format!(
                    "ORDER BY {} {}",
                    table.quote(&col.sql),
                    order.direction.as_sql()
                );
            }
        }
    }

    let limit = req.length;
    let offset = req.start;
    let limit_ph = dialect.placeholder(placeholder_index);
    placeholder_index += 1;
    let offset_ph = dialect.placeholder(placeholder_index);
    params.push(limit.to_string());
    params.push(offset.to_string());
    let limit_sql = format!("LIMIT {limit_ph} OFFSET {offset_ph}");

    Query {
        where_sql,
        order_sql,
        limit_sql,
        params,
        offset,
        limit,
    }
}

/// Error for a projection name that is not in the table definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownColumn(pub String);

impl std::fmt::Display for UnknownColumn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "projection column {:?} is not defined in the table", self.0)
    }
}

impl std::error::Error for UnknownColumn {}

/// Full SELECT statement. Projection names are logical column names resolved
/// through the table allowlist and quoted; any unknown name is an error, so
/// a caller cannot accidentally interpolate arbitrary SQL identifiers.
pub fn build_select(
    table: &Table,
    query: &Query,
    projection: &[&str],
) -> Result<String, UnknownColumn> {
    if projection.is_empty() {
        return Err(UnknownColumn(String::new()));
    }
    let mut columns_sql = String::new();
    for (i, name) in projection.iter().enumerate() {
        let Some(col) = table.column(name) else {
            return Err(UnknownColumn((*name).to_string()));
        };
        if i > 0 {
            columns_sql.push_str(", ");
        }
        columns_sql.push_str(&table.quote(&col.sql));
    }

    let mut sql = format!("SELECT {columns_sql} FROM {}", table.quote(&table.name));
    if !query.where_sql.is_empty() {
        sql.push(' ');
        sql.push_str(&query.where_sql);
    }
    if !query.order_sql.is_empty() {
        sql.push(' ');
        sql.push_str(&query.order_sql);
    }
    sql.push(' ');
    sql.push_str(&query.limit_sql);
    Ok(sql)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Column, Direction, Order};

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
    fn question_mark_binds_search_and_pagination() {
        let t = table();
        let mut req = Request::new();
        req.search = "budi".into();
        req.order = Some(Order { column: "email".into(), direction: Direction::Desc });
        req.start = 30;
        req.length = 10;

        let q = build_query(&t, &req, Dialect::QuestionMark);
        assert_eq!(q.where_sql, "WHERE (Nama LIKE ? OR Email LIKE ?)");
        assert_eq!(q.order_sql, "ORDER BY Email DESC");
        assert_eq!(q.limit_sql, "LIMIT ? OFFSET ?");
        assert_eq!(
            q.params,
            vec!["%budi%".to_string(), "%budi%".to_string(), "10".to_string(), "30".to_string()]
        );
        let sql = build_select(&t, &q, &["nama", "email"]).unwrap();
        assert_eq!(
            sql,
            "SELECT Nama, Email FROM Pengguna WHERE (Nama LIKE ? OR Email LIKE ?) ORDER BY Email DESC LIMIT ? OFFSET ?"
        );
    }

    #[test]
    fn dollar_number_places_sequential_placeholders() {
        let t = table().quoted('"');
        let mut req = Request::new();
        req.search = "ja".into();
        req.start = 20;
        req.length = 15;

        let q = build_query(&t, &req, Dialect::DollarNumber);
        assert_eq!(
            q.where_sql,
            "WHERE (\"Nama\" LIKE $1 OR \"Email\" LIKE $2)"
        );
        assert_eq!(q.limit_sql, "LIMIT $3 OFFSET $4");
        assert_eq!(
            build_select(&t, &q, &["nama"]).unwrap(),
            "SELECT \"Nama\" FROM \"Pengguna\" WHERE (\"Nama\" LIKE $1 OR \"Email\" LIKE $2) LIMIT $3 OFFSET $4"
        );
    }

    #[test]
    fn unknown_or_non_sortable_column_is_dropped() {
        let t = table();
        let mut req = Request::new();
        req.order = Some(Order { column: "password_hash".into(), direction: Direction::Asc });
        assert_eq!(build_query(&t, &req, Dialect::QuestionMark).order_sql, "");

        req.order = Some(Order { column: "aksi".into(), direction: Direction::Asc });
        assert_eq!(build_query(&t, &req, Dialect::QuestionMark).order_sql, "");
    }

    #[test]
    fn empty_search_has_no_where() {
        let t = table();
        let q = build_query(&t, &Request::new(), Dialect::QuestionMark);
        assert_eq!(q.where_sql, "");
        assert_eq!(q.params, vec!["10".to_string(), "0".to_string()]);
    }

    #[test]
    fn projection_is_allowlisted() {
        let t = table();
        let q = build_query(&t, &Request::new(), Dialect::QuestionMark);

        assert_eq!(build_select(&t, &q, &["nama", "email"]).unwrap(), "SELECT Nama, Email FROM Pengguna LIMIT ? OFFSET ?");
        assert!(build_select(&t, &q, &[]).is_err());
        let err = build_select(&t, &q, &["nama", "password_hash"]).unwrap_err();
        assert_eq!(err, UnknownColumn("password_hash".to_string()));
    }

}

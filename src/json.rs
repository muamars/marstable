//! JSON engine: DataTables-compatible responses for AJAX frontends.
//!
//! Independent of the SQL builder and the HTML renderer. [`build`] produces
//! the object format jQuery DataTables expects (`columns: { data: 'nama' }`),
//! keyed by the logical column names in the [`Table`] definition.

use crate::core::{Request, Table};

fn json_escape_into(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Response in the jQuery DataTables wire format.
///
/// `data` rows are plain text cells in `Table` column order; serialize with
/// [`DataTablesResponse::to_json`] for the array format, or [`build`] for the
/// object format keyed by column name.
#[derive(Debug, Clone)]
pub struct DataTablesResponse {
    pub draw: u64,
    pub records_total: u64,
    pub records_filtered: u64,
    pub data: Vec<Vec<String>>,
}

impl DataTablesResponse {
    pub fn new(draw: u64, records_total: u64, records_filtered: u64, data: Vec<Vec<String>>) -> Self {
        DataTablesResponse {
            draw,
            records_total,
            records_filtered,
            data,
        }
    }

    /// Array format: `"data": [["Budi", "budi@mail.com"], ...]`.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        write_envelope(&mut out, self.draw, self.records_total, self.records_filtered);
        if self.data.is_empty() {
            out.push_str("\"data\":[]}");
            return out;
        }
        out.push_str("\"data\":[");
        for (ri, row) in self.data.iter().enumerate() {
            if ri > 0 {
                out.push(',');
            }
            out.push('[');
            for (ci, cell) in row.iter().enumerate() {
                if ci > 0 {
                    out.push(',');
                }
                json_escape_into(&mut out, cell);
            }
            out.push(']');
        }
        out.push_str("]}");
        out
    }
}

fn write_envelope(out: &mut String, draw: u64, total: u64, filtered: u64) {
    out.push_str("{\"draw\":");
    out.push_str(&draw.to_string());
    out.push_str(",\"recordsTotal\":");
    out.push_str(&total.to_string());
    out.push_str(",\"recordsFiltered\":");
    out.push_str(&filtered.to_string());
    out.push(',');
}

/// Object-format DataTables response: each row becomes
/// `{"nama": "...", "email": "..."}` keyed by the table's logical column
/// names, so `columns: { data: 'nama' }` resolves directly. Row cells are
/// matched to columns by position; missing cells serialize as `""`.
pub fn build(
    table: &Table,
    request: &Request,
    total: u64,
    filtered: u64,
    rows: &[Vec<String>],
) -> String {
    let mut out = String::new();
    write_envelope(&mut out, request.draw, total, filtered);
    if rows.is_empty() {
        out.push_str("\"data\":[]}");
        return out;
    }
    out.push_str("\"data\":[");
    for (ri, row) in rows.iter().enumerate() {
        if ri > 0 {
            out.push(',');
        }
        out.push('{');
        for (ci, col) in table.columns.iter().enumerate() {
            if ci > 0 {
                out.push(',');
            }
            json_escape_into(&mut out, &col.name);
            out.push(':');
            json_escape_into(&mut out, row.get(ci).map(String::as_str).unwrap_or(""));
        }
        out.push('}');
    }
    out.push_str("]}");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Column, Request, Table};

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
    fn array_format_matches_datatables_wire() {
        let res = DataTablesResponse::new(3, 57, 2, vec![
            vec!["Budi".into(), "budi@mail.com".into()],
            vec!["Ani \"A\"".into(), "ani@mail.com".into()],
        ]);
        assert_eq!(
            res.to_json(),
            "{\"draw\":3,\"recordsTotal\":57,\"recordsFiltered\":2,\"data\":[[\"Budi\",\"budi@mail.com\"],[\"Ani \\\"A\\\"\",\"ani@mail.com\"]]}"
        );
    }

    #[test]
    fn array_format_escapes_control_characters() {
        let res = DataTablesResponse::new(0, 1, 1, vec![vec!["baris\nsatu\tA\\".into()]]);
        assert!(res.to_json().contains("baris\\nsatu\\tA\\\\"));
    }

    #[test]
    fn object_format_keys_rows_by_column_name() {
        let t = table();
        let mut req = Request::new();
        req.draw = 1;
        let rows = vec![vec!["Budi".into(), "budi@mail.com".into(), "-".into()]];
        assert_eq!(
            build(&t, &req, 1000, 25, &rows),
            "{\"draw\":1,\"recordsTotal\":1000,\"recordsFiltered\":25,\"data\":[{\"nama\":\"Budi\",\"email\":\"budi@mail.com\",\"aksi\":\"-\"}]}"
        );
    }

    #[test]
    fn object_format_handles_short_rows_and_escapes() {
        let t = table();
        let req = Request::new();
        let rows = vec![vec!["Ani \"A\"\n".into()]];
        assert_eq!(
            build(&t, &req, 1, 1, &rows),
            "{\"draw\":0,\"recordsTotal\":1,\"recordsFiltered\":1,\"data\":[{\"nama\":\"Ani \\\"A\\\"\\n\",\"email\":\"\",\"aksi\":\"\"}]}"
        );
    }

    #[test]
    fn empty_data_serializes_as_empty_array() {
        let t = table();
        let res = DataTablesResponse::new(1, 0, 0, vec![]);
        assert!(res.to_json().ends_with("\"data\":[]}"));
        assert!(build(&t, &Request::new(), 0, 0, &[]).ends_with("\"data\":[]}"));
    }
}

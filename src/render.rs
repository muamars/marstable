//! HTML renderer: turns a [`Response`] plus request into a DataTables-style
//! table. All cell text is escaped; the caller passes plain text.
//!
//! The markup carries state through data attributes and `aria-sort` /
//! `aria-disabled` instead of inline styles, so the host app styles it with
//! Tailwind or its own stylesheet. Interactive controls (sort buttons, pager
//! links, search input) are emitted with real `data-*` hooks; wiring them is
//! the host page's job, since this library does not know its URLs.

use crate::core::{Direction, Request, Table};
use std::fmt::Write as _;

/// Escape text for HTML body content and attribute values (quotes included).
pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Render options: base URL for sort/pager links and a caption.
#[derive(Debug, Clone)]
pub struct RenderOptions {
    /// Request path used for sort and pager URLs, e.g. "/users".
    pub base_url: String,
    /// Extra query parameters kept across page changes (filters, auth tokens),
    /// raw `key=value` pairs already encoded.
    pub extra_query: Vec<String>,
    pub caption: Option<String>,
    /// Emit sort headers and pager as plain indicators instead of links.
    /// For static contexts (pre-rendered pages, email, PDF) where those
    /// controls cannot act; keeps the markup free of dead links.
    pub static_links: bool,
}

impl RenderOptions {
    pub fn new(base_url: &str) -> Self {
        RenderOptions {
            base_url: base_url.to_string(),
            extra_query: Vec::new(),
            caption: None,
            static_links: false,
        }
    }

    pub fn static_links(mut self) -> Self {
        self.static_links = true;
        self
    }
}

fn build_url(options: &RenderOptions, req: &Request, order_column: Option<&str>, page_start: u64) -> String {
    let mut pairs: Vec<String> = options.extra_query.clone();
    if req.draw > 0 {
        pairs.push(format!("draw={}", req.draw));
    }
    if !req.search.is_empty() {
        pairs.push(format!("search={}", url_encode(&req.search)));
    }
    if let Some(col) = order_column {
        pairs.push(format!("order_column={col}"));
        pairs.push(format!("order_dir={}", req.order.as_ref().map(|o| o.direction.as_sql().to_lowercase()).unwrap_or_else(|| "asc".into())));
    }
    pairs.push(format!("start={page_start}"));
    pairs.push(format!("length={}", req.length));
    format!("{}?{}", options.base_url, pairs.join("&"))
}

fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// The page's visual condition. Rendered markup differs per state so a broken
/// backend never shows as an empty-but-healthy table.
#[derive(Debug, Clone)]
pub enum TableState<'a> {
    /// Normal render: rows below.
    Ready,
    /// No rows at all (empty dataset, distinct from "filter matched nothing").
    Empty { message: &'a str },
    /// Filter/search matched nothing.
    NoMatch { message: &'a str },
    Loading,
    Error { message: &'a str },
}

/// Render the full table. `rows` holds already-plain-text cell values per row.
pub fn render(
    table: &Table,
    req: &Request,
    total: u64,
    filtered: u64,
    rows: &[Vec<String>],
    state: &TableState,
    options: &RenderOptions,
) -> String {
    let mut html = String::new();
    html.push_str("<div class=\"marstable\"");
    if let Some(caption) = &options.caption {
        let _ = write!(html, " data-caption=\"{}\"", escape_html(caption));
    }
    html.push('>');

    // Search box: submits via its form, so it works without JavaScript.
    // In static mode there is no target to submit to: render the indicator
    // only, without a dead form.
    let search_open = !options.static_links;
    if search_open {
        let _ = write!(
            html,
            "<form class=\"marstable-search\" method=\"get\" action=\"{}\">",
            escape_html(&options.base_url)
        );
        for pair in &options.extra_query {
            if let Some((k, v)) = pair.split_once('=') {
                let _ = write!(
                    html,
                    "<input type=\"hidden\" name=\"{}\" value=\"{}\">",
                    escape_html(k),
                    escape_html(v)
                );
            }
        }
        let _ = write!(
            html,
            "<label for=\"marstable-search-input\">Cari</label> \
             <input id=\"marstable-search-input\" type=\"search\" name=\"search\" \
             value=\"{}\" placeholder=\"Cari data...\">",
            escape_html(&req.search)
        );
        let _ = write!(html, "<input type=\"hidden\" name=\"length\" value=\"{}\">", req.length);
        html.push_str("<button type=\"submit\">Cari</button>");
        if !req.search.is_empty() {
            let clear_url = build_url(options, req, None, 0);
            let _ = write!(html, " <a href=\"{}\">Hapus pencarian</a>", escape_html(&clear_url));
        }
        html.push_str("</form>");
    }

    html.push_str("<table>");
    if let Some(caption) = &options.caption {
        let _ = write!(html, "<caption>{}</caption>", escape_html(caption));
    }

    // Headers with sort controls on sortable columns.
    html.push_str("<thead><tr>");
    let order_col = req.order.as_ref().map(|o| o.column.as_str());
    for col in &table.columns {
        let aria = if order_col == Some(col.name.as_str()) {
            match req.order.as_ref().unwrap().direction {
                Direction::Asc => "ascending",
                Direction::Desc => "descending",
            }
        } else {
            "none"
        };
        let _ = write!(html, "<th scope=\"col\" data-column=\"{}\" aria-sort=\"{}\"", escape_html(&col.name), aria);
        if col.sortable && !options.static_links {
            let url = build_url(options, req, Some(&col.name), 0);
            let _ = write!(
                html,
                "><a href=\"{}\">{}</a>",
                escape_html(&url),
                escape_html(&col.label)
            );
        } else {
            let _ = write!(html, ">{}</th>", escape_html(&col.label));
            continue;
        }
        html.push_str("</th>");
    }
    html.push_str("</tr></thead>");

    // Body: state row or data rows.
    html.push_str("<tbody>");
    let span = table.columns.len();
    match state {
        TableState::Ready if rows.is_empty() => {
            let _ = write!(
                html,
                "<tr><td colspan=\"{span}\">Menampilkan 0 data.</td></tr>"
            );
        }
        TableState::Ready => {
            for row in rows {
                html.push_str("<tr>");
                for cell in row {
                    let _ = write!(html, "<td>{}</td>", escape_html(cell));
                }
                html.push_str("</tr>");
            }
        }
        TableState::Empty { message } => {
            let _ = write!(
                html,
                "<tr class=\"marstable-state marstable-empty\" data-state=\"empty\"><td colspan=\"{span}\">{}</td></tr>",
                escape_html(message)
            );
        }
        TableState::NoMatch { message } => {
            let _ = write!(
                html,
                "<tr class=\"marstable-state marstable-nomatch\" data-state=\"no-match\"><td colspan=\"{span}\">{}</td></tr>",
                escape_html(message)
            );
        }
        TableState::Loading => {
            let _ = write!(
                html,
                "<tr class=\"marstable-state marstable-loading\" data-state=\"loading\"><td colspan=\"{span}\" aria-busy=\"true\">Memuat data...</td></tr>"
            );
        }
        TableState::Error { message } => {
            let _ = write!(
                html,
                "<tr class=\"marstable-state marstable-error\" data-state=\"error\"><td colspan=\"{span}\" role=\"alert\">{}</td></tr>",
                escape_html(message)
            );
        }
    }
    html.push_str("</tbody></table>");

    // Info line: "Showing x to y of z entries".
    let shown_from = if filtered == 0 { 0 } else { req.start + 1 };
    let shown_to = (req.start + req.length).min(filtered);
    let filtered_note = if filtered == total {
        format!("Menampilkan {shown_from} sampai {shown_to} dari {filtered} data.")
    } else {
        format!("Menampilkan {shown_from} sampai {shown_to} dari {filtered} data (total {total}).")
    };
    let _ = write!(html, "<p class=\"marstable-info\">{filtered_note}</p>");

    // Pager: real links, aria-disabled when the page cannot move. Static
    // mode keeps only the position text; links would be dead.
    let has_prev = req.start > 0;
    let has_next = req.start + req.length < filtered;
    html.push_str("<nav class=\"marstable-pager\" aria-label=\"Navigasi halaman\">");
    let page = req.start / req.length.max(1) + 1;
    let pages = if filtered == 0 { 1 } else { filtered.div_ceil(req.length.max(1)) };
    if !options.static_links {
        let prev_start = req.start.saturating_sub(req.length);
        let next_start = req.start + req.length;
        let _ = write!(
            html,
            "<a href=\"{}\"{}>&laquo; Sebelumnya</a>",
            escape_html(&build_url(options, req, order_col, prev_start)),
            if has_prev { "" } else { " aria-disabled=\"true\" data-disabled=\"true\"" }
        );
    }
    let _ = write!(html, "<span class=\"marstable-page\">Halaman {page} dari {pages}</span>");
    if !options.static_links {
        let next_start = req.start + req.length;
        let _ = write!(
            html,
            "<a href=\"{}\"{}>Selanjutnya &raquo;</a>",
            escape_html(&build_url(options, req, order_col, next_start)),
            if has_next { "" } else { " aria-disabled=\"true\" data-disabled=\"true\"" }
        );
    }
    html.push_str("</nav>");

    html.push_str("</div>");
    html
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Column, Direction, Order, Request, Table};

    fn table() -> Table {
        Table::new(
            "Pengguna",
            vec![
                Column::new("nama", "Nama", "Nama"),
                Column::new("aksi", "Aksi", "Aksi").not_searchable().not_sortable(),
            ],
        )
    }

    fn options() -> RenderOptions {
        RenderOptions::new("/pengguna")
    }

    #[test]
    fn escapes_all_special_characters() {
        assert_eq!(
            escape_html("<b class=\"x\">&'y'</b>"),
            "&lt;b class=&quot;x&quot;&gt;&amp;&#39;y&#39;&lt;/b&gt;"
        );
    }

    #[test]
    fn cells_are_escaped_even_when_state_is_ready() {
        let t = table();
        let req = Request::new();
        let rows = vec![vec!["<script>alert(1)</script>".into(), "hapus".into()]];
        let html = render(&t, &req, 1, 1, &rows, &TableState::Ready, &options());
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn ready_state_shows_rows_and_info() {
        let t = table();
        let mut req = Request::new();
        req.start = 0;
        req.length = 10;
        let rows = vec![vec!["Budi".into(), "hapus".into()]];
        let html = render(&t, &req, 25, 25, &rows, &TableState::Ready, &options());
        assert!(html.contains("<td>Budi</td>"));
        assert!(html.contains("Menampilkan 1 sampai 10 dari 25 data."));
        assert!(html.contains("Halaman 1 dari 3"));
    }

    #[test]
    fn static_mode_emits_no_dead_links() {
        let t = table();
        let mut req = Request::new();
        req.search = "budi".into();
        req.order = Some(Order { column: "nama".into(), direction: Direction::Desc });
        let options = RenderOptions::new("/x").static_links();
        let html = render(&t, &req, 30, 30, &[vec!["Budi".into(), "x".into()]], &TableState::Ready, &options);
        assert!(!html.contains("<form"));
        assert!(!html.contains("href="));
        assert!(html.contains("aria-sort=\"descending\""));
        assert!(html.contains("Halaman 1 dari 3"));
    }

    #[test]
    fn header_reflects_sort_and_links_only_sortable_columns() {
        let t = table();
        let mut req = Request::new();
        req.order = Some(Order { column: "nama".into(), direction: Direction::Desc });
        let html = render(&t, &req, 5, 5, &[], &TableState::Ready, &options());
        assert!(html.contains("aria-sort=\"descending\""));
        assert!(html.contains("data-column=\"nama\""));
        assert!(html.contains("data-column=\"aksi\""));
        // Sortable column header is a link; the non-sortable one is plain text.
        let aksi_plain = "<th scope=\"col\" data-column=\"aksi\" aria-sort=\"none\">Aksi</th>";
        assert!(html.contains(aksi_plain));
    }

    #[test]
    fn empty_and_error_states_render_with_data_state_markers() {
        let t = table();
        let req = Request::new();
        let empty_html = render(&t, &req, 0, 0, &[], &TableState::Empty { message: "Belum ada data." }, &options());
        assert!(empty_html.contains("data-state=\"empty\""));
        assert!(empty_html.contains("Belum ada data."));

        let error_html = render(&t, &req, 0, 0, &[], &TableState::Error { message: "Gagal memuat: koneksi database." }, &options());
        assert!(error_html.contains("data-state=\"error\""));
        assert!(error_html.contains("role=\"alert\""));
    }

    #[test]
    fn nomatch_state_differs_from_empty() {
        let t = table();
        let req = Request::new();
        let html = render(&t, &req, 25, 0, &[], &TableState::NoMatch { message: "Tidak ada yang cocok dengan pencarian." }, &options());
        assert!(html.contains("data-state=\"no-match\""));
        assert!(html.contains("Tidak ada yang cocok"));
    }

    #[test]
    fn pager_disables_edges_and_search_keeps_value() {
        let t = table();
        let mut req = Request::new();
        req.search = "budi".into();
        req.start = 10;
        let rows = vec![vec!["Budi".into(), "x".into()]];
        let html = render(&t, &req, 12, 12, &rows, &TableState::Ready, &options());
        assert!(html.contains("aria-disabled=\"true\" data-disabled=\"true\""));
        assert!(html.contains("value=\"budi\""));
        assert!(html.contains("Halaman 2 dari 2"));
    }

    #[test]
    fn pager_links_preserve_order_and_search_in_url() {
        let t = table();
        let mut req = Request::new();
        req.search = "ja".into();
        req.order = Some(Order { column: "nama".into(), direction: Direction::Asc });
        let html = render(&t, &req, 30, 30, &[], &TableState::Ready, &options());
        assert!(html.contains("/pengguna?search=ja&amp;order_column=nama&amp;order_dir=asc&amp;start=10&amp;length=10"));
    }

    #[test]
    fn url_encoding_handles_spaces_and_symbols() {
        assert_eq!(url_encode("jakarta selatan!"), "jakarta%20selatan%21");
    }

    #[test]
    fn full_round_trip_query_matches_rendered_state() {
        let t = table();
        let req = Request::parse_query("draw=1&search=budi&order_column=nama&order_dir=asc&start=0&length=10");
        let html = render(&t, &req, 1, 1, &[], &TableState::Ready, &options());
        assert!(html.contains("aria-sort=\"ascending\""));
    }
}

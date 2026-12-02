//! Demo server untuk situs dokumentasi marstable.
//!
//! Data adalah 42 baris contoh fiktif berlabel jelas "data contoh" — bukan
//! data orang sungguhan (R-38). Endpoint:
//! - GET /demo/tabel : HTML penuh via renderer marstable, tanpa JS.
//! - GET /demo/api   : JSON object format DataTables.
//! - GET / dan /site : file statis dari situs dokumentasi.

use axum::extract::Query;
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use marstable::{build_json_response, apply_in_memory, render, RenderOptions, Request, Table, TableState};
use std::collections::HashMap;

/// Data contoh: 42 baris rilis fiktif, label jelas di UI.
fn data_contoh() -> Vec<Vec<String>> {
    let tim = ["Alya P.", "Bram S.", "Citra D.", "Dimas R.", "Eka W."];
    let modul = [
        "query-planner",
        "index-merge",
        "wal-replay",
        "replica-lag",
        "auth-token",
        "backup-scheduler",
        "compaction",
        "metrics-export",
    ];
    let status = ["selesai", "berjalan", "ditunda"];
    (0..42u32)
        .map(|i| {
            vec![
                format!("CONTOH-{}", 100 + i),
                modul[(i as usize) % modul.len()].to_string(),
                status[(i as usize) % status.len()].to_string(),
                tim[(i as usize) % tim.len()].to_string(),
                format!("sprint-{}", 12 + i / 7),
            ]
        })
        .collect()
}

fn tabel() -> Table {
    use marstable::Column;
    Table::new(
        "rilis_contoh",
        vec![
            Column::new("kode", "Kode", "Kode"),
            Column::new("modul", "Modul", "Modul"),
            Column::new("status", "Status", "Status"),
            Column::new("pic", "PIC", "PIC"),
            Column::new("sprint", "Sprint", "Sprint"),
        ],
    )
}

fn request_dari(query: &HashMap<String, String>) -> Request {
    let mut req = Request::new();
    if let Some(d) = query.get("draw") {
        req.draw = d.parse().unwrap_or(0);
    }
    if let Some(s) = query.get("search") {
        req.search = s.clone();
    }
    if let (Some(col), dir) = (query.get("order_column"), query.get("order_dir")) {
        let arah = if dir.map(String::as_str) == Some("desc") {
            marstable::Direction::Desc
        } else {
            marstable::Direction::Asc
        };
        req.order = Some(marstable::Order {
            column: col.clone(),
            direction: arah,
        });
    }
    if let Some(s) = query.get("start") {
        req.start = s.parse().unwrap_or(0);
    }
    if let Some(l) = query.get("length") {
        req.length = l.parse().unwrap_or(10);
    }
    req
}

async fn demo_tabel(Query(query): Query<HashMap<String, String>>) -> Html<String> {
    let tabel = tabel();
    let req = request_dari(&query);
    let (total, filtered, halaman) = potong(&tabel, &req);

    let state = if filtered == 0 {
        if total == 0 {
            TableState::Empty {
                message: "Data contoh kosong.",
            }
        } else {
            TableState::NoMatch {
                message: "Tidak ada rilis contoh yang cocok dengan pencarian.",
            }
        }
    } else {
        TableState::Ready
    };

    let options = RenderOptions::new("/demo/tabel");
    let tabel_html = render(
        &tabel,
        &req,
        total,
        filtered,
        &halaman,
        &state,
        &options,
    );

    let html = format!(
        r#"<!doctype html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Demo tabel — marstable</title>
<link rel="stylesheet" href="/assets/demo.css">
</head>
<body>
<main class="halaman-demo">
<p class="label-contoh">Data contoh fiktif — 42 baris rilis proyek imajiner</p>
<h1>Tabel marstable, tanpa JavaScript</h1>
<p class="penjelasan">Coba: isi pencarian, klik judul kolom untuk mengurutkan,
pakai pager. Semua interaksi adalah link dan form GET biasa.</p>
{tabel_html}
<p><a href="/">Kembali ke situs</a></p>
</main>
</body>
</html>"#
    );
    Html(html)
}

async fn demo_api(Query(query): Query<HashMap<String, String>>) -> Response {
    let tabel = tabel();
    let req = request_dari(&query);
    let (total, filtered, halaman) = potong(&tabel, &req);
    let json = build_json_response(&tabel, &req, total, filtered, &halaman);
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        json,
    )
        .into_response()
}

/// Satu sumber kebenaran untuk total/filtered/halaman, dipakai endpoint HTML
/// dan JSON supaya keduanya selalu konsisten.
fn potong(t: &Table, req: &marstable::Request) -> (u64, u64, Vec<Vec<String>>) {
    let semua = data_contoh();
    let total = semua.len() as u64;
    let halaman = apply_in_memory(t, req, &semua);
    let filtered = if req.search.is_empty() {
        total
    } else {
        let mut hitung = req.clone();
        hitung.start = 0;
        hitung.length = u64::MAX;
        apply_in_memory(t, &hitung, &semua).len() as u64
    };
    (total, filtered, halaman)
}

async fn file_statis(axum::extract::Path(path): axum::extract::Path<String>) -> Response {
    // Sederhana dan aman: hanya file dari daftar putih, tanpa path traversal.
    let berkas = match path.trim_start_matches('/').as_ref() {
        "" => "index.html",
        "demo" | "demo/" => "demo.html",
        "dokumentasi" | "dokumentasi/" => "dokumentasi.html",
        "assets/demo.css" => "assets/demo.css",
        "assets/site.css" => "assets/site.css",
        "assets/demo.js" => "assets/demo.js",
        _ => return (StatusCode::NOT_FOUND, "404").into_response(),
    };
    match tokio::fs::read_to_string(format!("site/{berkas}")).await {
        Ok(isi) => {
            let tipe = if berkas.ends_with(".css") {
                "text/css"
            } else if berkas.ends_with(".js") {
                "text/javascript"
            } else {
                "text/html; charset=utf-8"
            };
            ([(header::CONTENT_TYPE, tipe)], isi).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "404").into_response(),
    }
}

async fn root_index() -> Response {
    file_statis(axum::extract::Path(String::new())).await
}

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/", get(root_index))
        .route("/{*path}", get(file_statis))
        .route("/demo/tabel", get(demo_tabel))
        .route("/demo/api", get(demo_api));
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3311").await.unwrap();
    println!("Demo marstable: http://localhost:3311");
    axum::serve(listener, app).await.unwrap();
}

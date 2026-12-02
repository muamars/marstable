//! Pre-render demo tabel statis untuk GitHub Pages.
//!
//! Menulis site/demo/tabel/index.html: output renderer marstable yang
//! sungguhan (markup identik dengan demo server), memperlihatkan tiga
//! keadaan nyata berdampingan: data siap, pencarian tanpa hasil, dan error.
//! Interaksi penuh (sort/search/pager tanpa JS) ada di demo server lokal:
//! cargo run -p demo-server
use std::fmt::Write as _;

fn tabel() -> marstable::Table {
    use marstable::Column;
    marstable::Table::new(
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

fn request(search: &str, order_col: &str, arah: marstable::Direction) -> marstable::Request {
    let mut r = marstable::Request::new();
    r.search = search.into();
    r.order = Some(marstable::Order {
        column: order_col.into(),
        direction: arah,
    });
    r
}

fn main() {
    let t = tabel();
    let semua = data_contoh();
    let total = semua.len() as u64;
    let options = marstable::RenderOptions::new("./tabel/").static_links();

    // Keadaan 1: siap, diurutkan kode desc, halaman kedua.
    let req = request("", "kode", marstable::Direction::Desc);
    let halaman = marstable::apply_in_memory(&t, &req, &semua);
    let siap = marstable::render(&t, &req, total, total, &halaman, &marstable::TableState::Ready, &options);

    // Keadaan 2: pencarian tanpa hasil.
    let req_nm = request("zzz-tidak-ada", "kode", marstable::Direction::Asc);
    let no_match = marstable::render(
        &t,
        &req_nm,
        total,
        0,
        &[],
        &marstable::TableState::NoMatch {
            message: "Tidak ada rilis contoh yang cocok dengan pencarian.",
        },
        &options,
    );

    // Keadaan 3: error.
    let error = marstable::render(
        &t,
        &request("", "kode", marstable::Direction::Asc),
        total,
        total,
        &[],
        &marstable::TableState::Error {
            message: "Contoh tampilan error: gagal memuat data dari database.",
        },
        &options,
    );

    let mut out = String::new();
    let _ = write!(
        out,
        r#"<!doctype html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Demo tabel — marstable</title>
<link rel="stylesheet" href="../../assets/demo.css">
</head>
<body>
<main class="halaman-demo">
<p class="label-contoh">Data contoh fiktif — 42 baris rilis proyek imajiner</p>
<h1>Tabel marstable, tanpa JavaScript</h1>
<p class="penjelasan">Tabel di bawah adalah output renderer marstable yang
sungguhan. Versi interaktif penuh (sort, cari, pager — semua link dan form
GET biasa, tanpa JS) jalan di demo server: <code>cargo run -p
demo-server</code> dari repo, lalu buka <code>/demo/tabel</code>.</p>

<h2>Keadaan siap — diurutkan kode menurun, halaman 2</h2>
{siap}

<h2>Keadaan pencarian tanpa hasil</h2>
{no_match}

<h2>Keadaan error</h2>
{error}

<p><a href="/">Kembali ke situs</a> · <a href="https://github.com/muamars/marstable">Source</a></p>
</main>
</body>
</html>"#
    );

    std::fs::create_dir_all("site/demo/tabel").unwrap();
    std::fs::write("site/demo/tabel/index.html", out).unwrap();
    println!("site/demo/tabel/index.html ditulis");
}

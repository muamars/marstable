# Plan: marstable

## Tujuan
Library Rust "DataTables server-side": engine sorting/filtering/pagination + renderer HTML, dapat dipakai dari framework mana pun karena output-nya berupa klausa SQL berparameter dan HTML — eksekusi SQL diserahkan ke caller.

## Scope MVP
1. **Core** (`lib.rs`, modul `core`):
   - `Table`: definisi kolom (database name, label, searchable, sortable).
   - `Request`: draw, search, order (kolom+arah), start, length; parse dari query string URL-encoded.
   - `Query`: WHERE (search di kolom searchable), ORDER BY (allowlist kolom), LIMIT/OFFSET, + `Vec` bind parameter.
   - `Response`: draw, total, filtered, data rows.
2. **Renderer HTML** (`render`): tabel lengkap ala DataTables — thead dengan indikator sort, tbody, info "Showing x–y of z entries", pager. State loading/empty/error/disabled (R-27): empty state saat 0 baris, disabled state pager.
3. **Escape HTML** di semua sel teks (plain text saja, tidak ada rich text).

## Keputusan teknis
- **Zero dependency**: engine murni std, parsing query string ditulis manual. Parser SQL/HTTP diserahkan ke caller.
- Nama kolom untuk WHERE/ORDER BY selalu dari definisi `Table` (allowlist), nilai user hanya masuk sebagai bind parameter → aman dari SQL injection.
- Arah sort hanya `ASC`/`DESC` via enum, bukan string mentah.
- Bahasa nama identitas tabel/kolom mengikuti proyek pemakai; default contoh pakai Bahasa Indonesia.

## Non-goal (v1)
- Driver database, integrasi framework spesifik, export, multi-column search.

## Validasi
- Unit test: parse request, SQL generation + parameter binding, escape HTML, empty/loading/error state renderer, batasi order ke allowlist.

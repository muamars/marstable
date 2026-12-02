# DESIGN.md — marstable site

Arah oleh owner (jawaban langsung): "Editorial terang". Ditranskrip sebagai
berikut; angka dail dan keputusan turunannya mengikuti transkrip ini.

## Identitas

- Produk: marstable, engine tabel server-side di Rust.
- Audiens: developer backend (Rust, dan non-Rust via HTTP/FFI) yang mencari
  pengganti DataTables server-side.
- Karakter: editorial teknis terang seperti dokumentasi publikasi — tenang,
  berbasis tipografi, tabel sebagai bukti nyata produk (bukan ilustrasi).

## Dail

- ENERGY 1: tenang, linier, seperti GOV.UK/dokumentasi editorial.
- RHYTHM 2: umumnya konsisten, ada beberapa jeda komposisi (hero tipis,
  demo hidup di tengah halaman, kode + tabel berdampingan).
- MOTION 1: hover/focus states saja. Tanpa loop, tanpa scroll-reveal.

## Palet (maks 2 core + 1 aksen; netral tidak dihitung)

- Core: kertas hangat `#FAF7F2` (latar), tinta `#1A1815` (teks).
- Aksen tunggal: merah bata `#B4441E` — hanya untuk tautan sort aktif,
  tautan teks penting, dan satu garis bawah judul hero. Tidak dipakai di
  mana lain.
- Netral: garis `#E4DED4`, teks sekunder `#5C564C`.

## Tipografi

- Judul & body: serif baca panjang ("Source Serif 4", fallback Georgia/serif)
  — alasan: identitas editorial, bukan default sans AI.
- Kode & data tabel: mono sistem (ui-monospace/Consolas) — konten memang
  kode dan data, bukan estetika terminal.
- Label kecil: sans-serif netral, sentence case (bukan uppercase tracking).

## Komposisi

- Hero: judul serif besar + satu kalimat + satu CTA "Lihat demo" (anchor ke
  demo yang benar-benar hidup) + satu tautan "Dokumentasi". Tanpa badge,
  tanpa grid background, tanpa glow.
- Bukti produk: tabel demo hidup (data contoh label jelas "data contoh")
  dirender dengan markup marstable asli + CSS ringan; sort/search/pager
  berfungsi penuh tanpa JS (form + link GET), ini bukti progressive
  enhancement sekaligus demo.
- Dokumentasi: satu kolom baca panjang, sidebar mini berupa daftar isi
  (bukan dashboard shell).
- Tanpa seksi testimoni, tanpa logo bar, tanpa stat cards, tanpa FAQ template.
- Footer satu baris: tautan repo, dokumen, lisensi.

## Motion

MOTION 1: transisi hover warna/underline ≤150ms. Tidak ada yang lain.

## Aksesibilitas

- Kontras teks minimal 4.5:1 (tinta di kertas ≈ 15:1; sekunder ≈ 7:1).
- Fokus keyboard terlihat (outline aksen 2px offset 2px).
- Target sentuh ≥44px untuk link pager dan tombol.

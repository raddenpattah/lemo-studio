# Lemo Studio — AI Film Production

Aplikasi desktop Windows untuk mengelola proyek film, dengan workflow Affiliate
Video Production lokal yang mencakup product brief, demo script, storyboard
editable, storyboard preview 9:16, dan render MP4 nyata melalui adapter lokal
untuk Lemo-Opuscar Cinematic Engine V1. Documentary production masih dalam
pengembangan.

## Affiliate Video Production

1. Buat brief produk dan pilih durasi 15, 30, atau 60 detik.
2. Tambahkan foto JPG, JPEG, PNG, atau WebP (maksimal 10 foto, 8 MB per foto,
   dan 40 MB per penyimpanan). File asli tidak diubah; salinannya disimpan lokal.
3. Generate demo script secara lokal, lalu edit bagian-bagiannya.
4. Generate storyboard, kemudian edit, tambah, hapus, atau susun ulang scene.
5. Tinjau storyboard melalui preview 9:16. Preview ini bukan video hasil render.
6. Konfigurasikan engine di **Settings & AI providers** → **Cinematic Engine**,
   pilih voice-over dan/atau musik opsional (WAV, MP3, M4A, atau AAC), lalu gunakan
   tahap **Render** untuk membuat H.264 MP4 1080 × 1920 pada 24 FPS dengan audio AAC.

Generator demo tidak memakai provider AI atau layanan berbayar. Teksnya memakai
informasi dari brief dan menghindari klaim produk yang tidak diberikan.
Metadata workflow, referensi foto, referensi audio, dan kontrol mix disimpan bersama
data proyek di SQLite. Audio disalin ke penyimpanan aplikasi, file sumber tetap utuh.
Renderer menyalin aset ke direktori job lokal dan menyimpan MP4 serta manifest di
`%APPDATA%\studio.lemo.desktop\affiliate-renders\<project-id>\render-<timestamp>`.
Audio tetap opsional; tanpa audio, renderer mempertahankan jalur video-only. Volume
musik awal 18%, dengan kontrol fade dan offset sederhana. File audio dibatasi 50 MB
masing-masing dan 100 MB total per penyimpanan.

## Engine Motion Graphics 2D

Halaman **2D motion graphics** mempertahankan renderer Product Feature Showcase
yang ada dan menyediakan fondasi perencanaan komposisi serta timeline:

- Analisis gambar berjalan lokal. UI membuat sampel RGBA kecil, lalu Rust
  memperkirakan area aktivitas visual dari kontras tepi. Ini bukan deteksi objek
  semantik dan tidak mengenali bagian internal produk; hasil serta enam kandidat
  layout dapat dikoreksi secara manual.
- Safe margins, posisi teks, anchor/label callout, dan jalur garis memakai
  koordinat ternormalisasi untuk target 9:16, 16:9, dan 1:1. Sampel gambar tidak
  dikirim ke layanan eksternal.
- Timeline deterministik menerima 1–8 slot foto di UI, urutan, jumlah elemen,
  kompleksitas, durasi, dan FPS. Alokasi frame selalu tepat terhadap durasi;
  pengguna dapat mengubah durasi scene dan membiarkan scene otomatis mengisi sisa.
- Slot timeline dan koreksi layout saat ini adalah preview perencanaan; keduanya
  belum mengubah scene JSON atau mengikat beberapa foto ke renderer MP4 yang ada.

## Production Specification

Halaman **Production specification** membuat dokumen versi 1 secara deterministik
di perangkat lokal. Dokumen mencakup brief produk, sumber fakta yang dimasukkan
pengguna, storyboard, format render, instruksi audio, referensi gambar, kandidat
layout Phase 6B, callout yang bisa diedit, dan timeline frame Phase 6B. Validasi
menolak spesifikasi kosong, sumber fakta kosong, koordinat di luar kanvas, serta
scene/timeline yang tidak mengisi durasi secara tepat.

Spesifikasi disimpan per proyek di tabel SQLite `production_specifications`
(schema database versi 6), dapat dibuka kembali, dan diperbarui tanpa mengubah
data workflow yang sudah ada. Skema dokumen memiliki versi sendiri. Kontrak
structured-output untuk provider masa depan memvalidasi JSON dan mendukung
retry terbatas untuk error sementara serta fallback lokal; belum ada koneksi
Gemini, Groq, key, atau request jaringan.

Analisis foto dilakukan lokal melalui sampel kecil Phase 6B. Saat dokumen
disimpan, salinan gambar dikelola di penyimpanan aset proyek, bukan di SQLite;
file sumber tetap utuh. Generator lokal hanya membuat susunan
opening/detail/closing, deskripsi storyboard yang ditandai sebagai saran, dan
label callout netral; ia tidak membuat atau memverifikasi klaim spesifikasi
produk. Setelah spesifikasi tersimpan dan lolos validasi, **Render MP4**
mengadaptasikannya ke renderer SVG/FFmpeg yang ada. Hasil H.264 disimpan pada
`%APPDATA%\studio.lemo.desktop\motion-graphics-renders\render-<timestamp>`.
Render memakai gambar proyek yang benar-benar tersimpan dan menolak gambar yang
hilang atau rusak; ia tidak membuat audio atau narasi.

## Fondasi AI video generation

Lemo Studio memiliki kontrak provider dan riwayat job video yang disimpan di
SQLite (schema versi 5), dengan hasil yang dirancang untuk disimpan di
`generation-assets`. Gemini Omni Flash dan WAN 2.2 Hugging Face hanya
ditampilkan sebagai provider **mock-only**. Provider nyata tidak tersedia,
tidak ada API key yang disimpan, dan aplikasi tidak mengirim request ke Google
atau Hugging Face. WAN juga tidak mengunggah gambar dan tidak menggunakan
ZeroGPU. Tes adapter memakai fixture lokal dan tidak menjalankan generasi video
sungguhan atau komunikasi jaringan.

Harga di Settings merupakan referensi publik per detik, bukan penawaran biaya
final. Job yang dapat menimbulkan biaya memerlukan persetujuan eksplisit di
backend. Sebelum provider nyata diaktifkan, penyimpanan kredensial OS-backed
dan transport backend yang terautentikasi masih harus diimplementasikan.

## Teknologi

- Tauri 2 + Rust
- React 19 + TypeScript 7 + Vite 8
- SQLite melalui `rusqlite` (database lokal di direktori data aplikasi Windows)

## Prasyarat Windows

- Node.js 20.19+ dan npm
- Lemo-Opuscar Cinematic Engine V1 untuk workflow Affiliate; Production
  Specification memakai Playwright Core lokal dari dependensi Lemo Studio dan
  Edge/Chromium yang terpasang
- FFmpeg 7+ dengan encoder `libx264` dan `ffprobe`; render audio juga memerlukan
  encoder AAC
- Rust stable untuk target `x86_64-pc-windows-msvc`
- Visual Studio 2022 dengan workload **Desktop development with C++**
- Microsoft Edge WebView2 Runtime

## Menjalankan aplikasi

```powershell
npm install
npm run tauri dev
```

Jalankan `npm run tauri dev`, `npm test`, dan `npm run tauri build` dari
**Developer PowerShell for VS 2022** agar compiler C++ dan Windows SDK tersedia di
`PATH`.

`npm run dev` menjalankan UI Vite di browser untuk pengembangan tampilan; fitur
database dan penyimpanan foto hanya tersedia saat aplikasi desktop Tauri berjalan.

## Pemeriksaan dan build

```powershell
npm run build
npm run lint
npm test
npm run tauri build
```

`npm test` menjalankan unit test Rust untuk migrasi SQLite, metadata proyek,
workflow/foto/audio, validasi aset, lifecycle job, serta tes adapter Gemini dan
WAN 2.2 mock-only.

## Menguji workflow affiliate

1. Jalankan aplikasi desktop dan buka **Affiliate video** → **New affiliate project**.
2. Isi brief produk, tambahkan setidaknya dua foto, lalu pilih **Save & continue**.
3. Generate demo script, ubah salah satu bagiannya, dan lanjutkan.
4. Generate storyboard; ubah scene, urutannya, atau durasinya, lalu simpan.
5. Di tahap **Render**, pilih audio secara opsional dan sesuaikan volume, fade, atau offset.
6. Buka **Preview** dan navigasikan antar-scene.
7. Buka **Settings & AI providers** dan simpan lokasi engine serta (opsional)
   folder FFmpeg. Path engine harus berisi `core\render\video.mjs` dan
   `node_modules\playwright-core`.
8. Dari tahap **Render**, jalankan render, tunggu progress frame renderer,
   putar preview MP4, dan gunakan **Open Output Folder**.
9. Tutup dan jalankan ulang aplikasi. Buka proyek dari **My projects** dan pastikan
   brief, foto, audio, script, storyboard, serta render terakhir tetap tersedia.

## Struktur

- `src/pages/` — halaman dashboard, proyek, produksi, library, dan pengaturan
- `src/pages/AffiliateWorkflowPage.tsx` — workflow lima tahap affiliate
- `src/components/` — navigasi, heading, pemberitahuan, dan daftar proyek affiliate
- `src/context/` — state proyek yang dipakai lintas halaman
- `src/lib/affiliateGenerator.ts` — generator demo script dan storyboard lokal
- `src/lib/affiliateStore.ts` — pemanggil API workflow Tauri
- `src/lib/cinematicRenderer.ts` — konfigurasi lokal dan API adapter render
- `src/lib/motionGraphics.ts` — kontrak UI untuk renderer, composition, dan timeline
- `src/lib/productionSpecification.ts` dan
  `src/pages/ProductionSpecificationPage.tsx` — skema UI, generator lokal, editor,
  validasi, serta simpan/buka dokumen produksi
- `src/pages/MotionGraphicsPage.tsx` — editor scene dan preview fondasi 2D
- `src-tauri/src/lib.rs` — migrasi SQLite, perintah desktop, penyimpanan foto,
  serta proses adapter renderer
- `src-tauri/src/production_specification.rs` — tipe schema v1, validasi,
  integrasi timeline/komposisi, kontrak provider structured-output, dan tes
- `src-tauri/src/smart_composition.rs` dan `smart_timeline.rs` — analisis komposisi
  heuristik dan sequencer frame yang diuji
- `src-tauri/src/render-demo.html` — halaman scene untuk kontrak renderer

Database `lemo-studio.db` berada di direktori data aplikasi. Schema versi 6
mencakup workflow, foto, audio, dan riwayat job video; salinan media serta hasil
video dikelola di direktori data aplikasi yang sama. Tidak ada unggahan cloud.
Renderer engine bersifat read-only; semua job dan output berada di direktori data
lokal Lemo Studio.

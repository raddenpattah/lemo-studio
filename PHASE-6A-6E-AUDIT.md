# Audit Terperinci Lemo Studio Phase 6A-6E

Tanggal audit: 2 Desember 2026  
Ruang lingkup: `E:\Projects\lemo-studio` saja. Audit berdasarkan kode, dokumentasi,
tes yang ada, dan hasil tes yang dijalankan untuk audit ini. Tidak ada kode aplikasi
yang diubah.

## Ringkasan eksekutif

Phase 6A-6E menyediakan beberapa bagian yang bekerja, tetapi belum menjadi satu
pipeline produksi:

1. **Phase 6A** dapat merender satu demo Product Feature Showcase menjadi MP4
   melalui tool lokal. Renderer membatasi input ke artwork demo yang dibundel.
2. **Phase 6B** menyediakan analisis komposisi berbasis edge dan sequencer
   timeline deterministik. Keduanya adalah fondasi/perencanaan; hasil edit tidak
   diteruskan ke renderer Phase 6A.
3. **Phase 6C** membuat dan menyimpan Production Specification lokal per proyek.
   Foto disimpan sebagai referensi/hasil analisis, bukan bytes gambar. Spesifikasi
   belum terhubung ke renderer MP4.
4. **Phase 6D** menyimpan Visual Direction deterministik yang dapat diedit.
   Parameter ini belum dikonsumsi renderer MP4.
5. **Phase 6E** menyediakan preview SVG interaktif dari specification yang sudah
   dibuat. Ini preview di editor, bukan render MP4.

Kesimpulan: **fondasi data, perencanaan, dan preview tersedia; produksi video dari
specification Phase 6C-6E belum terintegrasi.** Klaim ini juga dinyatakan di
[README](./README.md#L28) dan di UI specification
[ProductionSpecificationPage.tsx](./src/pages/ProductionSpecificationPage.tsx#L1256).

| Fase | Yang ada | Bukti utama | Batas penting |
|---|---|---|---|
| 6A | Renderer MP4 demo lokal | `render_motion_graphics_video`, encoder FFmpeg dan pemeriksaan FFprobe/decode | Satu template, aset processor demo tetap, 720x1280/24 FPS; bukan renderer specification |
| 6B | Komposisi heuristik dan timeline frame | 5 tes komposisi, 6 tes timeline | Tidak memahami semantik objek; UI menyebut hasilnya preview/perencanaan, tidak dikirim ke renderer |
| 6C | Dokumen specification, validasi, SQLite, generator lokal | Tes generation, validasi, persistence, migrasi | Foto tidak dipersist; generator bukan AI; provider belum dipasang; tidak render MP4 |
| 6D | Visual Director deterministik dan editor | Tes preset, enum, palette, save/reopen | Rule berbasis substring; renderer tidak membaca parameter ini |
| 6E | Animator SVG, Play/Pause, scrubber, fallback image | 6 tes math/preset; build/lint lulus | Belum ada tes UI end-to-end; playback manual belum dibuktikan pada spec valid; `endFrame` tidak menentukan durasi entrance |

## 1. Metode dan batas bukti

- Membaca `README.md`, komponen/editor React, tipe TypeScript, command Tauri,
  modul Rust, skema SQLite, tes, dan fixture renderer.
- Menjalankan `npm test`, `npm run test:animation`, `npm run build`,
  `npm run lint`, dan `cargo fmt -- --check` untuk snapshot ini.
- **Batas sejarah:** Git melaporkan source tree sebagai untracked, sehingga
  audit ini tidak dapat membandingkan commit/perubahan antar fase atau
  memverifikasi chronology dari commit. Temuan fase merujuk implementasi saat
  ini, dokumentasi, dan catatan sesi yang tersedia.
- Tidak ada tes browser/UI otomatis dalam direktori `tests`; inspeksi UI
  sebelumnya membuka proyek `Audio Acceptance Test` yang belum memiliki
  specification, sehingga player tidak dapat diuji dengan data tersebut. Ini
  tidak membuktikan player gagal; berarti playback desktop belum diverifikasi
  dalam audit ini.

## 2. Phase 6A — Renderer demo

### Implementasi

- Tauri mengekspos `get_motion_graphics_demo_scene` dan
  `render_motion_graphics_video` di [lib.rs](./src-tauri/src/lib.rs#L2494).
- Kontrak scene dan validasi berada di [motion_graphics.rs](./src-tauri/src/motion_graphics.rs#L10)
  dan `validate_scene` di [baris 138](./src-tauri/src/motion_graphics.rs#L138).
- Renderer serialisasi scene, menulis HTML/JS beserta artwork ke direktori job,
  lalu menjalankan Node. `render.mjs` membuka halaman dengan Playwright Chromium
  dan mengirim frame JPEG ke FFmpeg untuk membuat H.264 MP4 tanpa audio
  (`-an`, `yuv420p`): [render.mjs](./src-tauri/motion_graphics/render.mjs).
- Sesudah encode, `validate_mp4` memeriksa codec, resolusi, FPS, durasi, lalu
  melakukan full decode FFmpeg: [motion_graphics.rs](./src-tauri/src/motion_graphics.rs#L445).
- UI menampilkan video hanya setelah hasil render diterima dan valid:
  [MotionGraphicsPage.tsx](./src/pages/MotionGraphicsPage.tsx#L343).

### Batas produk dan bukti

- Validator menerima hanya template `product-feature-showcase`, 720x1280 pada
  24 FPS, tepat dua callout dan tiga feature, serta `processor-demo.svg`.
  Constraint ini sengaja membuat output demo, bukan input produk generik:
  [motion_graphics.rs](./src-tauri/src/motion_graphics.rs#L138).
- Koordinat scene renderer ini berupa piksel pada canvas 720x1280, sedangkan
  geometri Phase 6B-6E menggunakan nilai normalisasi 0..1. Integrasi kelak harus
  melakukan konversi koordinat secara eksplisit:
  [motion_graphics.rs](./src-tauri/src/motion_graphics.rs#L557),
  [smart_composition.rs](./src-tauri/src/smart_composition.rs#L36).
- Scene bawaan berdurasi 15 detik dan teksnya menandai fakta sebagai demo:
  [demo-scene.json](./src-tauri/motion_graphics/demo-scene.json).
- Empat tes `motion_graphics` menguji fixture, round-trip JSON, validasi scene,
  dan parsing progress. Tes tersebut **tidak menjalankan encode MP4**:
  [motion_graphics.rs](./src-tauri/src/motion_graphics.rs#L582).
- Source membuktikan jalur render dan validasi media tersedia. Keberhasilan
  encode suatu demo perlu dibuktikan dengan menjalankan render pada mesin
  terkonfigurasi; itu bukan bagian dari suite unit tes audit ini.

## 3. Phase 6B — Smart Composition dan Smart Timeline

### Smart Composition

- UI membaca file lokal, merender sampel RGBA kecil lewat canvas, lalu memanggil
  command Tauri `analyze_smart_composition`; alur analisis ada di
  [ProductionSpecificationPage.tsx](./src/pages/ProductionSpecificationPage.tsx#L72)
  dan command di [lib.rs](./src-tauri/src/lib.rs#L2570).
- Rust menghitung luminance dan perubahan edge untuk memperkirakan area aktivitas,
  memetakan hasil ke rasio target, membuat enam kandidat layout, lalu memberi
  skor clearance/readability/distance/balance/safe margin:
  [smart_composition.rs](./src-tauri/src/smart_composition.rs#L90).
- Koordinat `Point`/`NormalizedRect` bernilai normalisasi 0..1. Target yang
  didukung 9:16, 16:9, dan 1:1; batas sampel 8..128 piksel per sisi dan sumber
  maksimal 100 megapiksel.
- Implementasi secara eksplisit memperingatkan bahwa ini **bukan semantic object
  recognition**. Gambar tanpa sinyal edge yang cukup mendapat fallback tengah:
  [smart_composition.rs](./src-tauri/src/smart_composition.rs#L649).

### Smart Timeline

- Sequencer menerima slot foto berurutan, jumlah elemen, complexity, FPS,
  durasi, dan override frame manual. Durasi scene dialokasikan secara deterministik
  dan total harus tepat sama dengan jumlah frame target:
  [smart_timeline.rs](./src-tauri/src/smart_timeline.rs#L59).
- Phase in/hold/out serta stagger elemen dipisahkan dan event harus berada di
  dalam batas scene.
- UI menyediakan maksimal 8 slot; modul Rust membatasi sampai 64. Tes meliputi
  jumlah 1/2/4/8 foto, 15/30/60 detik, determinisme, reorder, override, timeline
  pendek, dan request yang mustahil.

### Batas integrasi

- UI menjelaskan bahwa perubahan layout dan slot timeline adalah **preview
  perencanaan**, belum mengubah scene JSON atau mengikat banyak foto ke renderer:
  [README.md](./README.md#L28).
- Halaman renderer Phase 6A tetap mengedit satu demo JSON dan membatasi
  `image_asset` ke gambar demo. Maka tes Phase 6B membuktikan algoritma dan
  kontrak UI/backend, bukan output MP4 dari hasil komposisi/timeline.

## 4. Phase 6C — Production Specification

### Data dan alur

- `ProductionSpecification` memuat versi schema dokumen, project, metadata,
  product/facts, prompt/objectives/audience, video format, Visual Direction,
  referensi gambar, komposisi/callout, storyboard, timeline, audio, render
  settings, QC, dan saran: [production_specification.rs](./src-tauri/src/production_specification.rs#L9).
- Generator lokal membuat struktur opening/detail/closing dan placeholder netral;
  tidak mengarang spesifikasi produk. `generation_source` ditandai `local`,
  provider kosong: [production_specification.rs](./src-tauri/src/production_specification.rs#L511).
- API provider adalah trait/kontrak structured JSON dengan validasi, retry
  terbatas dan local fallback. Command UI yang digunakan saat ini memanggil
  `generate_local`, bukan provider:
  [lib.rs](./src-tauri/src/lib.rs#L2268),
  [production_specification.rs](./src-tauri/src/production_specification.rs#L626).
- Project-specific route dan editor ada di [App.tsx](./src/App.tsx#L16);
  UI menyediakan generate, validate, save, reopen, dan edit scene/callout:
  [ProductionSpecificationPage.tsx](./src/pages/ProductionSpecificationPage.tsx#L536).

### Persistensi, media, validasi

- SQLite `user_version` saat ini diset ke **6**; tabel
  `production_specifications` memiliki satu JSON row per project:
  [lib.rs](./src-tauri/src/lib.rs#L332).
- Schema dokumen di dalam JSON adalah versi **1**, terpisah dari versi database.
  Saat membaca, versi kolom tabel harus sama dengan versi dokumen.
- Referensi gambar hanya berisi ID, nama, content type, lebar, dan tinggi;
  bytes gambar tidak termasuk schema. UI membuat URL preview sementara dari file
  yang dipilih, dan setelah reopen pengguna perlu memilih ulang file:
  [production_specification.rs](./src-tauri/src/production_specification.rs#L232),
  [CalloutPreviewPlayer.tsx](./src/components/CalloutPreviewPlayer.tsx#L60).
- Validasi backend memeriksa fakta wajib, format canvas, gambar, geometri
  normalisasi, scene/timeline, callout, dan render metadata:
  [production_specification.rs](./src-tauri/src/production_specification.rs#L685).
- Tes mencakup generation lintas rasio/durasi/count, local generation tanpa
  provider client, kategori berbeda, invalid data/koordinat, manual duration,
  save/reopen, edit lalu save/reopen, dan provider fixture. Provider fixture
  bukan provider live.
- Migrasi v5 -> v6 dengan project dan generation job pra-eksisting diuji di
  `upgrades_v5_database_preserving_project_and_generation_job`:
  [lib.rs](./src-tauri/src/lib.rs#L3182).

### Batas

- Proyek tidak menyimpan bytes foto original untuk Production Specification.
- Tidak ada request Gemini/Groq atau provider produksi pada jalur generate UI.
- Production Specification sendiri menyebut bahwa save tidak menghasilkan MP4:
  [ProductionSpecificationPage.tsx](./src/pages/ProductionSpecificationPage.tsx#L1256).

## 5. Phase 6D — Visual Direction

- `VisualDirection` menambah palette role, camera behavior, transition,
  animation preset, typography family/weight/casing, lighting mood dan contrast;
  enum Rust membatasi nilai camera/transition/preset:
  [production_specification.rs](./src-tauri/src/production_specification.rs#L83).
- `direct_visual_direction` adalah rule lokal berbasis keyword dan urutan
  prioritas. Kategori/prompt tidak dianalisis oleh model. Contohnya industrial,
  premium, fashion/editorial, technology, lalu fallback:
  [production_specification.rs](./src-tauri/src/production_specification.rs#L330).
- UI memiliki bagian Visual Direction, swatch dan field edit; nilai pada
  specification dapat disimpan dan dibuka kembali:
  [ProductionSpecificationPage.tsx](./src/pages/ProductionSpecificationPage.tsx#L1064),
  [production_specification.rs](./src-tauri/src/production_specification.rs#L1808).
- Tes menguji pemetaan kategori/prompt, nilai enum, legacy defaults, warna role
  dan persistensi perubahan.

### Catatan validasi

- Tiga warna `palette_details` wajib berupa hex 3 atau 6 digit.
- Field legacy `palette` hanya diwajibkan nonempty; setiap itemnya tidak
  diperiksa sebagai hex dan tidak diwajibkan sama dengan `palette_details`.
  Renderer preview menggunakan `palette_details`. Ini dapat membuat dua
  representasi palette dalam JSON berbeda, walau preview tetap memakai role
  details: [production_specification.rs](./src-tauri/src/production_specification.rs#L1091).
- Kamera/transition/lighting/contrast disimpan sebagai metadata direction.
  Dokumentasi dan UI menyatakan nilai motion belum dikonsumsi renderer. Perubahan
  ini belum memengaruhi video Phase 6A.

## 6. Phase 6E — Callout Animator dan Live Preview

### Implementasi saat ini

- Player dipasang pada editor **setelah specification berhasil ada**:
  [ProductionSpecificationPage.tsx](./src/pages/ProductionSpecificationPage.tsx#L1077).
  Project baru tanpa specification tidak menampilkan player.
- Player menggunakan `requestAnimationFrame`, Play/Pause, slider frame 0..total,
  mencari scene/gambar aktif, dan menampilkan callout dalam SVG:
  [CalloutPreviewPlayer.tsx](./src/components/CalloutPreviewPlayer.tsx#L31).
- Koordinat ternormalisasi dikalikan lebar/tinggi `viewBox`. Palette dan
  typography diambil dari Visual Direction. Preset `precision-line`,
  `scanner-pulse`, `energy-draw`, dan `data-panel` memiliki treatment berbeda:
  [CalloutAnimator.tsx](./src/components/CalloutAnimator.tsx#L25),
  [calloutAnimation.ts](./src/lib/calloutAnimation.ts#L160).
- File asli tidak disimpan. Bila belum tersedia, player menunjukkan placeholder
  dan opsi **Reselect Image**: [CalloutPreviewPlayer.tsx](./src/components/CalloutPreviewPlayer.tsx#L77).

### Matematika timing

- Konstanta saat ini: entrance 0.5 detik, exit 0.4 detik, target hold 2..3 detik:
  [calloutAnimation.ts](./src/lib/calloutAnimation.ts#L3).
- Pada 24 FPS: entrance 12 frame dan exit 10 frame. Stage entrance dipetakan
  focus 0..10%, pulse 10..20%, line 20..75%, label 75..100%. Hold mempertahankan
  opacity penuh sampai exit scene; durasi hold dipilih dari ruang yang tersedia.
- Untuk menyesuaikan event yang datang terlambat, algoritma dapat menggeser
  entrance lebih awal. Jika scene terlalu pendek, secara matematis hold 2 detik
  tidak mungkin; implementasi menggunakan semua frame tersedia, sehingga target
  2..3 detik berlaku hanya bila scene cukup panjang.
- **Semantik interval perlu diperhatikan:** `animation.endFrame` hanya dipakai
  untuk memvalidasi interval, sedangkan durasi entrance berasal dari konstanta
  0.5 detik. `startFrame` dapat digeser untuk memenuhi hold/exit. Editor masih
  menampilkan pasangan `startFrame–endFrame` sebagai rentang entrance.
  Akibatnya rentang yang terlihat/disimpan dapat berbeda dari durasi entrance
  yang benar-benar dirender preview. Ini bukan perubahan schema, tetapi kontrak
  tampilan dan timing perlu diselaraskan.
- `ProductionCallout.animation.style` tidak menentukan treatment SVG; treatment
  dipilih dari `VisualDirection.animationPreset`. Field per-callout tersebut saat
  ini hanya dipertahankan/ditampilkan sebagai data. Hindari menganggap field
  `style` individual sudah mengubah rupa animasi.

### Tes dan verifikasi UI

Enam tes `calloutAnimation.test.mjs` memeriksa hidden/partial/hold, fade scene,
hold dua sampai tiga detik termasuk event terlambat, sweep frame, determinisme,
dan perbedaan visual preset:
[calloutAnimation.test.mjs](./tests/calloutAnimation.test.mjs#L31).

Tes tersebut menguji pure math, bukan rendering DOM/SVG, interaksi slider atau
audio. Phase 6E preview tidak memiliki audio. Dalam pemeriksaan desktop terbaru,
proyek `Audio Acceptance Test` belum mempunyai specification valid; karena itu
tidak ada callout/timeline yang bisa diputar untuk membuktikan playback langsung.

## 7. Hasil verifikasi otomatis snapshot ini

| Pemeriksaan | Hasil |
|---|---|
| `npm test` (Rust unit tests melalui Cargo) | LULUS — 68 passed, 0 failed |
| `npm run test:animation` | LULUS — 6 passed, 0 failed |
| `npm run build` | LULUS — TypeScript dan Vite |
| `npm run lint` | LULUS |
| `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` | LULUS |
| Tauri debug `--no-bundle` | LULUS pada verifikasi sebelumnya atas source ini; tidak dijalankan ulang pada audit ini |
| Live preview di desktop dengan generated specification | BELUM DIBUKTIKAN pada audit ini |

Suite Rust mencakup 4 tes `motion_graphics`, 5 tes `smart_composition`, 6 tes
`smart_timeline`, dan tes Production Specification/provider serta subsystem lain.
Jumlah 68 adalah keseluruhan suite, bukan jumlah tes khusus Phase 6A-6E.

## 8. Risiko dan tindak lanjut yang disarankan

### P1 — Satukan specification dengan renderer

Implementasi terbesar yang belum ada adalah adapter yang mengubah scene,
komposisi, Visual Direction, foto dan callout di Production Specification menjadi
scene input renderer. Saat ini:

- renderer menerima satu demo scene fixed;
- smart composition/timeline tidak mengubah scene JSON renderer;
- specification tidak memanggil renderer;
- Visual Direction hanya metadata/preview.

Tanpa integrasi ini, 6B-6E belum menghasilkan video dari brief dan aset pengguna.

### P1 — Persistensi aset gambar

Simpan/manage file asli atau salinan lokal yang aman, lalu kaitkan ID gambar
specification ke aset itu. Tanpa itu, reopen tidak dapat memulihkan background
image preview dan user harus reselect.

### P1 — Selaraskan kontrak frame entrance

Putuskan apakah `endFrame` harus menentukan durasi entrance, atau apakah
`startFrame` merupakan anchor dengan durasi entrance selalu 0.5 detik. Selaraskan
UI label/editor, backend validation, preview math, dan tes; pertahankan
penggeseran start yang diperlukan untuk hold hanya bila itu memang perilaku yang
diinginkan.

### P2 — Tambahkan bukti integration/UI

- Tes integration render yang menguji output MP4 dari scene valid, bukan hanya
  helper/unit schema.
- Tes UI untuk Generate -> preview -> Play/Pause -> scrub -> missing/reselected
  image -> save/reopen.
- Manual run dengan satu project specification lengkap dan satu foto nyata.
- Dokumentasikan bahwa preview Phase 6E tidak mengandung audio dan bukan hasil
  render MP4.

### P2 — Satu sumber palette

Hilangkan ketidaksinkronan antara `palette` legacy dan `palette_details`, atau
validasi/migrasikan keduanya agar sumber warna konsisten.

## Verdict

**DASAR PHASE 6A-6E ADA DAN TES OTOMATIS LULUS, TETAPI PIPELINE PRODUKSI BELUM
LENGKAP.** Renderer demo Phase 6A tidak menerima output specification 6C-6E.
Preview callout Phase 6E adalah preview frontend saja; playback desktop dengan
specification yang valid belum dibuktikan pada audit ini. Prioritas sebelum
menganggap end-to-end siap adalah integrasi specification-to-renderer, persistensi
aset, dan klarifikasi arti rentang frame entrance.

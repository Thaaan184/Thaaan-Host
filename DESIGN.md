# Design System: Obsidian Studio Workspace (Thaaan Host v1.3.1)

Dokumen ini menjadi acuan visual tunggal untuk `Thaaan Host` berbasis **100% Pure-Rust Native** (`winit` + `softbuffer` + `tiny-skia` + `ab_glyph`) dengan bahasa desain terinspirasi `style.ai.id`: latar obsidian gelap dengan toggle Dark/Light langsung, kapsul navigasi mengambang, kontras tombol monokrom hitam-putih, garis tepi `1px` halus, dan tata letak **2-Pane Studio Workspace** (`920 × 520` logis, min `820 × 460`).

- **Mode:** Operate (alat audio harian untuk mengatur rantai plugin VST2/VST3 pada jalur insert Voicemeeter Banana/Potato atau PipeWire/JACK)
- **Brand Mark:** Machined Split-T (`installer/icon.svg`, `installer/icon.ico`, `assets/icons/32x32.png` di dalam kapsul header)
- **Persistensi Tema:** Disimpan sebagai `theme` (`"dark"` / `"light"`) pada `config.json` (default `"dark"`), sekaligus menyinkronkan warna titlebar DWM Windows.

## Palet Warna (Dark Obsidian Default & Light Slate)

| Token | Dark Obsidian | Light Slate | Peran |
|---|---|---|---|
| `canvas` | `#09090B` | `#F4F5F8` | Latar jendela utama |
| `surface` | `#111115` | `#FFFFFF` | Panel workspace kanan dan kartu kanal tak aktif |
| `elevated` | `#17171D` | `#FFFFFF` | Kapsul navigasi mengambang, kartu kanal aktif, drawer, modal |
| `recessed` | `#0C0C0F` | `#ECEFF4` | Bar meter, kontrol segmen, kolom cari, kartu plugin |
| `hover` | `#1E1E26` | `#E9ECF2` | Status hover tombol dan kartu |
| `pill_active` | `#272731` | `#FFFFFF` | Pill segmen aktif pada filter format, bahasa, dan tema |
| `border_subtle` | `white @ 8%` | `slate @ 9%` | Garis hairline `1px` pemisah permukaan |
| `border_strong` | `white @ 16%` | `slate @ 20%` | Border hover, fokus input, kartu kanal terpilih |
| `text_primary` | `#FAFAFA` | `#09090B` | Judul kanal, nama plugin, tombol aktif |
| `text_secondary` | `#A1A1AA` | `#475569` | Teks pendukung, label sekunder |
| `text_muted` | `#71717A` | `#64748B` | Label nonaktif dan angka sumbu |
| `cta_bg` / `cta_fg` | `#FFFFFF` / `#09090B` | `#09090B` / `#FFFFFF` | CTA monokrom utama (`Setup`, `INSERT` aktif, `Add Plugin`) |
| `ok` | `#22C55E` / `#4ADE80` | `#16A34A` / `#15803D` | Dot koneksi hidup, `MONO`/`A1`/`B1`, meter `< -6 dB` |
| `sky` | `#38BDF8` | `#0284C7` / `#0369A1` | Badge format `VST3` |
| `amber` | `#F59E0B` / `#FBBF24` | `#D97706` / `#B45309` | Toggle `SLEEP`, LED plugin aktif, peringatan |
| `clip` | `#EF4444` / `#FCA5A5` | `#DC2626` / `#B91C1C` | `MUTE`, `Bypass` aktif, error, meter `>= -0.5 dB` |

## Tipografi & Rendering

- **Windows:** `Segoe UI` (Regular), `Segoe UI Semibold` (`seguisb.ttf`), `Segoe UI Bold` (`segoeuib.ttf`), `Cascadia Mono` (fallback `Consolas`).
- **Linux:** `Noto Sans` (Regular/Medium/Bold) / `DejaVu Sans` dan `Noto Sans Mono` / `DejaVu Sans Mono`.
- **Peningkatan Renderer:** Kerning pasangan huruf (`scaled.kern`), perataan vertikal berbasis *cap-height* huruf `'H'`, *tracking* ketat (`-0.15` hingga `-0.35 px`) untuk heading, serta koreksi gamma cakupan glif (`0.76` teks terang di gelap, `0.92` teks gelap di terang).
- **Skala tetap:** Judul strip aktif `19 px` Bold, judul modal `14-17 px` Bold, judul kanal rail `13.5 px` SemiBold, nama plugin `13 px` SemiBold, pill aksi `11-11.5 px` SemiBold, telemetri & tag mono `8.5-10.5 px`.
- **Ikon Vektor:** Seluruh ikon (`Sun`, `Moon`, `Search`, `Plus`, `Close`, `ChevronUp`, `ChevronDown`, `Sliders`, `Folder`, `Check`) digambar dengan garis bulat (`LineCap::Round`) tanpa glif Unicode.

## Arsitektur 2-Pane (`920 × 520` logis)

- **Floating Capsule Header (`62 px`):**
  - Kapsul kiri (`h = 38 px`, `r = 19 px`, bayangan halus + specular hairline atas): `[Ikon Split-T 18px] Thaaan Host | ASIO | VM | Toggle Dark/Light`.
  - Kapsul kanan (`h = 34 px`, `r = 17 px`): `Startup`, `Scan`, `Bypass`, dan CTA monokrom **`Setup`**.
- **Left Channel Rail (`w = 256 px`):** Tiga kartu kanal bertumpuk (`1-2`, `3-4`, `5-6`, `r = 14 px`). Setiap kartu menampilkan badge kanal, nama, pill **`INSERT`** monokrom + dot emerald, meter `IN`/`OUT` ramping `6 px`, jumlah plugin, serta chip status aktif (`A1`, `B1`, `MUTE`, `SLEEP`).
- **Right Active Workspace (`r = 14 px`):**
  - Header strip aktif + kapsul segmen **`MONO | A1 | B1 | MUTE | SLEEP`**.
  - Bar meter stereo presisi (`IN`/`OUT`, `7 px`, tick `-24 / -12 / -6 dB`, peak hold, angka dB / `SLEEP`).
  - Toolbar rantai plugin (`Plugin Chain [N]` dan `Add Plugin` / `Close`).
  - Kartu plugin satu baris (`h = 50 px`, `r = 10 px`): LED bypass, nama, badge `VST3`/`VST2`, tombol **`Open UI`**, tombol urutan naik/turun kondisional, dan tombol hapus.
  - Browser plugin inline 2 kolom dengan kolom pencarian + kapsul filter **`All | VST3 | VST2`** berpenghitung angka tabular.
- **Minimal Footer (`34 px`):** Tombol `Folders (N)` (membuka drawer mengambang), toggle bahasa cepat `ID | EN`, dan penghitung plugin.
- **Guided Onboarding 4 Langkah (`540 × 410 px`, `r = 16 px`):** Mengikuti token `ThemePalette` penuh (Dark & Light) dengan logika `Patch.Insert[0..5]` yang aman tanpa mengubah EQ/Gain/Comp/Gate/routing pengguna.

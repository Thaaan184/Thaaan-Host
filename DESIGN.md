# Design System: Industrial Hardware Rack (Thaaan Host v1.3.0)

Dokumen ini menjadi acuan visual tunggal untuk `Thaaan Host` berbasis **100% Pure-Rust Native** (`winit` + `softbuffer` + `tiny-skia` + `ab_glyph`) tanpa WebView2, Chromium, ataupun Node.js.

- **Mode:** Operate (alat audio harian untuk mengatur rantai plugin VST2/VST3 pada jalur insert Voicemeeter Banana/Potato atau PipeWire/JACK)
- **Dials:** `ENERGY 1` / `RHYTHM 1` / `MOTION 1`
- **Brand Mark:** Machined Split-T (`installer/icon.svg`, `installer/icon.ico`, 7 resolusi `16px-256px` transparan)

## Palet Warna

| Token | Hex | Peran | Kontras |
|---|---|---|---|
| `bg-canvas` | `#141517` | Latar utama jendela | Dasar gelap matte |
| `bg-surface` | `#1D1F23` | Panel strip, topbar, footer, modal | Pemisah permukaan tanpa glow |
| `bg-recessed` | `#101113` | Strip telemetri, slot plugin, input, kontrol nonaktif | Kedalaman panel hardware |
| `border-subtle` | `#2C3037` | Garis tepi `1px` dan hairline pemisah | Tegas tanpa noise visual |
| `text-primary` | `#EAECEF` | Judul, nama strip, nama plugin, tombol aktif | `> 13:1` |
| `text-secondary` | `#9AA1AC` | Label kanal, `IN`/`OUT`, teks panduan | `>= 6.3:1` |
| `text-muted` | `#858D9B` | Status nonaktif dan label sekunder | `>= 5.6:1` |
| `accent-amber` | `#E59538` | Tombol `INSERT` aktif, LED plugin, tombol utama onboarding | `7.56:1` terhadap `#141517` |
| `signal-ok` | `#2FB36D` | Dot koneksi hidup, `MONO`/`A1`/`B1`, meter `< -6 dB` | Konvensi audio sehat |
| `signal-clip` | `#E5484D` | `MUTE`, `Bypass` aktif, error, meter `>= -0.5 dB` | Peringatan instan |

## Tipografi

- **Windows:** `Segoe UI` (regular/bold) dan `Cascadia Mono` (fallback `Consolas`).
- **Linux:** `DejaVu Sans` / `Noto Sans` dan `DejaVu Sans Mono` / `Noto Sans Mono`.
- **Skala tetap:** `h1` `13 px`, judul strip `13 px`, nama plugin `12 px`, kontrol dan telemetri `11 px`, tag format/koordinat `9.5-10 px`.

## Arsitektur Layar & Interaksi

- **Topbar (`44 px`):** Judul `Thaaan Host`, strip telemetri terpadu (`48kHz · 512 · 4.0% | Banana`), dan kontrol singkat (`Startup`, `Setup`, `Scan`, `Bypass`).
- **Tiga kolom strip (`1-2`, `3-4`, `5-6`):**
  - Header ringkas + tombol fokus amber **`INSERT`**.
  - Segmented routing bar 5 bagian: `MONO | A1 | B1 | MUTE | SLEEP` (toggle **Auto-Sleep DSP** independen per strip: misal Input 1 always-on, Input 2/3 tidur setelah 3 detik hening).
  - Meter `IN` / `OUT` flush dengan ticks `-24/-12/-6 dB`, `--` saat hening, dan label `SLEEP` saat DSP strip tertidur.
  - Kartu plugin (`LED`, nama, tag `VST2`/`VST3`, `UI`, conditional `↑`/`↓` saat slot > 1, `×`).
- **Guided Onboarding 4 Langkah (Bilingual EN / ID):**
  - Muncul otomatis saat pertama kali dibuka (`!onboarding_done`) atau lewat tombol `Setup`.
  - Langkah 1: Pilih bahasa (`Bahasa Indonesia` / `English`).
  - Langkah 2: Cek status Voicemeeter/PipeWire & konflik host ASIO (`Buka Voicemeeter` + `Cek Ulang`).
  - Langkah 3: Pilih garis input (`1-2`, `3-4`, `5-6`) + tombol **`Sambungkan Otomatis` / `Connect Automatically`** (hanya menyentuh `Patch.Insert[0..5]`, EQ/Gain/Comp/Gate/routing aman).
  - Langkah 4: Folder VST3 (`Open Folder` / `Scan Again`) + toggle `Startup` di system tray.
- **Destroy-on-Tray:** Menutup jendela (`X`) menghancurkan window, pixel buffer, dan glyph cache sepenuhnya (`0%` UI CPU) serta memanggil `K32EmptyWorkingSet` di Windows.

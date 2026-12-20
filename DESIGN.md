# Design System: Industrial Hardware Rack (Thaaan Host)

Dokumen ini menjadi acuan visual tunggal untuk `Thaaan Host` agar konsisten dengan `Thaaan Amp` (`VST3-Extention`).

- **Mode:** Operate (alat audio harian untuk mengatur rantai plugin VST2/VST3 pada jalur insert Voicemeeter Banana)
- **Dials:** `ENERGY 1` / `RHYTHM 1` / `MOTION 1`

## Palet Warna

| Token | Hex | Peran |
|---|---|---|
| `bg-canvas` | `#141517` | Background utama jendela |
| `bg-surface` | `#1D1F23` | Panel strip dan kartu slot plugin |
| `bg-recessed` | `#101113` | Latar meter sinyal, input pencarian, dan status terbenam |
| `border-subtle` | `#2C3037` | Garis tepi 1 px yang tegas tanpa bayangan berat |
| `text-primary` | `#EAECEF` | Nama strip, nama plugin, nilai aktif |
| `text-secondary` | `#9AA1AC` | Label sekunder (`ASIO`, `VM`, path plugin) |
| `text-muted` | `#6C737F` | Status nonaktif / bypass |
| `accent-amber` | `#E59538` | Status `INSERT` aktif, focus ring keyboard, LED aktif |
| `signal-ok` | `#2FB36D` | Terhubung, meter level sehat (`< -6 dB`) |
| `signal-warn` | `#E59538` | Meter level tinggi (`-6 dB` sampai `0 dB`) |
| `signal-clip` | `#E5484D` | Clipping (`>= 0 dB`) atau error/terputus |

## Tipografi

- **Font UI:** `Segoe UI`, system-ui, sans-serif.
- **Angka:** `tabular-nums` / monospace (`Cascadia Mono`, `Consolas`, monospace) untuk sample rate, buffer size, CPU, xrun, dan level dB.
- **Skala tetap:** Header wordmark `14 px`, judul strip `12 px`, nama plugin `12 px`, badge `VST2`/`VST3` `10 px`, label teknis `11 px`.

## Tata Letak & Kontrol

- **Ukuran jendela utama:** `980 x 620` (min `860 x 540`) agar tiga kolom strip (`Strip 1`, `Strip 2`, `Strip 3`) tampil sejajar tanpa scroll horizontal.
- **Top bar:** Wordmark `THAAAN HOST`, status ASIO (`48 kHz`, buffer, CPU, xrun), status Voicemeeter Remote, tombol `Scan Plugins`, dan `Bypass All`.
- **Kolom Strip:** Nama live dari Voicemeeter, tombol `INSERT`, pill `MONO` / `A1` / `B1` / `MUTE`, meter Canvas 2D 60 fps (`IN` / `OUT`), daftar slot plugin dengan badge format, LED bypass, tombol `UI`, tombol urutan naik/turun, tombol hapus, empty state, dan browser `+ Add Plugin` inline.
- **Radius:** Panel `6 px`, tombol/input `4 px`, indikator LED bulat.
- **Aksesibilitas:** Semua kontrol dapat dipakai lewat keyboard dengan focus ring `#E59538` dan kontras minimum WCAG AA.

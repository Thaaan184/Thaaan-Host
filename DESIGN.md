# Design System: Industrial Hardware Rack (Thaaan Host)

Dokumen ini menjadi acuan visual tunggal untuk `Thaaan Host` agar konsisten dengan `Thaaan Amp` (`VST3-Extention`).

- **Mode:** Operate (alat audio harian untuk mengatur rantai plugin VST2/VST3 pada jalur insert Voicemeeter Banana)
- **Dials:** `ENERGY 1` / `RHYTHM 1` / `MOTION 1`
- **Design Read:** Windows desktop VST2/VST3 insert host for Voicemeeter Banana users, in an Industrial Hardware Rack style, dial `ENERGY 1 / RHYTHM 1 / MOTION 1`.

## Palet Warna

| Token | Hex | Peran | Alasan |
|---|---|---|---|
| `bg-canvas` | `#141517` | Latar utama jendela | Mengurangi silau saat berdampingan dengan Voicemeeter Banana |
| `bg-surface` | `#1D1F23` | Panel strip, topbar, dan footer | Memisahkan permukaan rak tanpa bayangan mengambang |
| `bg-recessed` | `#101113` | Strip telemetri, input, dan kontrol nonaktif | Meniru kedalaman slot panel hardware |
| `border-subtle` | `#2C3037` | Garis tepi `1px` dan hairline pemisah | Pemisah tegas tanpa efek glow |
| `text-primary` | `#EAECEF` | Nama strip, nama plugin, tombol aktif | Kontras `> 13:1` terhadap `#141517` |
| `text-secondary` | `#9AA1AC` | Label kanal, `IN`/`OUT`, path folder | Kontras `> 5.5:1` (WCAG AA) |
| `text-muted` | `#858D9B` | Status nonaktif dan label sekunder | Kontras `>= 4.5:1` terhadap `#101113` dan `#1D1F23` |
| `accent-amber` | `#E59538` | Tombol `INSERT` aktif, LED plugin aktif, focus ring | Satu aksen utama untuk jalur audio aktif |
| `signal-ok` | `#2FB36D` | Dot koneksi hidup, toggle `MONO`/`A1`/`B1`, meter `< -6 dB` | Konvensi status sinyal audio sehat |
| `signal-clip` | `#E5484D` | `MUTE`, `Bypass` aktif, error, `xrun > 0`, meter `>= -0.5 dB` | Peringatan instan tanpa teks panjang |

## Tipografi

- **Font UI:** `Segoe UI`, system-ui, sans-serif (native Windows, ringan tanpa web font eksternal).
- **Angka & koordinat:** `Cascadia Mono`, `Consolas`, monospace dengan `tabular-nums` khusus untuk telemetri (`48kHz`, `512`, `5.5%`), level dB, tag format `VST2`/`VST3`, dan koordinat kanal (`1-2`, `3-4`, `5-6`) agar nilai tidak bergeser saat berubah.
- **Skala tetap:** `h1` `13 px` (semibold, tracking `0.02em`), nama strip `13 px`, nama plugin `12 px`, kontrol dan telemetri `11 px`, tag format/koordinat `10 px`.

## Tata Letak & Komposisi (Anti-Clutter)

- **Jendela utama:** `980 x 620` (min `860 x 540`, responsif turun ke `<= 780 px` tanpa horizontal overflow).
- **Topbar (`44 px`):** `<h1>Thaaan Host</h1>` tanpa dot dekoratif di kiri, satu strip telemetri terpadu (`ASIO` + `VM`) di tengah, serta kontrol singkat (`Startup`, `Setup`, `Scan`, `Bypass`) di kanan.
- **Dialog `Setup` (native `<dialog>`):** Dibuka lewat tombol `Setup` di topbar (border amber tipis saat VM/ASIO terputus). Memuat 3 pemeriksaan langsung (`Voicemeeter`, `Insert Virtual ASIO`, `VST3 Extensions` dengan tombol `Open Folder`), pilihan checkbox `Patch Insert Lines` (`1-2`, `3-4`, `5-6`) beserta nama device fisik, catatan keamanan bahwa EQ/Gain/Comp/Gate/bus routing tidak disentuh, dan tombol utama amber **`Auto-Integrate`**.
- **Tiga kolom strip (`1-2`, `3-4`, `5-6`):** Header ringkas dengan tombol fokus **`INSERT`** (solid amber saat aktif, recessed saat mati), satu segmented bar `MONO | A1 | B1 | MUTE`, meter `IN` / `OUT` flush dengan hairline (menampilkan `--` saat hening), daftar slot plugin tanpa border badge berlebihan, dan tombol `↑` / `↓` hanya muncul saat jumlah plugin lebih dari satu.
- **Footer (`32 px`):** Tombol `Folders (N)` untuk membuka drawer folder kustom (`Escape` untuk menutup), serta hitungan plugin (`14 plugins`).
- **Toast mengambang:** Posisi `fixed` di kanan bawah agar tidak mendorong tata letak (zero layout shift).
- **Radius:** Panel `6 px`, tombol/input/drawer `4 px`, LED bulat. Tanpa kapsul seragam di seluruh elemen.
- **Gerak (`MOTION 1`):** Hanya transisi hover/toggle `120 ms` (mati otomatis di bawah `prefers-reduced-motion: reduce`) dan render meter Canvas real-time.

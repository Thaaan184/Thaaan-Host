# Thaaan Host

Host plugin VST2 dan VST3 ringan berbasis Rust serta Tauri v2 untuk Windows 64-bit yang menggantikan Light Host sebagai pengolah jalur *insert* `Voicemeeter Insert Virtual ASIO` agar mikrofon dan gitar Anda dapat memakai rantai plugin masing-masing tanpa menutup Voicemeeter Banana.

![Tampilan Thaaan Host](docs/assets/thaaan-host-ui.png)

## Fitur Utama

Tiga kolom strip pada jendela utama memetakan enam kanal *insert* pertama secara terpisah. Strip 1 menangani kanal `1-2` untuk mikrofon utama, sedangkan Strip 2 memakai kanal `3-4` untuk gitar dan Strip 3 tersedia pada kanal `5-6`. Jalurnya terpisah penuh.

- **Audio engine ASIO real-time:** Menghubungkan `Voicemeeter Insert Virtual ASIO` (`CLSID {368955AF-5482-4057-AB31-D094AF769772}`) melalui thread STA COM dengan prioritas MMCSS `Pro Audio` serta memakai *buffer* pra-alokasi agar tidak memicu alokasi memori di callback audio.
- **Dukungan VST2 dan VST3:** Pemindai memeriksa tabel ekspor PE64 sebelum memuat berkas `.dll` sehingga library sistem biasa tidak akan ikut termuat. Plugin VST3 model tunggal maupun terpisah dapat berjalan bersamaan bersama jendela editor native berbingkai gelap.
- **Jembatan Voicemeeter Remote:** Membaca label strip langsung dari `VoicemeeterRemote64.dll` serta menyediakan tombol cepat untuk `INSERT`, `MONO`, `A1`, `B1`, dan `MUTE`, lalu menampilkan status terputus yang jelas apabila Voicemeeter belum berjalan.
- **Penyimpanan otomatis dan system tray:** Susunan rantai plugin beserta data state internal akan disimpan di `%APPDATA%\ThaaanHost\config.json` memakai format base64. Menutup jendela utama akan menyembunyikan aplikasi tersebut ke *system tray* agar audio tetap aktif. Konfigurasinya aktif otomatis.

## Arsitektur Workspace

Kode sumber aplikasi ini dibagi menjadi empat paket terpisah agar bagian engine audio dan antarmuka pengguna dapat dirawat secara mandiri tanpa saling mengganggu.

| Paket | Fungsi |
|---|---|
| `crates/asio-insert` | Klien COM `IASIO` untuk enam kanal insert pertama, konversi sampel `Int32LSB` sampai `Float32LSB`, dan meter puncak atomik. |
| `crates/plugin-host` | Pemindai PE64, loader VST2.4 dan VST3 COM, thread jendela editor Win32, serta rak tiga strip dengan `try_lock()`. |
| `crates/vm-bridge` | Pembungkus `libloading` untuk `VoicemeeterRemote64.dll` yang tetap aman saat DLL tidak tersedia. |
| `src-tauri` dan `ui` | Shell Tauri v2, menu *system tray*, dan antarmuka Industrial Hardware Rack berbasis TypeScript serta Vite. |

## Pemasangan dan Pemakaian

1. Unduh berkas `Thaaan-Host-v1.0.0-win64.zip` lalu ekstrak isinya ke folder permanen seperti `D:\App\Thaaan Host\`.
2. Pastikan Voicemeeter Banana sudah aktif dan Light Host sudah ditutup agar slot tunggal `Voicemeeter Insert Virtual ASIO` dapat diambil alih.
3. Jalankan `ThaaanHost.exe`, lalu tekan `Scan Plugins` jika Anda menambah folder VST kustom di bar bawah.

Indikator `ASIO ON` akan menyala hijau bersama bacaan *sample rate*, ukuran *buffer*, beban CPU, dan jumlah *xrun*. Setelah itu, aktifkan `Patch Insert` pada kanal yang Anda inginkan melalui tombol `INSERT` di header setiap strip. Status itu tersimpan otomatis.

## Membangun dari Sumber

Pastikan Node.js dan Rust toolchain target `x86_64-pc-windows-msvc` sudah terpasang di perangkat Anda. Bangun antarmuka Vite lebih dahulu agar berkas `ui/dist` ikut tertanam ke dalam biner Rust melalui fitur `custom-protocol`:

```powershell
cargo test --workspace
Set-Location ui
npm install
npm run build
Set-Location ..
cargo build --release
```

Biner itu akan tersimpan di `target\release\ThaaanHost.exe`. Pengujian otomatis mencakup pemetaan kanal serta konversi sampel pada `asio-insert`. Pengujian lainnya memeriksa integrasi `rnnoise_stereo.dll` bersama `ThaaanAmp.vst3` pada `plugin-host` dan polling baca-saja pada `vm-bridge`. Semua tes itu berjalan luring.

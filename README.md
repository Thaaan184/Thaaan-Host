# Thaaan Host

Host plugin VST2 dan VST3 ringan berbasis Rust serta Tauri v2 untuk Windows 64-bit yang menggantikan Light Host sebagai pengolah jalur *insert* `Voicemeeter Insert Virtual ASIO` agar mikrofon dan gitar Anda dapat memakai rantai plugin masing-masing tanpa menutup Voicemeeter Banana.

![Tampilan Thaaan Host](docs/assets/thaaan-host-ui.png)

## Fitur Utama

Tiga kolom strip pada jendela utama memetakan enam kanal *insert* pertama secara terpisah. Strip 1 menangani kanal `1-2` untuk mikrofon utama, sedangkan Strip 2 memakai kanal `3-4` untuk gitar dan Strip 3 tersedia pada kanal `5-6`. Jalurnya terpisah penuh.

- **Audio engine ASIO otomatis:** Menghubungkan `Voicemeeter Insert Virtual ASIO` (`CLSID {368955AF-5482-4057-AB31-D094AF769772}`) melalui thread STA COM dengan prioritas MMCSS `Pro Audio`. Engine itu menunggu Voicemeeter aktif, lalu menyambung ulang jika callback berhenti selama tiga detik.
- **Dukungan VST2 dan VST3 penuh:** Pemindai memeriksa tabel ekspor PE64 sebelum memuat berkas `.dll` agar library sistem biasa tidak ikut termuat. Perubahan parameter GUI VST3 akan diteruskan lewat `IParameterChanges` sehingga knob dan preset langsung bekerja.
- **Jembatan Voicemeeter Remote:** Membaca label strip langsung dari `VoicemeeterRemote64.dll` serta menyediakan tombol cepat `INSERT`, `MONO`, `A1`, `B1`, dan `MUTE`. Mengklik indikator `VM Off` akan langsung membuka Voicemeeter.
- **Autostart mengikuti Voicemeeter Banana:** Opsi `Startup` pada topbar membuat shortcut `Thaaan Host.lnk` (`--tray`) di folder `Startup` Windows tepat di samping Voicemeeter. Menutup jendela utama itu akan menyimpan state plugin lalu menyembunyikannya ke *system tray*. Audio tetap hidup.

## Arsitektur Workspace

Kode sumber aplikasi ini dibagi menjadi empat paket terpisah agar bagian engine audio dan antarmuka pengguna dapat dirawat secara mandiri tanpa saling mengganggu.

| Paket | Fungsi |
|---|---|
| `crates/asio-insert` | Klien COM `IASIO` untuk enam kanal insert pertama, watchdog Voicemeeter, deteksi stall tiga detik, dan meter puncak atomik. |
| `crates/plugin-host` | Pemindai PE64, loader VST2.4 dan VST3 COM dengan `IParameterChanges`, thread editor Win32 ber-COM, serta rak tiga strip. |
| `crates/vm-bridge` | Pembungkus `libloading` untuk `VoicemeeterRemote64.dll` yang tetap aman saat DLL tidak tersedia. |
| `src-tauri` dan `ui` | Shell Tauri v2, pengelola shortcut folder `Startup`, single-instance guard, menu tray, dan UI Industrial Hardware Rack. |

## Pemasangan dan Pemakaian

1. Unduh berkas `Thaaan-Host-v1.1.0-win64.zip` lalu ekstrak isinya ke folder permanen seperti `D:\App\Thaaan Host\`.
2. Pastikan Voicemeeter Banana sudah aktif dan Light Host sudah ditutup agar slot tunggal `Voicemeeter Insert Virtual ASIO` dapat diambil alih.
3. Jalankan `ThaaanHost.exe`, lalu nyalakan tombol `Startup` agar aplikasi ikut berjalan otomatis di *system tray* bersama Voicemeeter saat Windows mulai.

Strip telemetri di tengah topbar menampilkan *sample rate*, ukuran *buffer*, beban CPU, dan status koneksi Voicemeeter. Tekan tombol `Folders` pada bar bawah untuk menambah atau menghapus direktori VST kustom tanpa memenuhi layar utama. Statusnya tersimpan otomatis.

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

Biner itu akan tersimpan di `target\release\ThaaanHost.exe`. Pengujian otomatis mencakup pemetaan kanal serta konversi sampel pada `asio-insert`. Pengujian lainnya memeriksa pengiriman parameter `ThaaanAmp.vst3` pada `plugin-host` dan pembuatan shortcut `.lnk` pada `src-tauri`, sedangkan `vm-bridge` menguji polling baca-saja. Semua tes itu berjalan luring.

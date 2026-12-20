# Thaaan Host

Host plugin VST2 dan VST3 ringan berbasis Rust dan Tauri v2 untuk Windows 10/11 64-bit. Aplikasi ini menghubungkan jalur `Voicemeeter Insert Virtual ASIO` agar setiap strip input di Voicemeeter Banana maupun Potato dapat menjalankan rantai efeknya sendiri tanpa harus membuka DAW.

![Tampilan Thaaan Host](docs/assets/thaaan-host-ui.png)

## Prasyarat

Sebelum memulai pemasangan, pastikan perangkat Anda memenuhi beberapa kebutuhan dasar berikut:

- Sistem operasi Windows 10 atau Windows 11 arsitektur 64-bit.
- **Voicemeeter Banana** atau **Voicemeeter Potato** sudah terpasang. Edisi Voicemeeter Standard belum menyertakan driver `Voicemeeter Insert Virtual ASIO`.
- Tutup host ASIO insert lain yang mungkin sedang berjalan (misalnya Light Host, Cantabile, Carla, atau LiveProfessor), karena driver insert Voicemeeter hanya menerima satu koneksi aktif dalam satu waktu.

## Langkah 1: Instalasi Thaaan Host

Unduh paket rilis terbaru dari halaman [Releases](https://github.com/Thaaan184/Thaaan-Host/releases) sesuai kebutuhan pemasangan Anda.

| Berkas | Cara Pakai | Keterangan |
|---|---|---|
| `Thaaan-Host-v1.2.1-x64-setup.exe` | Jalankan wizard instalasi | Pilihan paling praktis. Terpasang per pengguna tanpa hak administrator dan muncul di Start Menu. |
| `Thaaan-Host-v1.2.1-x64.msi` | Jalankan Windows Installer | Cocok untuk pemasangan tingkat sistem atau pengelolaan paket standar Windows. |
| `Thaaan-Host-v1.2.1-win64-portable.zip` | Ekstrak ke folder permanen lalu jalankan `ThaaanHost.exe` | Tidak menulis entri instalasi ke Windows. Hindari mengekstrak ke folder sementara. |

Setelah aplikasi terbuka, jendela utama akan menampilkan tiga strip kanal insert (`1-2`, `3-4`, dan `5-6`). Pengaturan dan state plugin tersimpan otomatis di `%APPDATA%\ThaaanHost\config.json`.

## Langkah 2: Auto-Integrate Voicemeeter

Anda tidak perlu mengklik patch insert satu per satu di menu Voicemeeter. Fitur `Setup` di Thaaan Host memeriksa kondisi koneksi secara langsung lalu mengaktifkan jalur tersebut untuk Anda.

1. Pastikan perangkat input fisik (mikrofon, line-in gitar, atau audio interface) sudah dipilih pada strip Voicemeeter Banana atau Potato Anda.
2. Di pojok kanan atas Thaaan Host, klik tombol **Setup**. Tombol ini diberi garis tepi amber ketika Voicemeeter atau ASIO belum tersambung.
3. Periksa tiga baris diagnostik di bagian atas dialog:
   - **Voicemeeter:** Menampilkan status instalasi dan edisi aktif (`Banana` atau `Potato`), termasuk tombol **Launch** bila aplikasi belum dibuka.
   - **Insert Virtual ASIO:** Memeriksa kesiapan driver dan segera memunculkan peringatan bila ada host lain yang masih menahan kunci tunggal ASIO.
   - **VST3 Extensions:** Menampilkan jalur standar `C:\Program Files\Common Files\VST3` serta status keberadaan plugin `Thaaan Amp`.
4. Pada daftar **Patch Insert Lines**, centang strip input (`1-2`, `3-4`, atau `5-6`) yang ingin dilewatkan melalui rantai plugin. Aplikasi otomatis memberi centang awal pada strip yang sudah memiliki perangkat input atau plugin terpasang.
5. Klik tombol amber **Auto-Integrate**.

> **Jaminan keamanan setelan pengguna:** Proses Auto-Integrate hanya mengubah parameter `Patch.Insert[0..5]` di Voicemeeter sehingga pengaturan EQ, Gain, Comp, Gate, Mono, Mute, maupun routing bus (`A1`, `A2`, `A3`, `B1`, `B2`) milik Anda tetap utuh.

Jika proses berhasil, baris hasil di bagian bawah dialog langsung menampilkan edisi Voicemeeter, *sample rate*, ukuran *buffer*, dan kanal insert yang aktif sehingga Anda tidak perlu menebak status koneksi lagi. Anda juga dapat memeriksa hasilnya melalui `Menu -> System Settings / Options` di Voicemeeter untuk melihat tombol `in #1`, `in #2`, atau `in #3` menyala.

## Langkah 3: Menambah Extension dan Plugin (VST3 / VST2)

Thaaan Host memindai tiga folder plugin standar Windows secara otomatis:

- `C:\Program Files\Common Files\VST3`
- `C:\Program Files\VstPlugins`
- `C:\Program Files\Steinberg\VstPlugins`

Ikuti urutan ini untuk menambahkan plugin atau extension baru seperti **Thaaan Amp**:

1. **Pasang extension VST3:**
   - Untuk [Thaaan Amp](https://github.com/Thaaan184/VST3-Extention/releases), jalankan installer `Thaaan-Amp-v1.1.1-x64-setup.exe` agar berkas langsung terpasang ke `C:\Program Files\Common Files\VST3\ThaaanAmp.vst3\`.
   - Untuk plugin portabel berbentuk `.vst3` lainnya, buka dialog **Setup** di Thaaan Host, tekan **Open Folder** pada baris `VST3 Extensions`, lalu salin folder atau berkas `.vst3` tersebut ke direktori yang terbuka.
2. **Tambahkan folder kustom (opsional untuk VST2/VST3 di lokasi lain):**
   - Klik **Folders (N)** di bar bawah sebelah kiri untuk membuka panel folder.
   - Masukkan jalur direktori (misalnya `D:\VST`) lalu tekan **Add**. Pemindai hanya memuat berkas DLL 64-bit yang mengekspor simbol `VSTPluginMain` atau `main`, sehingga DLL sistem Windows di lokasi yang sama tetap dilewati.
3. **Muat plugin ke strip:**
   - Klik tombol **Scan** di topbar agar daftar plugin diperbarui.
   - Pada strip yang diinginkan, tekan **+ Plugin**, cari nama plugin, lalu klik untuk memasangnya.
   - Tekan **UI** pada kartu plugin untuk membuka antarmuka pengaturan parameter. Setiap perubahan knob disimpan otomatis saat jendela editor plugin atau aplikasi ditutup.
   - Pastikan tombol **INSERT** pada header strip menyala amber agar audio melewati plugin tersebut.

## Langkah 4: Auto-Startup dan System Tray

Agar plugin langsung bekerja tanpa perlu dibuka manual setiap kali menyalakan komputer, aktifkan mode *startup* di latar belakang.

1. Klik tombol **Startup** di topbar (atau klik kanan ikon Thaaan Host di *system tray* lalu centang **System Tray (Run at Startup)**).
2. Aplikasi membuat shortcut `Thaaan Host.lnk` berargumen `--tray` di folder Startup pengguna (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\`). Tidak perlu hak admin.
3. Menekan tombol silang (`X`) pada jendela utama hanya menyembunyikan tampilan ke *system tray* sambil menyimpan konfigurasi agar jalur audio tetap berjalan tanpa terputus. Untuk menutup aplikasi sepenuhnya, klik kanan ikon di *system tray* lalu pilih **Quit**.

## Troubleshooting Cepat

| Gejala | Penyebab Umum | Solusi |
|---|---|---|
| Suara terdengar normal namun efek plugin tidak masuk | Garis *insert* strip masih mati atau plugin di-*bypass* | Buka **Setup** lalu jalankan **Auto-Integrate**, atau nyalakan tombol **INSERT** di header strip. Pastikan tombol **Bypass** di topbar mati. |
| Status `ASIO Off` padahal Voicemeeter aktif | Host insert lain masih memegang driver tunggal | Tutup Light Host, Cantabile, Carla, atau DAW lain yang memakai `Voicemeeter Insert Virtual ASIO`, lalu tekan indikator `ASIO Off` untuk menyambung ulang. |
| Dialog Setup menampilkan `STANDARD` | Edisi Voicemeeter yang dipakai tidak mendukung jalur insert | Pasang Voicemeeter Banana atau Potato dari situs VB-Audio. |
| Plugin `.dll` tidak muncul setelah **Scan** | Plugin berarsitektur 32-bit atau belum masuk daftar folder | Thaaan Host hanya mendukung plugin 64-bit. Tambahkan folder yang benar melalui **Folders (N)** di bar bawah lalu klik **Scan**. |
| Terdengar bunyi putus-putus (`xrun` naik) | Ukuran *buffer* terlalu kecil untuk beban plugin | Naikkan *buffer* WDM/ASIO di `Menu -> System Settings / Options` pada Voicemeeter (misalnya dari `256` ke `512`). |

## Arsitektur Proyek

| Paket | Tanggung Jawab |
|---|---|
| `crates/asio-insert` | Klien COM `IASIO` enam kanal pada thread STA berprioritas MMCSS `Pro Audio`, watchdog Voicemeeter, deteksi stall tiga detik, dan peak meter atomik. |
| `crates/plugin-host` | Pemindai PE64, loader VST2.4 dan VST3 COM dengan `IParameterChanges`, thread editor Win32 ber-COM, serta rak tiga strip. |
| `crates/vm-bridge` | Pembungkus dinamis `VoicemeeterRemote64.dll` termasuk fungsi `set_patch_inserts_only` yang mengisolasi penulisan hanya pada `Patch.Insert[0..5]`. |
| `src-tauri` dan `ui` | Shell Tauri v2, shortcut folder Startup, deteksi konflik proses ASIO, menu tray, dialog native `<dialog>` Setup, dan UI Industrial Hardware Rack. |

## Build dari Sumber

Pasang Node.js serta Rust toolchain target `x86_64-pc-windows-msvc`, lalu jalankan perintah berikut dari root repositori:

```powershell
Set-Location ui
npm install
npm run build
Set-Location ..
cargo test --workspace
npx --yes @tauri-apps/cli@2 build --bundles nsis,msi
```

Biner dan installer keluaran akan tersimpan di `target\release\ThaaanHost.exe`, `target\release\bundle\nsis\`, serta `target\release\bundle\msi\`.

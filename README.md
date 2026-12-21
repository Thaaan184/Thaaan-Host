<p align="center">
  <img src="installer/icon.svg" alt="Logo Thaaan Host" width="56" height="56" />
</p>

<h1 align="center">Thaaan Host</h1>

<p align="center">
  Host plugin VST2 dan VST3 <em>real-time</em> yang ringan untuk memproses mikrofon dan instrumen langsung di jalur mixer harian Anda.
</p>

<p align="center">
  <a href="https://github.com/Thaaan184/Thaaan-Host/releases">Unduh Rilis Terbaru (v1.3.2)</a>
  &nbsp;&middot;&nbsp;
  <a href="#integrasi-ekosistem">Integrasi</a>
  &nbsp;&middot;&nbsp;
  <a href="#panduan-instalasi-dan-integrasi">Panduan Setup</a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/Thaaan184/VST3-Extention/releases">Thaaan Amp VST3</a>
</p>

![Antarmuka Thaaan Host](docs/assets/thaaan-host-ui.png)

## Tentang dan Tujuan Aplikasi

Banyak pengguna butuh efek audio *real-time* saat berbicara di Discord, melakukan *streaming*, merekam *podcast*, atau sekadar berlatih gitar. Membuka DAW besar tiap kali komputer menyala terasa berat dan memakan waktu. Mengubah setelan mixer yang sudah rapi pun sering membuat routing suara berantakan.

Thaaan Host hadir untuk menjembatani kebutuhan itu secara sederhana. Anda cukup menyambungkan jalur insert, menyusun plugin di tiap kanal, lalu menutup jendela ke *system tray*. Audio tetap mengalir senyap di latar belakang dengan pemakaian memori sekitar 5 MB saat standby.

## Integrasi Ekosistem

- **Voicemeeter Banana dan Potato (Windows 64-bit dan 32-bit):** Terhubung langsung lewat `Voicemeeter Insert Virtual ASIO` untuk tiga kanal stereo (`1-2`, `3-4`, `5-6`). Fitur sambung otomatis hanya menyalakan baris `Patch.Insert[0..5]`. Setelan EQ, Gain, Comp, Gate, serta arah output bawaan Anda tetap utuh.
- **PipeWire dan JACK (Linux 64-bit):** Terhubung secara *native* lewat lapisan `pipewire-jack` (`libjack.so.0`) dengan pemetaan port otomatis memakai `pw-link`.
- **Plugin VST2 dan VST3:** Mendukung rantai campuran VST2 maupun VST3 per kanal, lengkap dengan jendela editor asli tiap plugin dan penyimpanan preset otomatis. Aplikasi ini cocok dipasangkan dengan *noise suppression* (seperti RNNoise), EQ dan kompresor (seperti ReaPlugs), atau ampli gitar [Thaaan Amp](https://github.com/Thaaan184/VST3-Extention/releases).

## Fitur Utama

- **Ruang Kerja 2 Panel (Dark dan Light Mode):** Tiga kartu kanal di sisi kiri menampilkan status insert, meter langsung, dan jumlah plugin. Panel kanan menyediakan ruang lapang untuk mengatur urutan efek, serta mendukung perpindahan tema gelap dan terang langsung dari topbar.
- **Kontrol Routing dan Meter Langsung:** Kelola `INSERT`, `MONO`, `A1`, `B1`, dan `MUTE` langsung dari dalam aplikasi sambil memantau level sinyal `IN` dan `OUT`.
- **Auto-Sleep DSP Per Kanal (`SLEEP`):** Tiap kanal memiliki sakelar `SLEEP` mandiri. Bila input beserta ekor reverb atau delay hening selama tiga detik (`< -96,5 dBFS`), pemrosesan plugin di kanal itu dilewati untuk menghemat CPU lalu aktif kembali pada sampel pertama saat suara masuk.
- **Panduan Setup Interaktif 4 Langkah (ID dan EN):** Pengguna dapat memilih Bahasa Indonesia atau English sejak layar pertama. Panduan ini memeriksa kondisi mixer, menyambungkan jalur insert dalam satu klik, dan membantu memindai folder plugin.
- **Standby di System Tray dan Auto-Startup:** Menutup jendela memindahkan aplikasi ke *system tray* agar mikrofon dan gitar tidak terputus. Opsi *startup* juga tersedia supaya aplikasi siap bekerja tiap komputer dinyalakan.
- **Browser Plugin Dua Kolom:** Cari plugin lebih cepat memakai kolom pencarian instan dan filter format `All`, `VST3`, atau `VST2` lengkap dengan penghitung jumlahnya.

## Contoh Skenario Penggunaan

| Kanal | Sumber Input | Rantai Plugin | Saran `SLEEP` | Tujuan |
|---|---|---|---|---|
| `1-2` | Mikrofon utama | RNNoise, EQ atau kompresor vokal | Mati | Discord, rapat, *voice chat*, *streaming* |
| `3-4` | Gitar atau *line-in* | [Thaaan Amp](https://github.com/Thaaan184/VST3-Extention/releases) | Nyala | Latihan gitar dan *jamming* langsung |
| `5-6` | Input cadangan | Opsional sesuai kebutuhan | Nyala | Mikrofon kedua atau perangkat tambahan |

## Unduhan dan Persyaratan Sistem

Ambil berkas sesuai sistem operasi Anda di halaman [Releases](https://github.com/Thaaan184/Thaaan-Host/releases).

| Platform | Berkas | Keterangan |
|---|---|---|
| Windows 64-bit (Installer) | `Thaaan-Host-v1.3.2-win64-setup.exe` | Tanpa izin admin, langsung menawarkan pembukaan Panduan Setup. |
| Windows 64-bit (Portabel) | `Thaaan-Host-v1.3.2-win64-portable.zip` | Ekstrak ke folder permanen lalu jalankan `ThaaanHost.exe`. |
| Windows 32-bit (Installer) | `Thaaan-Host-v1.3.2-win32-setup.exe` | Untuk Windows 32-bit atau plugin VST2/VST3 32-bit (`x86-win`). |
| Windows 32-bit (Portabel) | `Thaaan-Host-v1.3.2-win32-portable.zip` | Mendukung `VoicemeeterRemote.dll` (`WOW6432Node`). |
| Linux 64-bit (Debian/Ubuntu) | `Thaaan-Host-v1.3.2-linux-x86_64.deb` | Terhubung ke PipeWire (`pipewire-jack`) atau JACK2. |
| Linux 64-bit (Portabel) | `Thaaan-Host-v1.3.2-linux-x86_64.tar.gz` | Jalankan `./install.sh` untuk memasang ke `~/.local/bin`. |

**Catatan kompatibilitas:**

- Di Windows, gunakan **Voicemeeter Banana** atau **Voicemeeter Potato**. Edisi Standard tidak menyediakan driver `Voicemeeter Insert Virtual ASIO`. Tutup juga host insert lain (seperti Light Host atau Cantabile) sebab driver itu hanya melayani satu aplikasi aktif pada satu waktu.
- Di Linux, Voicemeeter tidak tersedia karena bergantung pada driver kernel Windows. Thaaan Host terhubung langsung ke PipeWire melalui `pipewire-jack` (`libjack.so.0`) serta memakai plugin VST3 format `x86_64-linux`.

## Panduan Instalasi dan Integrasi

1. **Pasang aplikasi.** Jalankan installer sesuai sistem operasi Anda. Pada Windows, wizard instalasi menawarkan opsi langsung membuka Thaaan Host agar Panduan Setup tampil otomatis.
2. **Pilih bahasa.** Pada langkah pertama di layar aplikasi, pilih **Bahasa Indonesia** atau **English**. Bahasa itu dapat diganti kapan saja lewat tombol `ID | EN` di pojok kanan bawah.
3. **Periksa kondisi mixer.** Aplikasi mengecek apakah Voicemeeter Banana/Potato (atau PipeWire di Linux) sudah aktif dan mendeteksi bila ada host lain yang masih menahan jalur audio. Tekan **Buka Voicemeeter** bila perlu, lalu klik **Cek Ulang**.
4. **Sambungkan jalur insert.** Centang kanal yang ingin diberi efek (`1-2`, `3-4`, atau `5-6`), kemudian tekan **Sambungkan Otomatis**. Langkah ini hanya mengaktifkan `Patch.Insert[0..5]` tanpa menyentuh setelan EQ, Gain, Comp, Gate, maupun arah output Anda.
5. **Tambahkan plugin dan aktifkan startup.** Klik **Buka Folder** untuk menaruh file VST3 seperti [Thaaan Amp](https://github.com/Thaaan184/VST3-Extention/releases), lalu tekan **Scan Ulang**. Bila ingin aplikasi selalu siap di *system tray* saat komputer menyala, aktifkan juga opsi *startup* di langkah terakhir.

## Build dari Sumber

Bagi pengembang atau kontributor yang ingin membangun aplikasi sendiri dari kode sumber, pastikan toolchain Rust sudah terpasang lalu jalankan perintah berikut:

```powershell
# Windows 64-bit
cargo test --workspace
cargo build --release --target x86_64-pc-windows-msvc

# Windows 32-bit
rustup target add i686-pc-windows-msvc
cargo build --release --target i686-pc-windows-msvc
```

Di Linux (Ubuntu/Debian), pasang dahulu pustaka `libgtk-3-dev libayatana-appindicator3-dev libx11-dev libjack-jackd2-dev dpkg-dev`. Setelah itu, jalankan `cargo build --release` diikuti `./installer/linux/build-deb.sh`.

## Kontribusi dan Pelaporan Masalah

Laporan bug, usulan fitur, dan pull request diterima melalui repositori [GitHub Thaaan Host](https://github.com/Thaaan184/Thaaan-Host/issues). Sertakan versi sistem operasi, versi Voicemeeter atau PipeWire, serta nama plugin yang digunakan agar masalah lebih cepat ditelusuri.

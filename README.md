<p align="center">
  <img src="installer/icon.svg" alt="Logo Thaaan Host" width="56" height="56" />
</p>

<h1 align="center">Thaaan Host</h1>

<p align="center">
  Host plugin VST2 dan VST3 <em>real-time</em> yang ringan untuk memproses mikrofon dan instrumen langsung di jalur mixer harian Anda.
</p>

<p align="center">
  <a href="https://github.com/Thaaan184/Thaaan-Host/releases">Unduh Rilis Terbaru (v1.3.3)</a>
  &nbsp;&middot;&nbsp;
  <a href="#integrasi-ekosistem">Integrasi</a>
  &nbsp;&middot;&nbsp;
  <a href="#panduan-instalasi-dan-integrasi">Panduan Setup</a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/Thaaan184/VST3-Extention/releases">Thaaan Amp VST3</a>
</p>

![Antarmuka Thaaan Host](docs/assets/thaaan-host-ui.png)

## Tentang dan Tujuan Aplikasi

Banyak pengguna butuh efek audio *real-time* saat berbicara di Discord, melakukan *streaming*, merekam *podcast*, atau berlatih gitar. Membuka DAW besar tiap komputer menyala terasa berat. Mengubah setelan mixer yang sudah rapi pun sering membuat routing suara berantakan.

Thaaan Host hadir untuk kebutuhan itu. Anda cukup menyambungkan jalur insert, menyusun plugin di tiap kanal, lalu menutup jendela ke *system tray*. Audio tetap mengalir senyap di latar belakang. Pemakaian memorinya hanya sekitar 5,5 MB saat standby.

## Integrasi Ekosistem

- **Voicemeeter Banana dan Potato (Windows 64-bit):** Terhubung langsung lewat `Voicemeeter Insert Virtual ASIO` untuk tiga kanal stereo (`1-2`, `3-4`, `5-6`). Fitur sambung otomatisnya hanya menyalakan baris `Patch.Insert[0..5]`. Setelan EQ, Gain, Comp, Gate, dan arah output Anda tetap utuh.
- **Plugin VST2 dan VST3:** Rantai efek dapat mencampur VST2 dan VST3 dalam satu kanal, lengkap dengan jendela editor asli serta penyimpanan preset otomatis. Untuk vokal, Anda dapat memasang RNNoise atau ReaPlugs. Untuk latihan gitar, aplikasi ini juga cocok dengan [Thaaan Amp](https://github.com/Thaaan184/VST3-Extention/releases).

## Fitur Utama

- **Tiga Kolom Rak Kanal Sejajar:** Kanal `1-2`, `3-4`, dan `5-6` tampil berdampingan dalam satu layar. Seluruh rantai efek dapat dipantau langsung tanpa berpindah tab.
- **Kontrol Routing dan Meter Langsung:** Anda dapat mengatur `INSERT`, `MONO`, `A1`, `B1`, dan `MUTE` langsung dari tiap kanal. Meter `IN` dan `OUT` juga berjalan secara langsung di sana.
- **Browser Plugin dan Folder Kustom:** Cari plugin langsung dari dalam rak kanal. Tombol **Folders** juga tersedia untuk mendaftarkan folder VST2 atau VST3 tambahan.
- **Setup Satu Klik:** Jendela **Setup** memeriksa kondisi Voicemeeter sekaligus mendeteksi host lain yang menahan driver ASIO. Jalur insert terpilih kemudian aktif tanpa mengubah setelan audio lainnya.
- **Standby Ringan di System Tray:** Menutup jendela memindahkan aplikasi ke *system tray*, sehingga audio mikrofon dan gitar tidak terputus. Sumber daya tampilan ikut dilepas saat jendela itu ditutup, dan menu *tray* menyediakan opsi *startup* otomatis.
- **Hemat CPU Saat Jalur Diam:** Kanal dengan `INSERT` nonaktif otomatis melewati pemrosesan plugin. Kanal aktif pun memiliki mode tidur otomatis bila sinyal dan ekor efek hening selama tiga detik.

## Contoh Skenario Penggunaan

| Kanal | Sumber Input | Rantai Plugin | Tujuan |
|---|---|---|---|
| `1-2` | Mikrofon utama | RNNoise, EQ atau kompresor vokal | Discord, rapat, *voice chat*, *streaming* |
| `3-4` | Gitar atau *line-in* | [Thaaan Amp](https://github.com/Thaaan184/VST3-Extention/releases) | Latihan gitar dan *jamming* langsung |
| `5-6` | Input cadangan | Opsional sesuai kebutuhan | Mikrofon kedua atau perangkat tambahan |

## Unduhan dan Persyaratan Sistem

Unduh berkas rilis Windows 64-bit di halaman [Releases](https://github.com/Thaaan184/Thaaan-Host/releases).

| Platform | Berkas | Keterangan |
|---|---|---|
| Windows 64-bit (Installer) | `Thaaan-Host-v1.3.3-win64-setup.exe` | Tanpa izin admin, langsung membuat pintasan Start Menu dan Desktop. |
| Windows 64-bit (Portabel) | `Thaaan-Host-v1.3.3-win64-portable.zip` | Ekstrak ke folder permanen lalu jalankan `ThaaanHost.exe`. |

**Catatan kompatibilitas:** Gunakan **Voicemeeter Banana** atau **Voicemeeter Potato**, karena edisi Standard belum menyediakan driver `Voicemeeter Insert Virtual ASIO`. Tutup juga host insert lain seperti Light Host atau Cantabile sebab driver itu hanya melayani satu host aktif pada satu waktu.

## Panduan Instalasi dan Integrasi

1. **Pasang aplikasi.** Jalankan `Thaaan-Host-v1.3.3-win64-setup.exe` atau ekstrak berkas portabel ke folder pilihan Anda. Setelah itu, buka **Thaaan Host** dari Desktop atau Start Menu.
2. **Periksa kondisi Voicemeeter.** Tekan **Setup** di bilah atas aplikasi. Panel itu mengecek apakah Voicemeeter sudah aktif serta mendeteksi host lain yang masih menahan jalur ASIO.
3. **Sambungkan jalur insert.** Centang kanal yang ingin diberi efek (`1-2`, `3-4`, atau `5-6`), lalu tekan tombol sambung otomatis. Proses itu hanya menyalakan baris `Patch.Insert[0..5]`, sehingga setelan EQ, Gain, Comp, Gate, dan arah output tetap aman.
4. **Tambahkan plugin.** Buka folder VST3 untuk menaruh berkas plugin seperti [Thaaan Amp](https://github.com/Thaaan184/VST3-Extention/releases), atau daftarkan folder lain lewat tombol **Folders**. Setelah selesai, tekan **Scan** lalu masukkan efek ke kanal pilihan Anda.
5. **Atur auto-startup.** Klik kanan ikon Thaaan Host di *system tray* jika Anda ingin aplikasi menyala otomatis bersama komputer. Centang **System Tray (Run at Startup)** untuk mengaktifkannya.

## Build dari Sumber

Pastikan toolchain Rust dan `npm` sudah terpasang di komputer Anda sebelum membangun kode sumber.

```powershell
# Bangun antarmuka
cd ui
npm ci
npm run build
cd ..

# Uji dan bangun aplikasi (Windows 64-bit)
cargo test --workspace --target x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
```

## Kontribusi dan Pelaporan Masalah

Laporan bug dan usulan fitur diterima melalui repositori [GitHub Thaaan Host](https://github.com/Thaaan184/Thaaan-Host/issues). Cantumkan versi Windows, versi Voicemeeter, serta nama plugin agar kendala lebih mudah ditelusuri.

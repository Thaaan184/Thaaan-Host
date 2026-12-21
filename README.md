# Thaaan Host

Host plugin VST2 dan VST3 ringan yang ditulis dengan 100% Pure Rust untuk Windows 64-bit, Windows 32-bit, serta Linux (PipeWire/JACK). Aplikasi ini berjalan memakai `winit`, `softbuffer`, `tiny-skia`, dan `ab_glyph`. Tanpa WebView2, Chromium, maupun Node.js, pemakaian memorinya jauh lebih rendah daripada host berbasis browser.

![Tampilan Thaaan Host](docs/assets/thaaan-host-ui.png)

## Keunggulan Utama (v1.3.1)

- **2-Pane Studio Workspace + Toggle Dark/Light:** Tata letak baru (`920 × 520`) membagi tiga kartu ringkasan kanal di kiri dan area kerja plugin di kanan. Seluruh ikon memakai garis vektor tajam. Di dalamnya ada kapsul filter `All | VST3 | VST2`, pencarian dua kolom, serta mode Dark Obsidian dan Light Slate yang tersimpan di `config.json`.
- **100% Pure Rust tanpa WebView2:** Seluruh antarmuka dirender langsung ke buffer piksel dengan kerning dan koreksi gamma. Saat jendela ditutup ke *system tray*, jendela, cache font, dan buffer pikselnya langsung dihancurkan. Beban render di latar belakang jadi nol, sementara audio tetap mengalir.
- **Panduan Setup Interaktif 4 Langkah (Bilingual ID / EN):** Saat pertama kali dibuka, pengguna langsung memilih **Bahasa Indonesia** atau **English**. Setelah pilihan bahasa itu tersimpan, panduan memeriksa kondisi audio lalu membantu memilih input aktif untuk disambungkan dalam satu klik tanpa mengubah EQ, Gain, Comp, Gate, ataupun routing bawaan.
- **Auto-Sleep DSP Per Strip:** Setiap input (`1-2`, `3-4`, `5-6`) punya tombol **`SLEEP`** terpisah di kapsul routing. Input mikrofon utama dapat dibiarkan hidup terus, sedangkan input gitar yang hening lebih dari tiga detik (`< -96,5 dBFS`) akan tertidur otomatis lalu bangun kembali pada sampel pertama saat sinyal masuk.

## Perbandingan Performa (v1.2.1 vs Pure Rust)

Angka di bawah ini diukur langsung pada PC Windows dengan **Voicemeeter Banana** aktif serta satu instance `RNNoise` dan dua instance `Thaaan Amp` terpasang.

| Metrik | v1.2.1 (Tauri / WebView2) | v1.3.0 (Pure Rust) | Perubahan |
|---|---|---|---|
| RAM Working Set (di *system tray*) | 410,52 MB | 5,97 MB | Turun 98,5% |
| RAM Private (di *system tray*) | 273,05 MB | 10,75 MB | Turun 96,1% |
| Pemakaian CPU (di *system tray*) | 3,20% | 0,33% | Turun 89,7% |
| RAM saat jendela terbuka (WS / Private) | Tidak diukur terpisah | 29,55 MB / 15,34 MB | Ringan |
| Pemakaian CPU saat jendela terbuka | Tidak diukur terpisah | 0,91% | Rendah |
| Jumlah proses aktif | 7 proses (6 `msedgewebview2.exe`) | 1 proses | Tunggal |
| Ukuran biner `ThaaanHost.exe` (x64) | 9,19 MB | 1,56 MB | Turun 83,0% |

Hasil pemakaian memori itu akan sedikit berbeda tergantung jenis dan jumlah plugin VST2 atau VST3 yang Anda muat.

## Dukungan Platform dan Unduhan

Unduh berkas sesuai sistem operasi Anda dari halaman [Releases](https://github.com/Thaaan184/Thaaan-Host/releases).

| Platform | Berkas | Catatan |
|---|---|---|
| Windows 64-bit (Installer) | `Thaaan-Host-v1.3.1-win64-setup.exe` | Tanpa izin admin, otomatis menawarkan pembukaan Panduan Setup setelah selesai. |
| Windows 64-bit (Portabel) | `Thaaan-Host-v1.3.1-win64-portable.zip` | Ekstrak ke folder permanen lalu jalankan `ThaaanHost.exe`. |
| Windows 32-bit (Installer) | `Thaaan-Host-v1.3.1-win32-setup.exe` | Khusus Windows 32-bit atau plugin VST2/VST3 32-bit (`x86-win`). |
| Windows 32-bit (Portabel) | `Thaaan-Host-v1.3.1-win32-portable.zip` | Memakai `VoicemeeterRemote.dll` dan `vbvmins_asiodriver.dll` (`WOW6432Node`). |
| Linux 64-bit (Debian/Ubuntu) | `Thaaan-Host-v1.3.1-linux-x86_64.deb` | Terhubung ke PipeWire (`pipewire-jack`) atau JACK2. |
| Linux 64-bit (Portabel) | `Thaaan-Host-v1.3.1-linux-x86_64.tar.gz` | Jalankan `./install.sh` untuk memasang ke `~/.local/bin`. |

## Catatan Kompatibilitas

- **Windows:** Pasang **Voicemeeter Banana** atau **Voicemeeter Potato**, karena edisi Standard tidak menyertakan driver `Voicemeeter Insert Virtual ASIO`. Tutup host insert lain (seperti Light Host atau Cantabile) sebab driver itu hanya melayani satu aplikasi aktif pada satu waktu.
- **Linux:** Voicemeeter hanya tersedia di Windows karena bergantung pada driver kernel Windows. Di Linux, aplikasi ini terhubung langsung ke **PipeWire** lewat lapisan `pipewire-jack` (`libjack.so.0`) serta memakai `pw-link` untuk menyambungkan input mikrofon atau gitar secara otomatis. Pastikan plugin VST3 Linux memakai struktur `Contents/x86_64-linux/*.so`.

## Panduan Langkah demi Langkah

1. **Pasang aplikasi:** Jalankan installer sesuai sistem operasi Anda. Pada Windows, wizard instalasi menawarkan opsi langsung membuka Thaaan Host agar Panduan Setup muncul di layar.
2. **Langkah 1 di aplikasi (Pilih Bahasa):** Klik kartu **Bahasa Indonesia** atau **English** supaya seluruh panduan memakai bahasa pilihan Anda. Bahasa itu bisa diganti kapan saja lewat tombol **ID / EN** di footer atau sudut atas jendela Setup.
3. **Langkah 2 (Cek Aplikasi Audio):** Aplikasi mengecek apakah Voicemeeter Banana/Potato (atau PipeWire di Linux) aktif serta mendeteksi konflik host audio lain. Tekan **Buka Voicemeeter** bila belum berjalan, lalu tekan **Cek Ulang**.
4. **Langkah 3 (Sambungkan Jalur Insert Otomatis):** Centang input yang aktif (`1-2`, `3-4`, atau `5-6`) sesuai nama mikrofon maupun *line-in* yang tertera, kemudian klik **Sambungkan Otomatis**. Proses ini hanya menyalakan baris `Patch.Insert[0..5]` di Voicemeeter. Setelan EQ, Gain, Comp, Gate, dan arah suara Anda tidak tersentuh.
5. **Langkah 4 (Plugin dan Startup):** Klik **Buka Folder** untuk menambahkan ekstensi VST3, misalnya [Thaaan Amp](https://github.com/Thaaan184/VST3-Extention/releases), lalu tekan **Scan Ulang**. Anda juga bisa menyalakan opsi *startup* agar aplikasi langsung standby di *system tray* saat komputer dinyalakan.

## Cara Menghemat CPU dengan Toggle `SLEEP`

Di panel kanan tiap kanal tersedia kapsul routing berisi lima kontrol: `MONO`, `A1`, `B1`, `MUTE`, dan `SLEEP`. Nyalakan **`SLEEP`** pada input gitar atau input cadangan yang jarang berbunyi. Saat input beserta ekor reverb atau delay benar-benar hening selama tiga detik, plugin di strip tersebut dilewati tanpa membebani CPU, lalu bangun seketika pada sampel suara pertama. Untuk mikrofon utama, matikan saja **`SLEEP`**.

## Build dari Sumber (Murni Rust)

Proyek ini tidak memerlukan Node.js, Vite, ataupun Tauri CLI lagi. Pasang toolchain Rust terbaru, lalu jalankan perintah ini dari folder root repositori:

```powershell
# Windows 64-bit
cargo test --workspace
cargo build --release --target x86_64-pc-windows-msvc

# Windows 32-bit
rustup target add i686-pc-windows-msvc
cargo build --release --target i686-pc-windows-msvc
```

Di Linux (Ubuntu/Debian), pasang dulu pustaka sistem `libgtk-3-dev libayatana-appindicator3-dev libx11-dev libjack-jackd2-dev dpkg-dev`. Sesudah itu, jalankan `cargo build --release` dan `./installer/linux/build-deb.sh` untuk membangun paket `.deb`.

## Struktur Workspace

| Paket | Peran |
|---|---|
| `crates/asio-insert` | Backend audio real-time: Windows COM `IASIO` (`x64`/`x86` `thiscall`) dengan Condvar hemat CPU dan Linux `libjack.so.0` (PipeWire/JACK). |
| `crates/plugin-host` | Pemindai PE32/PE32+/ELF64, loader VST2/VST3 COM dengan `IParameterChanges`, editor Win32 berbasis `GetMessageW` (`0` wakeup saat idle), dan rak dengan Auto-Sleep per strip. |
| `crates/vm-bridge` | Jembatan `VoicemeeterRemote64.dll` / `VoicemeeterRemote.dll` dengan `poll_lightweight` tanpa alokasi memori serta adapter PipeWire `pw-link` di Linux. |
| `app` | Aplikasi native `winit` + `softbuffer` + `tiny-skia` + `ab_glyph`, renderer kerning + gamma LUT, ikon vektor, tema Dark/Light, wizard onboarding 4 langkah, dan *Destroy-on-Tray*. |

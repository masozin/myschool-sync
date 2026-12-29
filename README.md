# Sinkron MySchool

Aplikasi desktop Windows untuk menyinkronkan **Dapodik** dan
**ARKAS** ke MySchool, dari satu jendela:

- **Beranda** — keadaan sinkron terakhir dan tombol
  **Sinkron Sekarang** (Dapodik lalu ARKAS berurutan).
- **Dapodik** — Sinkron Data, Kirim Nilai Rapor, Cek Nilai,
  Tes Koneksi, Tarik Data.
- **ARKAS** — sinkron data ARKAS ke Kelola BOS.
- **Pengaturan** — alamat MySchool, token sekolah, alamat
  Dapodik, berkas database ARKAS. Diisi sekali saja.

Mesin sinkronnya sama persis dengan aplikasi lama (folder
`agen/`, disalin apa adanya) — yang baru hanya tampilannya.
Pengaturan memakai berkas yang sama dengan aplikasi lama
(`%APPDATA%\SinkronMySchool\settings.json`), jadi pengaturan
dan token lama langsung terbawa. Token tersimpan terenkripsi
di komputer ini dan tidak ditampilkan lagi sesudah disimpan.

Aplikasi lama tetap bisa dipakai seperti biasa; aplikasi ini
tidak mengubah apa pun di sana.

## Memasang (untuk operator)

1. Unduh berkas pemasang `Sinkron MySchool_..._x64-setup.exe`
   dari rilis terbaru di halaman **Releases** repo ini.
2. Klik dua kali berkasnya, ikuti pemasang sampai selesai.
   Tidak perlu memasang Python atau membuka terminal.
3. Buka **Sinkron MySchool** dari menu Start atau ikon desktop.
4. Pertama kali, buka **Pengaturan** dan periksa isinya
   (bila aplikasi lama pernah dipakai di komputer ini, isinya
   sudah terbawa). Tekan **Tes Koneksi** untuk memastikan
   alamatnya benar, lalu **Simpan Pengaturan**.
5. Kembali ke **Beranda**, tekan **Sinkron Sekarang**.
   Kemajuan tampil langkah demi langkah; hasil akhirnya
   diringkas di layar, catatan rincinya bisa dibuka bila perlu.

Catatan:

- Sinkron Dapodik membutuhkan aplikasi Dapodik berjalan di
  komputer yang sama (atau alamat komputer Dapodik diisi di
  Pengaturan).
- Kata sandi database ARKAS ditanyakan setiap sinkron, kecuali
  operator mencentang penyimpanannya di Pengaturan (tersimpan
  terenkripsi, hanya bisa dibuka akun Windows yang sama).
- Bila Windows menampilkan peringatan SmartScreen ("Windows
  protected your PC"), klik **More info** lalu **Run anyway**.
  Itu karena pemasangnya belum ditandatangani sertifikat;
  berkasnya berasal dari repo ini sendiri.

## Membangun pemasang (otomatis, lewat GitHub)

Tidak ada langkah manual. Setiap push ke cabang `main`,
GitHub membangun pemasang Windows-nya sendiri, lalu
menerbitkannya sebagai **Release**:

1. Dorong (push) kode ke `main`.
2. Tunggu beberapa menit sampai pembangunan selesai
   (kemajuannya bisa dilihat di tab **Actions**, tetapi
   tidak wajib dibuka).
3. Buka halaman **Releases** repo ini, rilis paling atas
   adalah yang terbaru.
4. Unduh berkas `Sinkron MySchool_..._x64-setup.exe`
   dari rilis itu — itu yang dibagikan ke operator.

Nomor versi naik sendiri mengikuti nomor pembangunan
(mis. pembangunan ke-3 menjadi versi 0.1.3), jadi tiap
rilis berbeda dan rilis lama tetap tersimpan untuk
cadangan. Nama berkas pemasang dan tulisan versi di
aplikasi mengikuti nomor itu.

Pembangunan juga bisa dijalankan manual dari tab
**Actions** (**Bangun Pemasang Windows** → **Run
workflow**), atau dengan mendorong tag versi
(mis. `v0.2.0`) bila ingin nomor versi tertentu;
hasilnya sama-sama terbit sebagai Release.

## Membangun di komputer Windows sendiri (untuk pengembangan)

Syarat: Node 20, Rust (rustup), Python 3.11, dan
[prasyarat Tauri](https://tauri.app/start/prerequisites/)
(WebView2 sudah ada di Windows 10/11 umumnya).

Satu perintah per baris:

```
py -3.11 -m pip install pyinstaller sqlcipher3
```

```
py -3.11 -m PyInstaller --onefile --console --name sinkron-agen --distpath dist-agen agen/agen_main.py
```

```
copy dist-agen\sinkron-agen.exe src-tauri\binaries\sinkron-agen-x86_64-pc-windows-msvc.exe
```

```
npm install
```

```
npm run build
```

Hasil pemasang ada di
`src-tauri\target\release\bundle\nsis\`.

Untuk mencoba tampilan saja tanpa membangun: buka
`src/index.html` di peramban — tampil mode contoh dengan data
pura-pura. Untuk menjalankan aplikasi sungguhan saat
pengembangan: `npm run dev` (mesin sinkron dijalankan dari
folder `agen/` bila exe pendamping belum ada).

## Susunan repo

| Folder | Isi |
| --- | --- |
| `src/` | Tampilan (HTML/CSS/JavaScript biasa, tanpa proses bangun). |
| `src-tauri/` | Bagian Rust: pengaturan, enkripsi token DPAPI, menjalankan agen, riwayat. |
| `agen/` | Mesin sinkron Python dari aplikasi lama, aturan tidak diubah. |
| `.github/workflows/` | Pembangunan pemasang Windows otomatis. |

## Belum termasuk tahap ini

- Panel penyelesaian pasangan Dapodik (Buat baru / Pasangkan /
  Lewati) yang ada di aplikasi lama — menyusul; sementara ini
  pasangan tetap diselesaikan lewat aplikasi lama atau panel
  di MySchool.
- Pembaruan otomatis dari dalam aplikasi — menyusul sesudah
  pemasang pertama terbukti jalan (membutuhkan kunci
  penandatanganan pembaruan).
- Penandatanganan pemasang (sertifikat berbayar) — tanpa ini
  SmartScreen masih bertanya sekali saat memasang.

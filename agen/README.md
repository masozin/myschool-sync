# Mesin sinkron (agen)

Isi folder ini disalin apa adanya dari aplikasi lama
(repo sinkron-arkas, commit 318c2dc) dan aturannya TIDAK diubah:

| Berkas | Isi |
| --- | --- |
| `sinkron.py` | Mesin ARKAS -> Kelola BOS. Membaca database ARKAS read-only, kirim per batch dengan cek delta. |
| `sinkron_dapodik.py` | Mesin Dapodik: perintah `tes`, `tarik`, `sinkron`, `pasangkan`, `kirim-nilai`, `cek-nilai` lewat WebService Dapodik (port 5774). |
| `agen_main.py` | Titik masuk exe pendamping: `sinkron-agen.exe arkas|dapodik [argumen...]`. |

Aplikasi desktop menjalankan exe pendamping ini dan meneruskan
konfigurasi serta rahasia lewat variabel lingkungan (token tidak
pernah lewat argumen baris perintah), persis seperti aplikasi lama.

Saat membangun pemasang Windows, folder ini dibungkus PyInstaller
menjadi satu berkas `sinkron-agen.exe` (lihat
`.github/workflows/bangun-windows.yml`).

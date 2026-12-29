"""Akun operator Sinkron MySchool — login, sandi, dan lokasi ARKAS.

Dipanggil aplikasi desktop (bagian Rust) sebagai mode
``akun`` dari sinkron-agen.exe:

    sinkron-agen.exe akun login
    sinkron-agen.exe akun saya
    sinkron-agen.exe akun ambil-sandi
    sinkron-agen.exe akun logout

Konfigurasi dan rahasia lewat variabel lingkungan, tidak
pernah lewat argumen baris perintah:

    MYSCHOOL_URL       alamat MySchool tujuan
    SINKRON_USER       email atau NIP operator (login)
    SINKRON_PASSWORD   kata sandi operator (login)
    SINKRON_PERANGKAT  nama komputer ini (login)
    SINKRON_SESI       token sesi perangkat (saya/ambil-sandi/logout)

Hasil ditulis sebagai satu baris JSON ke stdout untuk
dibaca bagian Rust. Kegagalan ditulis sebagai pesan
sederhana ke stderr dengan kode keluar 1. Kata sandi
operator dan sandi ARKAS tidak pernah dicetak ke catatan;
sandi ARKAS hanya keluar sebagai JSON ambil-sandi yang
langsung ditangkap bagian Rust di memori. Jawaban login,
saya, dan ambil-sandi juga membawa daftar calon lokasi
berkas database ARKAS dari Admin (bukan rahasia) untuk
dicari bagian Rust di PC operator.
"""

import json
import os
import sys
import urllib.error
import urllib.request


def panggil(jalur, metode="POST", token="", kiriman=None):
    url = os.environ.get("MYSCHOOL_URL", "").rstrip("/")
    if not url:
        raise Gagal("Alamat MySchool belum diisi. Buka Pengaturan dulu.")
    data = None
    headers = {"Accept": "application/json"}
    if kiriman is not None:
        data = json.dumps(kiriman).encode("utf-8")
        headers["Content-Type"] = "application/json"
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        url + jalur, data=data, method=metode, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            isi = resp.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        isi = e.read().decode("utf-8", "replace")
        pesan = ""
        try:
            pesan = json.loads(isi).get("message", "")
        except ValueError:
            pass
        raise Gagal(pesan or (
            "MySchool menolak permintaan (kode %s)." % e.code))
    except (urllib.error.URLError, ConnectionError, TimeoutError) as e:
        raise Gagal(
            "Tidak bisa menghubungi MySchool di %s — %s. "
            "Periksa koneksi internet dan alamat tujuannya."
            % (url, getattr(e, "reason", e)))
    try:
        return json.loads(isi) if isi else {}
    except ValueError:
        raise Gagal("Jawaban MySchool tidak terbaca. "
                    "Periksa alamat tujuannya di Pengaturan.")


class Gagal(Exception):
    pass


def main():
    perintah = sys.argv[1] if len(sys.argv) > 1 else ""
    try:
        if perintah == "login":
            hasil = panggil("/api/sinkron/login", kiriman={
                "email": os.environ.get("SINKRON_USER", ""),
                "password": os.environ.get("SINKRON_PASSWORD", ""),
                "nama_perangkat": os.environ.get(
                    "SINKRON_PERANGKAT", ""),
            })
        elif perintah == "saya":
            hasil = panggil(
                "/api/sinkron/saya", metode="GET",
                token=os.environ.get("SINKRON_SESI", ""))
        elif perintah == "ambil-sandi":
            hasil = panggil(
                "/api/sinkron/arkas-sandi",
                token=os.environ.get("SINKRON_SESI", ""))
        elif perintah == "logout":
            hasil = panggil(
                "/api/sinkron/logout",
                token=os.environ.get("SINKRON_SESI", ""))
        else:
            raise Gagal("Perintah akun tidak dikenal: %s" % perintah)
    except Gagal as e:
        print(str(e), file=sys.stderr)
        return 1
    print(json.dumps(hasil))
    return 0


if __name__ == "__main__":
    sys.exit(main())

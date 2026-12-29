// Sinkron MySchool — logika tampilan.
// Berbicara dengan bagian Rust lewat perintah Tauri; rahasia
// (token, kata sandi tersimpan) tidak pernah sampai ke sini.

const tauri = window.__TAURI__;
const demo = !tauri; // dibuka di peramban biasa: mode contoh

const $ = (id) => document.getElementById(id);
const $$ = (sel) => [...document.querySelectorAll(sel)];

let pengaturan = null;
let berjalan = false;
let antrean = []; // pekerjaan berikutnya (Sinkron Sekarang)
let mulaiPada = 0;
let pewaktu = null;

const NAMA_PERINTAH = {
  sinkron: "Sinkron Data",
  "kirim-nilai": "Kirim Nilai Rapor",
  "cek-nilai": "Cek Nilai di Dapodik",
  tes: "Tes Koneksi Dapodik",
  tarik: "Tarik Data Dapodik",
};

function judulPekerjaan(jenis, perintah) {
  if (jenis === "arkas") return "Sinkron ARKAS";
  return (NAMA_PERINTAH[perintah] || perintah) + "";
}

function toast(pesan, jenis = "") {
  const el = $("toast");
  el.textContent = pesan;
  el.className = "toast " + jenis;
  el.hidden = false;
  clearTimeout(toast._t);
  toast._t = setTimeout(() => (el.hidden = true), 5200);
}

// ── Panggilan ke Rust (atau contoh di peramban) ───────────────
async function panggil(perintah, argumen = {}) {
  if (!demo) return tauri.core.invoke(perintah, argumen);
  return contoh(perintah, argumen);
}

const contohPengaturan = {
  db_path: "C:\\Users\\Operator\\AppData\\Roaming\\Arkas\\arkas.db",
  tujuan: "hosting",
  url_hosting: "https://myschool.ozinsq.my.id",
  url_lokal: "http://127.0.0.1:8000",
  token_hosting_terisi: true,
  token_lokal_terisi: false,
  dapodik_host: "127.0.0.1",
  dapodik_port: "5774",
  token_dapodik_terisi: true,
  npsn: "10606179",
  semester: "20261",
  kkm: "70",
  simpan_sandi: false,
  sandi_terisi: false,
};

function contoh(perintah, argumen) {
  if (perintah === "muat_pengaturan") return Promise.resolve({ ...contohPengaturan });
  if (perintah === "simpan_pengaturan") return Promise.resolve({ ...contohPengaturan });
  if (perintah === "muat_riwayat") {
    const kini = Math.floor(Date.now() / 1000);
    return Promise.resolve([
      { jenis: "dapodik", perintah: "sinkron", waktu: kini - 86400, berhasil: true, ringkasan: [] },
      { jenis: "arkas", perintah: "sinkron", waktu: kini - 90000, berhasil: true, ringkasan: [] },
    ]);
  }
  if (perintah === "tes_koneksi") return Promise.resolve("Terhubung (mode contoh).");
  if (perintah === "pilih_berkas_db") return Promise.resolve(contohPengaturan.db_path);
  if (perintah === "jalankan") {
    const baris = [
      "Menyiapkan mesin sinkron…",
      "Menghubungi tujuan…",
      "Mengirim data…",
      "Sinkronisasi BERHASIL.",
    ];
    baris.forEach((b, i) =>
      setTimeout(() => terimaBaris({ jenis: argumen.jenis, perintah: argumen.perintah, baris: b }), 450 * (i + 1))
    );
    setTimeout(
      () =>
        terimaSelesai({
          jenis: argumen.jenis,
          perintah: argumen.perintah,
          berhasil: true,
          ringkasan: ["Sinkronisasi BERHASIL (mode contoh)."],
        }),
      450 * (baris.length + 1)
    );
    return Promise.resolve();
  }
  return Promise.reject(new Error("Perintah tidak dikenal: " + perintah));
}

// ── Navigasi ──────────────────────────────────────────────────
$$("#menu button").forEach((tombol) => {
  tombol.addEventListener("click", () => {
    $$("#menu button").forEach((b) => b.classList.toggle("aktif", b === tombol));
    $$(".halaman").forEach((h) =>
      h.classList.toggle("aktif", h.id === "halaman-" + tombol.dataset.halaman)
    );
  });
});

function bukaHalaman(nama) {
  document.querySelector(`#menu button[data-halaman="${nama}"]`).click();
}

// ── Pengaturan ────────────────────────────────────────────────
function lencana(id, terisi) {
  $(id).textContent = terisi ? "• sudah tersimpan" : "";
}

function tampilkanPengaturan(p) {
  pengaturan = p;
  $("label-tujuan").textContent =
    "Tujuan: " + (p.tujuan === "lokal" ? "Lokal" : "Hosting");
  $$('input[name="tujuan"]').forEach((r) => (r.checked = r.value === p.tujuan));
  $("atur-url-hosting").value = p.url_hosting;
  $("atur-url-lokal").value = p.url_lokal;
  $("atur-dapodik-host").value = p.dapodik_host;
  $("atur-dapodik-port").value = p.dapodik_port;
  $("atur-npsn").value = p.npsn;
  $("atur-semester").value = p.semester;
  $("atur-kkm").value = p.kkm;
  $("atur-db").value = p.db_path;
  $("arkas-db").value = p.db_path;
  $("atur-simpan-sandi").checked = p.simpan_sandi;
  lencana("lencana-token-hosting", p.token_hosting_terisi);
  lencana("lencana-token-lokal", p.token_lokal_terisi);
  lencana("lencana-token-dapodik", p.token_dapodik_terisi);
  lencana("lencana-sandi", p.sandi_terisi);
  // Isian rahasia selalu dikosongkan sesudah dimuat/disimpan.
  ["atur-token-hosting", "atur-token-lokal", "atur-token-dapodik", "atur-sandi"].forEach(
    (id) => ($(id).value = "")
  );
  ["hapus-token-hosting", "hapus-token-lokal", "hapus-token-dapodik"].forEach(
    (id) => ($(id).checked = false)
  );
}

$("tombol-simpan").addEventListener("click", async () => {
  const input = {
    db_path: $("atur-db").value,
    tujuan: document.querySelector('input[name="tujuan"]:checked').value,
    url_hosting: $("atur-url-hosting").value,
    url_lokal: $("atur-url-lokal").value,
    token_hosting: $("atur-token-hosting").value,
    token_lokal: $("atur-token-lokal").value,
    hapus_token_hosting: $("hapus-token-hosting").checked,
    hapus_token_lokal: $("hapus-token-lokal").checked,
    dapodik_host: $("atur-dapodik-host").value,
    dapodik_port: $("atur-dapodik-port").value,
    token_dapodik: $("atur-token-dapodik").value,
    hapus_token_dapodik: $("hapus-token-dapodik").checked,
    npsn: $("atur-npsn").value,
    semester: $("atur-semester").value,
    kkm: $("atur-kkm").value,
    simpan_sandi: $("atur-simpan-sandi").checked,
    sandi: $("atur-sandi").value,
  };
  try {
    tampilkanPengaturan(await panggil("simpan_pengaturan", { input }));
    toast("Pengaturan tersimpan.", "sukses");
  } catch (e) {
    toast(String(e), "gagal");
  }
});

$$("[data-tes]").forEach((tombol) => {
  tombol.addEventListener("click", async () => {
    tombol.disabled = true;
    try {
      toast(await panggil("tes_koneksi", { jenis: tombol.dataset.tes }), "sukses");
    } catch (e) {
      toast(String(e), "gagal");
    } finally {
      tombol.disabled = false;
    }
  });
});

async function pilihDb(isianId) {
  try {
    const hasil = await panggil("pilih_berkas_db");
    if (hasil) {
      $(isianId).value = hasil;
      $("atur-db").value = hasil;
      $("arkas-db").value = hasil;
    }
  } catch (e) {
    toast(String(e), "gagal");
  }
}
$("atur-pilih-db").addEventListener("click", () => pilihDb("atur-db"));
$("arkas-pilih-db").addEventListener("click", () => pilihDb("arkas-db"));

// ── Beranda: status & riwayat ─────────────────────────────────
function formatWaktu(detik) {
  if (!detik) return "";
  return new Date(detik * 1000).toLocaleString("id-ID", {
    weekday: "long", day: "numeric", month: "long", year: "numeric",
    hour: "2-digit", minute: "2-digit",
  });
}

function kartuStatus(el, judul, item) {
  if (!item) {
    el.innerHTML = `<h2><span class="titik"></span>${judul}</h2>
      <p>Belum pernah sinkron dari aplikasi ini.</p>`;
    return;
  }
  el.innerHTML = `<h2><span class="titik ${item.berhasil ? "sukses" : "gagal"}"></span>${judul}</h2>
    <p><strong>${item.berhasil ? "Berhasil" : "Gagal"}</strong> — ${judulPekerjaan(item.jenis, item.perintah)}</p>
    <p class="waktu">${formatWaktu(item.waktu)}</p>`;
}

async function muatBeranda() {
  const riwayat = await panggil("muat_riwayat");
  kartuStatus($("status-dapodik"), "Dapodik",
    riwayat.find((r) => r.jenis === "dapodik"));
  kartuStatus($("status-arkas"), "ARKAS",
    riwayat.find((r) => r.jenis === "arkas"));
  $("riwayat").innerHTML = riwayat.length
    ? riwayat.slice(0, 8).map((r) => `
        <div class="riwayat-baris">
          <span class="titik ${r.berhasil ? "sukses" : "gagal"}"></span>
          <span><strong>${r.jenis === "arkas" ? "ARKAS" : "Dapodik"}</strong>
            — ${judulPekerjaan(r.jenis, r.perintah)}
            ${r.berhasil ? "" : '<span class="redup">(gagal)</span>'}</span>
          <span class="waktu">${formatWaktu(r.waktu)}</span>
        </div>`).join("")
    : '<p class="redup">Belum ada sinkron yang tercatat di aplikasi ini.</p>';
}

// ── Menjalankan pekerjaan ─────────────────────────────────────
function kunciTombol(kunci) {
  $$("button").forEach((b) => {
    if (b.closest("#menu") || b.id.startsWith("modal-")) return;
    b.disabled = kunci;
  });
}

function mulaiKemajuan(judul) {
  $("kemajuan").hidden = false;
  $("kemajuan-judul").textContent = judul + " berjalan…";
  $("kemajuan-langkah").textContent = "Menyiapkan…";
  $("kemajuan-putar").className = "putar";
  $("bilah-isi").className = "bilah-isi";
  $("ringkasan").hidden = true;
  $("catatan-isi").textContent = "";
  mulaiPada = Date.now();
  clearInterval(pewaktu);
  pewaktu = setInterval(() => {
    const d = Math.floor((Date.now() - mulaiPada) / 1000);
    $("kemajuan-waktu").textContent =
      Math.floor(d / 60) + ":" + String(d % 60).padStart(2, "0");
  }, 500);
  $("kemajuan").scrollIntoView({ behavior: "smooth", block: "nearest" });
}

function terimaBaris({ baris }) {
  const catatan = $("catatan-isi");
  catatan.textContent += baris + "\n";
  catatan.scrollTop = catatan.scrollHeight;
  const bersih = baris.trim();
  if (bersih && !bersih.startsWith("REKAP_JSON:")) {
    $("kemajuan-langkah").textContent = bersih;
  }
}

function terimaSelesai({ jenis, perintah, berhasil, ringkasan }) {
  clearInterval(pewaktu);
  $("kemajuan-putar").className = "putar " + (berhasil ? "selesai" : "gagal");
  $("bilah-isi").className = "bilah-isi " + (berhasil ? "selesai" : "gagal");
  $("kemajuan-judul").textContent =
    judulPekerjaan(jenis, perintah) + (berhasil ? " selesai" : " gagal");
  $("kemajuan-langkah").textContent = berhasil
    ? "Selesai. Hasilnya di bawah ini."
    : "Ada yang gagal. Periksa ringkasan dan catatan rinci di bawah ini.";
  const kotak = $("ringkasan");
  kotak.className = "ringkasan " + (berhasil ? "sukses" : "gagal");
  kotak.innerHTML =
    `<strong>${berhasil ? "Berhasil" : "Gagal"}</strong>` +
    (ringkasan && ringkasan.length
      ? "<ul>" + ringkasan.map((r) => `<li></li>`).join("") + "</ul>"
      : "");
  if (ringkasan) {
    [...kotak.querySelectorAll("li")].forEach((li, i) => (li.textContent = ringkasan[i]));
  }
  kotak.hidden = false;
  berjalan = false;
  kunciTombol(false);
  muatBeranda();
  // Lanjut antrean (Sinkron Sekarang: Dapodik lalu ARKAS).
  if (antrean.length) {
    const berikut = antrean.shift();
    if (berhasil) {
      jalankanPekerjaan(berikut);
    } else {
      antrean = [];
      toast("Pekerjaan berikutnya dibatalkan karena yang ini gagal.", "gagal");
    }
  }
}

async function jalankanPekerjaan(pekerjaan) {
  if (berjalan) {
    toast("Sinkron lain masih berjalan. Tunggu sampai selesai.", "gagal");
    return;
  }
  berjalan = true;
  kunciTombol(true);
  mulaiKemajuan(judulPekerjaan(pekerjaan.jenis, pekerjaan.perintah));
  try {
    await panggil("jalankan", {
      jenis: pekerjaan.jenis,
      perintah: pekerjaan.perintah || "",
      kering: !!pekerjaan.kering,
      penuh: !!pekerjaan.penuh,
      rombel: pekerjaan.rombel || "",
      sandiSesi: pekerjaan.sandiSesi || "",
    });
  } catch (e) {
    terimaSelesai({
      jenis: pekerjaan.jenis,
      perintah: pekerjaan.perintah || "sinkron",
      berhasil: false,
      ringkasan: [String(e)],
    });
  }
}

// Kata sandi ARKAS: pakai isian halaman ARKAS, atau sandi
// tersimpan, atau tanyakan lewat modal.
function mintaSandi() {
  return new Promise((selesai) => {
    const isian = $("arkas-sandi").value;
    if (isian) return selesai(isian);
    if (pengaturan && pengaturan.simpan_sandi && pengaturan.sandi_terisi) {
      return selesai("");
    }
    $("modal-sandi").hidden = false;
    $("modal-sandi-isian").value = "";
    $("modal-sandi-isian").focus();
    $("modal-sandi-lanjut").onclick = () => {
      $("modal-sandi").hidden = true;
      selesai($("modal-sandi-isian").value);
    };
    $("modal-sandi-batal").onclick = () => {
      $("modal-sandi").hidden = true;
      selesai(null);
    };
    $("modal-sandi-isian").onkeydown = (e) => {
      if (e.key === "Enter") $("modal-sandi-lanjut").click();
      if (e.key === "Escape") $("modal-sandi-batal").click();
    };
  });
}

async function pekerjaanArkas() {
  const sandi = await mintaSandi();
  if (sandi === null) return null;
  return {
    jenis: "arkas",
    perintah: "sinkron",
    penuh: $("arkas-penuh").checked,
    sandiSesi: sandi,
  };
}

$("tombol-arkas").addEventListener("click", async () => {
  const p = await pekerjaanArkas();
  if (p) jalankanPekerjaan(p);
});

$$("[data-dapodik]").forEach((tombol) => {
  tombol.addEventListener("click", () =>
    jalankanPekerjaan({
      jenis: "dapodik",
      perintah: tombol.dataset.dapodik,
      kering: $("dapodik-kering").checked,
      rombel: $("dapodik-rombel").value,
    })
  );
});

$("tombol-sinkron-semua").addEventListener("click", async () => {
  const arkas = await pekerjaanArkas();
  if (!arkas) return;
  antrean = [arkas];
  jalankanPekerjaan({ jenis: "dapodik", perintah: "sinkron" });
});

// ── Awal ──────────────────────────────────────────────────────
(async () => {
  if (!demo) {
    await tauri.event.listen("agen-baris", (e) => terimaBaris(e.payload));
    await tauri.event.listen("agen-selesai", (e) => terimaSelesai(e.payload));
  }
  try {
    tampilkanPengaturan(await panggil("muat_pengaturan"));
  } catch (e) {
    toast("Pengaturan tidak bisa dimuat: " + e, "gagal");
  }
  muatBeranda();
  if (demo) toast("Mode contoh di peramban — data dan sinkronnya pura-pura.");
})();

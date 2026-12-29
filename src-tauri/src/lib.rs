//! Sinkron MySchool — aplikasi desktop (Tauri).
//!
//! Tampilan (folder `src/`) hanya mengurus layar. Mesin sinkronnya
//! tetap agen Python lama di folder `agen/`, dibungkus menjadi exe
//! pendamping `sinkron-agen.exe` dan dijalankan dari sini.
//! Konfigurasi dan rahasia diteruskan ke agen lewat variabel
//! lingkungan, persis seperti aplikasi lama; token tidak pernah
//! lewat argumen baris perintah.
//!
//! Pengaturan memakai berkas yang sama dengan aplikasi lama
//! (`%APPDATA%\SinkronMySchool\settings.json`, bentuk isinya sama),
//! jadi pengaturan dan token lama langsung terbawa. Token tersimpan
//! terenkripsi DPAPI Windows (`dpapi1:...`) dan tidak pernah
//! dikirim ke tampilan sesudah disimpan.
//!
//! Cara baru: operator login memakai akun MySchool-nya dan
//! menerima token sesi per perangkat yang terikat sekolahnya;
//! token manual tidak dimasukkan lagi (token lama yang sudah
//! tersimpan tetap dipakai sebagai cadangan bila belum login).
//! Sandi database ARKAS diambil dari server sesudah login,
//! dipakai di memori saja, dan tidak disimpan ke berkas.
//! Calon lokasi berkas database ARKAS juga ditentukan Admin
//! di server; aplikasi mencarinya sendiri di PC operator dan
//! pilihan berkas manual hanya menjadi cadangan.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

const URL_HOSTING: &str = "https://myschool.ozinsq.my.id";
const URL_LOKAL: &str = "http://127.0.0.1:8000";

// ── Pengaturan (bentuk sama dengan aplikasi lama) ─────────────

#[derive(Serialize, Deserialize, Clone, Default)]
struct TujuanCfg {
    url: String,
    /// Token manual lama, bentuk tersimpan terenkripsi.
    /// Cadangan bila operator belum login; tidak lagi
    /// dimasukkan lewat tampilan.
    #[serde(default)]
    token: String,
    /// Token sesi hasil login operator, bentuk tersimpan
    /// terenkripsi. Inilah kunci sinkron cara baru.
    #[serde(default)]
    sesi_token: String,
    /// Nama operator dan sekolah dari jawaban login server,
    /// untuk ditampilkan. Bukan rahasia.
    #[serde(default)]
    operator_nama: String,
    #[serde(default)]
    sekolah_nama: String,
    #[serde(default)]
    user_name: String,
    /// Calon lokasi berkas database ARKAS dari Admin di
    /// server, terakhir diterima saat login. Bukan rahasia.
    #[serde(default)]
    arkas_lokasi: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct DapodikCfg {
    #[serde(default = "host_awal")]
    host: String,
    #[serde(default = "port_awal")]
    port: String,
    /// Token WebService Dapodik, bentuk tersimpan terenkripsi.
    #[serde(default)]
    token: String,
    #[serde(default)]
    npsn: String,
    #[serde(default)]
    semester: String,
    #[serde(default = "kkm_awal")]
    kkm: String,
}

fn host_awal() -> String {
    "127.0.0.1".into()
}
fn port_awal() -> String {
    "5774".into()
}
fn kkm_awal() -> String {
    "70".into()
}

impl Default for DapodikCfg {
    fn default() -> Self {
        Self {
            host: host_awal(),
            port: port_awal(),
            token: String::new(),
            npsn: String::new(),
            semester: String::new(),
            kkm: kkm_awal(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct Settings {
    #[serde(default)]
    db_path: String,
    #[serde(default = "tujuan_awal")]
    tujuan: String,
    #[serde(default)]
    tujuan_cfg: HashMap<String, TujuanCfg>,
    #[serde(default)]
    dapodik: DapodikCfg,
    #[serde(default)]
    simpan_sandi: bool,
    /// Kata sandi ARKAS tersimpan (terenkripsi), hanya bila
    /// operator mencentang "simpan" — sama seperti aplikasi lama.
    #[serde(default)]
    sandi_terenkripsi: String,
}

fn tujuan_awal() -> String {
    "hosting".into()
}

impl Default for Settings {
    fn default() -> Self {
        let mut tujuan_cfg = HashMap::new();
        tujuan_cfg.insert(
            "hosting".into(),
            TujuanCfg { url: URL_HOSTING.into(), ..Default::default() },
        );
        tujuan_cfg.insert(
            "lokal".into(),
            TujuanCfg { url: URL_LOKAL.into(), ..Default::default() },
        );
        Self {
            db_path: String::new(),
            tujuan: tujuan_awal(),
            tujuan_cfg,
            dapodik: DapodikCfg::default(),
            simpan_sandi: false,
            sandi_terenkripsi: String::new(),
        }
    }
}

impl Settings {
    fn tujuan_aktif(&self) -> TujuanCfg {
        self.tujuan_cfg
            .get(&self.tujuan)
            .cloned()
            .unwrap_or(TujuanCfg {
                url: if self.tujuan == "lokal" { URL_LOKAL } else { URL_HOSTING }.into(),
                ..Default::default()
            })
    }
}

fn folder_pengaturan() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("SinkronMySchool");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("SinkronMySchool");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".config").join("SinkronMySchool");
        }
    }
    PathBuf::from(".").join("SinkronMySchool")
}

fn path_pengaturan() -> PathBuf {
    folder_pengaturan().join("settings.json")
}

fn muat_settings() -> Settings {
    let mut hasil = Settings::default();
    if let Ok(teks) = std::fs::read_to_string(path_pengaturan()) {
        if let Ok(tersimpan) = serde_json::from_str::<Settings>(&teks) {
            hasil = tersimpan;
        }
    }
    // Lengkapi tujuan yang mungkin belum ada di berkas lama.
    for (nama, url) in [("hosting", URL_HOSTING), ("lokal", URL_LOKAL)] {
        hasil.tujuan_cfg.entry(nama.into()).or_insert(TujuanCfg {
            url: url.into(),
            ..Default::default()
        });
    }
    if hasil.tujuan != "hosting" && hasil.tujuan != "lokal" {
        hasil.tujuan = "hosting".into();
    }
    hasil
}

fn simpan_settings(s: &Settings) -> Result<(), String> {
    let folder = folder_pengaturan();
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("Tidak bisa membuat folder pengaturan: {e}"))?;
    let teks = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(path_pengaturan(), teks)
        .map_err(|e| format!("Tidak bisa menulis pengaturan: {e}"))
}

// ── Enkripsi DPAPI Windows (format sama: dpapi1:<base64>) ─────

#[cfg(windows)]
fn dpapi(data: &[u8], lindungi: bool) -> Result<Vec<u8>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let masuk = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut keluar = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let hasil = unsafe {
        if lindungi {
            CryptProtectData(
                &masuk,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut keluar,
            )
        } else {
            CryptUnprotectData(
                &masuk,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut keluar,
            )
        }
    };
    hasil.map_err(|e| format!("Enkripsi Windows gagal: {e}"))?;
    let isi = unsafe {
        std::slice::from_raw_parts(keluar.pbData, keluar.cbData as usize).to_vec()
    };
    unsafe {
        let _ = LocalFree(HLOCAL(keluar.pbData as *mut std::ffi::c_void));
    }
    Ok(isi)
}

#[cfg(not(windows))]
fn dpapi(_data: &[u8], _lindungi: bool) -> Result<Vec<u8>, String> {
    Err("Enkripsi token hanya tersedia di Windows (aplikasi ini memang untuk Windows).".into())
}

/// Enkripsi teks untuk disimpan. Teks kosong tetap kosong.
fn lindungi_teks(teks: &str) -> Result<String, String> {
    use base64::Engine;
    if teks.is_empty() {
        return Ok(String::new());
    }
    let hasil = dpapi(teks.as_bytes(), true)?;
    Ok(format!(
        "dpapi1:{}",
        base64::engine::general_purpose::STANDARD.encode(hasil)
    ))
}

/// Buka teks tersimpan. Tanpa awalan `dpapi1:` dianggap teks lama
/// apa adanya (perilaku sama dengan aplikasi lama).
fn buka_teks(tersimpan: &str) -> Result<String, String> {
    use base64::Engine;
    match tersimpan.strip_prefix("dpapi1:") {
        None => Ok(tersimpan.to_string()),
        Some(b64) => {
            let mentah = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|_| "Token tersimpan rusak (bukan base64).".to_string())?;
            let isi = dpapi(&mentah, false)?;
            String::from_utf8(isi)
                .map_err(|_| "Token tersimpan tidak bisa dibaca di akun Windows ini.".into())
        }
    }
}

// ── Bentuk yang dilihat tampilan (tanpa rahasia) ──────────────

#[derive(Serialize)]
struct SettingsView {
    db_path: String,
    tujuan: String,
    url_hosting: String,
    url_lokal: String,
    token_hosting_terisi: bool,
    token_lokal_terisi: bool,
    dapodik_host: String,
    dapodik_port: String,
    token_dapodik_terisi: bool,
    npsn: String,
    semester: String,
    kkm: String,
    simpan_sandi: bool,
    sandi_terisi: bool,
    /// Keadaan login operator pada tujuan aktif.
    sudah_login: bool,
    operator_nama: String,
    sekolah_nama: String,
    user_name: String,
    /// Calon lokasi database ARKAS dari Admin di server.
    arkas_lokasi_server: Vec<String>,
}

#[derive(Deserialize)]
struct SettingsInput {
    db_path: String,
    tujuan: String,
    url_hosting: String,
    url_lokal: String,
    dapodik_host: String,
    dapodik_port: String,
    token_dapodik: String,
    hapus_token_dapodik: bool,
    npsn: String,
    semester: String,
    kkm: String,
}

fn settings_view(s: &Settings) -> SettingsView {
    let aktif = s.tujuan_aktif();
    let ambil = |nama: &str, url_awal: &str| {
        s.tujuan_cfg
            .get(nama)
            .map(|c| (c.url.clone(), !c.token.is_empty()))
            .unwrap_or_else(|| (url_awal.to_string(), false))
    };
    let (url_hosting, token_hosting_terisi) = ambil("hosting", URL_HOSTING);
    let (url_lokal, token_lokal_terisi) = ambil("lokal", URL_LOKAL);
    SettingsView {
        db_path: s.db_path.clone(),
        tujuan: s.tujuan.clone(),
        url_hosting,
        url_lokal,
        token_hosting_terisi,
        token_lokal_terisi,
        dapodik_host: s.dapodik.host.clone(),
        dapodik_port: s.dapodik.port.clone(),
        token_dapodik_terisi: !s.dapodik.token.is_empty(),
        npsn: s.dapodik.npsn.clone(),
        semester: s.dapodik.semester.clone(),
        kkm: s.dapodik.kkm.clone(),
        simpan_sandi: s.simpan_sandi,
        sandi_terisi: !s.sandi_terenkripsi.is_empty(),
        sudah_login: !aktif.sesi_token.is_empty(),
        operator_nama: aktif.operator_nama.clone(),
        sekolah_nama: aktif.sekolah_nama.clone(),
        user_name: aktif.user_name.clone(),
        arkas_lokasi_server: aktif.arkas_lokasi.clone(),
    }
}

#[tauri::command]
fn muat_pengaturan() -> SettingsView {
    settings_view(&muat_settings())
}

#[tauri::command]
fn simpan_pengaturan(input: SettingsInput) -> Result<SettingsView, String> {
    let mut s = muat_settings();
    s.db_path = input.db_path.trim().to_string();
    s.tujuan = if input.tujuan == "lokal" { "lokal" } else { "hosting" }.into();

    // Token manual lama dan sesi login tidak disentuh di
    // sini: token manual tidak lagi dimasukkan lewat
    // tampilan, sesi diatur login/keluar operator.
    for (nama, url) in [
        ("hosting", input.url_hosting),
        ("lokal", input.url_lokal),
    ] {
        let cfg = s.tujuan_cfg.entry(nama.into()).or_insert(TujuanCfg {
            url: String::new(),
            ..Default::default()
        });
        cfg.url = url.trim().trim_end_matches('/').to_string();
    }

    s.dapodik.host = if input.dapodik_host.trim().is_empty() {
        host_awal()
    } else {
        input.dapodik_host.trim().to_string()
    };
    s.dapodik.port = if input.dapodik_port.trim().is_empty() {
        port_awal()
    } else {
        input.dapodik_port.trim().to_string()
    };
    if input.hapus_token_dapodik {
        s.dapodik.token = String::new();
    } else if !input.token_dapodik.trim().is_empty() {
        s.dapodik.token = lindungi_teks(input.token_dapodik.trim())?;
    }
    s.dapodik.npsn = input.npsn.trim().to_string();
    s.dapodik.semester = input.semester.trim().to_string();
    s.dapodik.kkm = if input.kkm.trim().is_empty() {
        kkm_awal()
    } else {
        input.kkm.trim().to_string()
    };

    simpan_settings(&s)?;
    Ok(settings_view(&s))
}


// ── Login operator (akun MySchool) ────────────────────────────

/// Jalankan mode `akun` agen dan baca jawaban JSON-nya.
/// Rahasia diteruskan lewat variabel lingkungan; jawaban
/// hanya hidup di memori bagian ini, tidak dicatat.
fn agen_akun(perintah: &str, env: Vec<(String, String)>) -> Result<serde_json::Value, String> {
    let (program, mut argumen) = program_agen("akun")?;
    argumen.push(perintah.into());
    let mut proses = Command::new(&program);
    proses
        .args(&argumen)
        .envs(env.iter().cloned())
        .env("PYTHONUNBUFFERED", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        proses.creation_flags(0x0800_0000);
    }
    let keluaran = proses
        .output()
        .map_err(|e| format!("Gagal memulai mesin sinkron: {e}"))?;
    if !keluaran.status.success() {
        let pesan = String::from_utf8_lossy(&keluaran.stderr).trim().to_string();
        return Err(if pesan.is_empty() {
            "Permintaan ke MySchool gagal.".into()
        } else {
            pesan
        });
    }
    serde_json::from_slice(&keluaran.stdout)
        .map_err(|_| "Jawaban MySchool tidak terbaca.".to_string())
}

fn nama_perangkat() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "PC Operator".into())
}

/// Masuk memakai akun operator MySchool pada tujuan aktif.
/// Token sesi jawaban server disimpan terenkripsi; kata
/// sandi operator tidak disimpan di mana pun.
#[tauri::command]
fn login_operator(user_name: String, password: String) -> Result<SettingsView, String> {
    let mut s = muat_settings();
    let tujuan = s.tujuan_aktif();
    if tujuan.url.is_empty() {
        return Err("Alamat MySchool belum diisi. Isi dulu di Pengaturan.".into());
    }
    let hasil = agen_akun(
        "login",
        vec![
            ("MYSCHOOL_URL".into(), tujuan.url.clone()),
            ("SINKRON_USER".into(), user_name.trim().to_string()),
            ("SINKRON_PASSWORD".into(), password),
            ("SINKRON_PERANGKAT".into(), nama_perangkat()),
        ],
    )?;
    let token = hasil["token"].as_str().unwrap_or("");
    if token.is_empty() {
        return Err("MySchool tidak memberi token sesi. Coba masuk lagi.".into());
    }
    let cfg = s
        .tujuan_cfg
        .entry(s.tujuan.clone())
        .or_insert_with(TujuanCfg::default);
    cfg.sesi_token = lindungi_teks(token)?;
    cfg.operator_nama = hasil["pengguna"]["nama"].as_str().unwrap_or("").into();
    cfg.sekolah_nama = hasil["sekolah"]["nama_sekolah"].as_str().unwrap_or("").into();
    cfg.user_name = user_name.trim().to_string();
    cfg.arkas_lokasi = daftar_lokasi_server(&hasil);
    // Berkas database ARKAS dicari sendiri dari calon lokasi
    // Admin; operator tidak perlu memilih berkas.
    if let Ok((jalur, _)) = cari_database_arkas(&cfg.arkas_lokasi, "") {
        s.db_path = jalur.to_string_lossy().into_owned();
    }
    simpan_settings(&s)?;
    Ok(settings_view(&s))
}

/// Keluar: sesi perangkat dicabut di server, token sesi di
/// komputer ini dihapus. Token manual lama tidak disentuh.
#[tauri::command]
fn keluar_operator() -> Result<SettingsView, String> {
    let mut s = muat_settings();
    let tujuan = s.tujuan_aktif();
    if !tujuan.sesi_token.is_empty() {
        // Pencabutan di server diusahakan; bila jaringan
        // gagal, token lokal tetap dihapus dan sesi di
        // server bisa dicabut Admin dari halaman Sinkron
        // Desktop.
        let _ = agen_akun(
            "logout",
            vec![
                ("MYSCHOOL_URL".into(), tujuan.url.clone()),
                ("SINKRON_SESI".into(), buka_teks(&tujuan.sesi_token)?),
            ],
        );
    }
    if let Some(cfg) = s.tujuan_cfg.get_mut(&s.tujuan) {
        cfg.sesi_token = String::new();
        cfg.operator_nama = String::new();
        cfg.sekolah_nama = String::new();
        cfg.arkas_lokasi = Vec::new();
    }
    simpan_settings(&s)?;
    Ok(settings_view(&s))
}

/// Daftar calon lokasi database ARKAS dari jawaban server.
fn daftar_lokasi_server(hasil: &serde_json::Value) -> Vec<String> {
    hasil["arkas_lokasi_database"]
        .as_array()
        .map(|daftar| {
            daftar
                .iter()
                .filter_map(|item| item.as_str())
                .map(|item| item.trim().to_string())
                .filter(|item| !item.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Kembangkan penanda lingkungan Windows seperti %APPDATA%
/// mengikuti PC operator ini. Penanda yang tidak dikenal
/// dibiarkan apa adanya supaya pesan galatnya jelas.
fn kembangkan_lokasi(lokasi: &str) -> PathBuf {
    let mut teks = lokasi.trim().trim_matches('"').to_string();
    if let Some(sisa) = teks.strip_prefix("~/").or_else(|| teks.strip_prefix("~\\")) {
        if let Ok(rumah) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
            teks = format!("{rumah}\\{sisa}");
        }
    }
    let mut hasil = String::new();
    let mut sisa = teks.as_str();
    while let Some(awal) = sisa.find('%') {
        hasil.push_str(&sisa[..awal]);
        let sesudah = &sisa[awal + 1..];
        match sesudah.find('%') {
            Some(akhir) if akhir > 0 => {
                let nama = &sesudah[..akhir];
                match std::env::var(nama) {
                    Ok(nilai) => hasil.push_str(&nilai),
                    Err(_) => {
                        hasil.push('%');
                        hasil.push_str(nama);
                        hasil.push('%');
                    }
                }
                sisa = &sesudah[akhir + 1..];
            }
            _ => {
                hasil.push('%');
                sisa = sesudah;
            }
        }
    }
    hasil.push_str(sisa);
    PathBuf::from(hasil)
}

/// Jalur berkas dari satu calon lokasi Admin. Calon boleh
/// menunjuk berkasnya langsung atau foldernya saja; folder
/// dilengkapi nama arkas.db.
fn jalur_calon(lokasi: &str) -> PathBuf {
    let jalur = kembangkan_lokasi(lokasi);
    let nama = jalur
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if jalur.is_dir() || lokasi.trim_end().ends_with(['\\', '/']) || !nama.contains('.') {
        jalur.join("arkas.db")
    } else {
        jalur
    }
}

/// Cari berkas database ARKAS: calon dari Admin dicoba
/// berurutan, pilihan manual menjadi cadangan terakhir.
/// Mengembalikan jalur dan apakah ditemukan dari daftar
/// Admin. Bila tidak ada, pesannya menyebut lokasi yang
/// dicari dan meminta menghubungi Admin.
fn cari_database_arkas(
    calon: &[String],
    manual: &str,
) -> Result<(PathBuf, bool), String> {
    let mut dicari: Vec<String> = Vec::new();
    for lokasi in calon {
        let jalur = jalur_calon(lokasi);
        dicari.push(jalur.to_string_lossy().into_owned());
        if jalur.is_file() {
            return Ok((jalur, true));
        }
    }

    let manual = manual.trim();
    if !manual.is_empty() && PathBuf::from(manual).is_file() {
        return Ok((PathBuf::from(manual), false));
    }

    if !dicari.is_empty() {
        return Err(format!(
            "Berkas database ARKAS tidak ditemukan. Lokasi yang dicari dari Admin: {}. Hubungi Admin MySchool untuk memeriksa lokasi database ARKAS, atau pilih berkasnya manual sebagai cadangan di Pengaturan.",
            dicari.join("; ")
        ));
    }

    if manual.is_empty() {
        Err(
            "Lokasi database ARKAS belum ditentukan Admin dan berkas manual belum dipilih. Hubungi Admin MySchool, atau pilih berkasnya manual sebagai cadangan di Pengaturan."
                .into(),
        )
    } else {
        Err(format!(
            "Berkas database ARKAS tidak ditemukan: {manual}. Hubungi Admin MySchool untuk menentukan lokasinya, atau pilih berkas lain manual sebagai cadangan di Pengaturan."
        ))
    }
}

/// Ambil daftar calon lokasi database ARKAS dari server
/// memakai sesi login, tanpa mengambil sandinya.
fn ambil_lokasi_server(tujuan: &TujuanCfg) -> Result<Vec<String>, String> {
    let hasil = agen_akun(
        "saya",
        vec![
            ("MYSCHOOL_URL".into(), tujuan.url.clone()),
            ("SINKRON_SESI".into(), buka_teks(&tujuan.sesi_token)?),
        ],
    )?;
    Ok(daftar_lokasi_server(&hasil))
}

/// Ambil sandi database ARKAS dan calon lokasinya dari
/// server memakai sesi login. Sandi hanya hidup di memori
/// pemanggil.
fn ambil_sandi_server(tujuan: &TujuanCfg) -> Result<(String, Vec<String>), String> {
    let hasil = agen_akun(
        "ambil-sandi",
        vec![
            ("MYSCHOOL_URL".into(), tujuan.url.clone()),
            ("SINKRON_SESI".into(), buka_teks(&tujuan.sesi_token)?),
        ],
    )?;
    let sandi = hasil["sandi"].as_str().unwrap_or("");
    if sandi.is_empty() {
        return Err("Server tidak memberi sandi ARKAS. Minta Admin memeriksa halaman Sinkron Desktop.".into());
    }
    Ok((sandi.to_string(), daftar_lokasi_server(&hasil)))
}

// ── Riwayat sinkron terakhir ──────────────────────────────────

#[derive(Serialize, Deserialize, Clone)]
struct Riwayat {
    jenis: String,   // "dapodik" | "arkas"
    perintah: String,
    /// Detik sejak epoch; tampilan yang memformat tanggalnya.
    waktu: u64,
    berhasil: bool,
    ringkasan: Vec<String>,
}

fn path_riwayat() -> PathBuf {
    folder_pengaturan().join("riwayat.json")
}

fn muat_riwayat_list() -> Vec<Riwayat> {
    std::fs::read_to_string(path_riwayat())
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<Riwayat>>(&t).ok())
        .unwrap_or_default()
}

fn catat_riwayat(item: Riwayat) {
    let mut daftar = muat_riwayat_list();
    daftar.insert(0, item);
    daftar.truncate(20);
    let _ = std::fs::create_dir_all(folder_pengaturan());
    if let Ok(teks) = serde_json::to_string_pretty(&daftar) {
        let _ = std::fs::write(path_riwayat(), teks);
    }
}

#[tauri::command]
fn muat_riwayat() -> Vec<Riwayat> {
    muat_riwayat_list()
}

// ── Tes koneksi ───────────────────────────────────────────────

fn alamat_dari_url(url: &str) -> Option<(String, u16)> {
    let tanpa_skema = url
        .strip_prefix("https://")
        .map(|s| (s, 443u16))
        .or_else(|| url.strip_prefix("http://").map(|s| (s, 80u16)))
        .unwrap_or((url, 80));
    let hostport = tanpa_skema.0.split('/').next().unwrap_or("");
    if let Some((host, port)) = hostport.rsplit_once(':') {
        if let Ok(p) = port.parse::<u16>() {
            return Some((host.to_string(), p));
        }
    }
    if hostport.is_empty() {
        None
    } else {
        Some((hostport.to_string(), tanpa_skema.1))
    }
}

fn tes_tcp(host: &str, port: u16, nama: &str) -> Result<String, String> {
    let alamat = format!("{host}:{port}")
        .to_socket_addrs()
        .map_err(|e| format!("Alamat {nama} ({host}) tidak dikenal: {e}"))?
        .next()
        .ok_or_else(|| format!("Alamat {nama} ({host}) tidak dikenal."))?;
    TcpStream::connect_timeout(&alamat, Duration::from_secs(5)).map_err(|e| {
        format!("Tidak bisa menghubungi {nama} di {host}:{port} — {e}. Periksa alamatnya dan apakah aplikasinya sedang berjalan.")
    })?;
    Ok(format!("Terhubung ke {nama} di {host}:{port}."))
}

/// jenis: "myschool" | "dapodik" | "arkas".
/// Ini tes jangkauan alamat; token diperiksa saat sinkron berjalan
/// (untuk Dapodik ada tombol Tes Koneksi khusus di halaman Dapodik
/// yang bertanya langsung ke WebService lewat agen).
#[tauri::command]
fn tes_koneksi(jenis: String) -> Result<String, String> {
    let s = muat_settings();
    match jenis.as_str() {
        "myschool" => {
            let tujuan = s.tujuan_aktif();
            if !tujuan.sesi_token.is_empty() {
                let hasil = agen_akun(
                    "saya",
                    vec![
                        ("MYSCHOOL_URL".into(), tujuan.url.clone()),
                        ("SINKRON_SESI".into(), buka_teks(&tujuan.sesi_token)?),
                    ],
                )?;
                let operator = hasil["pengguna"]["nama"].as_str().unwrap_or("operator");
                let sekolah = hasil["sekolah"]["nama_sekolah"].as_str().unwrap_or("");
                return Ok(format!(
                    "Terhubung ke MySchool. Masuk sebagai {operator} ({sekolah})."
                ));
            }
            let url = tujuan.url;
            let (host, port) = alamat_dari_url(&url)
                .ok_or_else(|| format!("Alamat MySchool tidak terbaca: {url}"))?;
            tes_tcp(&host, port, "MySchool")
        }
        "dapodik" => {
            let port: u16 = s
                .dapodik
                .port
                .parse()
                .map_err(|_| format!("Port Dapodik tidak terbaca: {}", s.dapodik.port))?;
            tes_tcp(&s.dapodik.host, port, "WebService Dapodik")
        }
        "arkas" => {
            let tujuan = s.tujuan_aktif();
            if !tujuan.sesi_token.is_empty() {
                // Daftar lokasi terbaru diambil dari server
                // tanpa mengambil sandinya.
                let lokasi = ambil_lokasi_server(&tujuan)?;
                let (jalur, dari_server) = cari_database_arkas(&lokasi, &s.db_path)?;
                let mut s = s.clone();
                if let Some(cfg) = s.tujuan_cfg.get_mut(&s.tujuan) {
                    cfg.arkas_lokasi = lokasi;
                }
                s.db_path = jalur.to_string_lossy().into_owned();
                let _ = simpan_settings(&s);
                return Ok(if dari_server {
                    format!(
                        "Berkas database ARKAS ditemukan dari lokasi Admin: {}",
                        jalur.to_string_lossy()
                    )
                } else {
                    format!(
                        "Berkas database ARKAS ditemukan dari pilihan manual: {}",
                        jalur.to_string_lossy()
                    )
                });
            }
            let (jalur, _) = cari_database_arkas(&[], &s.db_path)?;
            Ok(format!(
                "Berkas database ARKAS ditemukan: {}",
                jalur.to_string_lossy()
            ))
        }
        _ => Err(format!("Jenis tes tidak dikenal: {jenis}")),
    }
}

#[tauri::command]
async fn pilih_berkas_db(app: AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let hasil = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("Database ARKAS", &["db"])
            .blocking_pick_file()
    })
    .await
    .ok()
    .flatten();
    hasil.map(|p| p.to_string())
}

// ── Menjalankan agen ──────────────────────────────────────────

#[derive(Default)]
struct Keadaan {
    berjalan: Mutex<bool>,
}

#[derive(Serialize, Clone)]
struct BarisAgen {
    jenis: String,
    perintah: String,
    baris: String,
}

#[derive(Serialize, Clone)]
struct SelesaiAgen {
    jenis: String,
    perintah: String,
    berhasil: bool,
    ringkasan: Vec<String>,
}

/// Calon lokasi exe pendamping mesin sinkron. Pemasang NSIS
/// per pengguna menaruhnya di samping aplikasi, tetapi nama
/// berkasnya bisa tetap membawa akhiran arsitektur dan
/// foldernya bisa bergeser (mis. jalan dari pintasan lama),
/// jadi semua kemungkinan itu dicari berurutan.
fn calon_program_agen() -> Vec<PathBuf> {
    let nama: Vec<&str> = if cfg!(windows) {
        vec!["sinkron-agen.exe", "sinkron-agen-x86_64-pc-windows-msvc.exe"]
    } else {
        vec!["sinkron-agen", "sinkron-agen-x86_64-unknown-linux-gnu"]
    };
    let mut dasar: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(folder) = exe.parent() {
            dasar.push(folder.to_path_buf());
            if let Some(induk) = folder.parent() {
                dasar.push(induk.to_path_buf());
            }
        }
    }
    // Folder pemasangan per pengguna yang lazim, untuk berjaga
    // bila aplikasi dijalankan dari salinan di tempat lain.
    for penanda in ["LOCALAPPDATA", "APPDATA"] {
        if let Ok(akar) = std::env::var(penanda) {
            dasar.push(PathBuf::from(&akar).join("Sinkron MySchool"));
            dasar.push(PathBuf::from(&akar).join("Programs").join("Sinkron MySchool"));
        }
    }
    let mut calon: Vec<PathBuf> = Vec::new();
    for folder in dasar {
        for n in &nama {
            calon.push(folder.join(n));
            calon.push(folder.join("binaries").join(n));
        }
    }
    // Buang duplikat tanpa mengubah urutan: folder aplikasi
    // sendiri selalu dicoba lebih dulu daripada folder lain.
    let mut unik: Vec<PathBuf> = Vec::new();
    for c in calon {
        if !unik.contains(&c) {
            unik.push(c);
        }
    }
    unik
}

/// Program agen: exe pendamping di samping aplikasi (bentuk
/// terpasang). Bila tidak ada (pengembangan), jalankan berkas
/// Python-nya langsung dari folder `agen/`.
fn program_agen(mode: &str) -> Result<(String, Vec<String>), String> {
    for pendamping in calon_program_agen() {
        let ada = pendamping.is_file()
            && std::fs::metadata(&pendamping).map(|m| m.len() > 0).unwrap_or(false);
        if ada {
            return Ok((pendamping.to_string_lossy().into_owned(), vec![mode.into()]));
        }
    }
    // Pengembangan: cari agen/agen_main.py dari folder kerja dan
    // dari lokasi exe ke atas.
    let mut calon: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        calon.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut f = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..5 {
            match f {
                Some(ref p) => {
                    calon.push(p.clone());
                    f = p.parent().map(|x| x.to_path_buf());
                }
                None => break,
            }
        }
    }
    for dasar in calon {
        let skrip = dasar.join("agen").join("agen_main.py");
        if skrip.is_file() {
            let (python, awal): (&str, Vec<String>) = if cfg!(windows) {
                ("py", vec!["-3.11".into()])
            } else {
                ("python3", vec![])
            };
            let mut argumen = awal;
            argumen.push(skrip.to_string_lossy().into_owned());
            argumen.push(mode.into());
            return Ok((python.into(), argumen));
        }
    }
    let folder_aplikasi = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|f| f.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "folder aplikasi".into());
    Err(format!(
        "Mesin sinkron (sinkron-agen.exe) tidak ditemukan di samping aplikasi ({folder_aplikasi}). Pasang ulang aplikasi dari pemasang resminya di halaman Releases, jangan menjalankan berkas aplikasi sendirian."
    ))
}

fn baris_ringkasan(baris: &str) -> bool {
    let b = baris.trim();
    if b.is_empty() || b.starts_with("REKAP_JSON:") {
        return false;
    }
    let kecil = b.to_lowercase();
    [
        "berhasil", "gagal", "kesalahan", "error", "selesai", "rekap",
        "dilewati", "terkirim", "catatan:", "tidak bisa", "ditolak",
    ]
    .iter()
    .any(|k| kecil.contains(k))
        || b.starts_with("  ")
}

/// Jalankan satu pekerjaan agen. Keluaran dialirkan per baris ke
/// tampilan lewat kejadian `agen-baris`; akhir pekerjaan lewat
/// `agen-selesai` sekaligus dicatat ke riwayat.
///
/// jenis "arkas": perintah diabaikan; `penuh` dan `sandi_sesi`
/// (kata sandi yang diketik operator untuk sesi ini, tidak
/// disimpan kecuali pengaturan simpan sandi aktif).
/// jenis "dapodik": perintah tes|tarik|sinkron|kirim-nilai|cek-nilai,
/// `kering` = simulasi, `rombel` = saringan kirim nilai.
#[tauri::command]
fn jalankan(
    app: AppHandle,
    keadaan: State<'_, Keadaan>,
    jenis: String,
    perintah: String,
    kering: bool,
    penuh: bool,
    rombel: String,
    sandi_sesi: String,
) -> Result<(), String> {
    {
        let mut berjalan = keadaan.berjalan.lock().unwrap();
        if *berjalan {
            return Err("Sinkron lain masih berjalan. Tunggu sampai selesai.".into());
        }
        *berjalan = true;
    }
    let hasil = siapkan_jalankan(&app, &jenis, &perintah, kering, penuh, &rombel, &sandi_sesi);
    if hasil.is_err() {
        *keadaan.berjalan.lock().unwrap() = false;
    }
    hasil
}

fn siapkan_jalankan(
    app: &AppHandle,
    jenis: &str,
    perintah: &str,
    kering: bool,
    penuh: bool,
    rombel: &str,
    sandi_sesi: &str,
) -> Result<(), String> {
    let mut s = muat_settings();
    let tujuan = s.tujuan_aktif();
    // Kunci sinkron: token sesi login operator bila sudah
    // masuk, token manual lama sebagai cadangan.
    let sudah_login = !tujuan.sesi_token.is_empty();
    let token_myschool = if sudah_login {
        buka_teks(&tujuan.sesi_token)?
    } else {
        buka_teks(&tujuan.token)?
    };

    let (program, argumen, env): (String, Vec<String>, Vec<(String, String)>) =
        match jenis {
            "arkas" => {
                if token_myschool.is_empty() {
                    return Err("Belum masuk sebagai operator. Masuk dulu di Pengaturan.".into());
                }
                // Sudah login: calon lokasi diambil dari server
                // dan berkasnya dicari sendiri; sandi diambil
                // sesudah berkas ketemu supaya catatan
                // pengambilan tidak terisi percuma. Belum login:
                // jalan lama (berkas manual dan sandi sesi atau
                // sandi tersimpan).
                let (sandi, db_path) = if sudah_login {
                    let lokasi_awal = ambil_lokasi_server(&tujuan)?;
                    cari_database_arkas(&lokasi_awal, &s.db_path)?;
                    let (sandi, lokasi) = ambil_sandi_server(&tujuan)?;
                    let (jalur, _) = cari_database_arkas(&lokasi, &s.db_path)?;
                    if let Some(cfg) = s.tujuan_cfg.get_mut(&s.tujuan) {
                        cfg.arkas_lokasi = lokasi;
                    }
                    s.db_path = jalur.to_string_lossy().into_owned();
                    let _ = simpan_settings(&s);
                    (sandi, s.db_path.clone())
                } else {
                    let (jalur, _) = cari_database_arkas(&[], &s.db_path)?;
                    let sandi = if !sandi_sesi.is_empty() {
                        sandi_sesi.to_string()
                    } else if s.simpan_sandi {
                        buka_teks(&s.sandi_terenkripsi)?
                    } else {
                        String::new()
                    };
                    (sandi, jalur.to_string_lossy().into_owned())
                };
                if sandi.is_empty() {
                    return Err("Kata sandi database ARKAS belum diisi. Masuk sebagai operator supaya sandi diambil dari server.".into());
                }
                let (program, mut argumen) = program_agen("arkas")?;
                argumen.push("--db".into());
                argumen.push(db_path);
                argumen.push("--url".into());
                argumen.push(tujuan.url.clone());
                if penuh {
                    argumen.push("--penuh".into());
                }
                let env = vec![
                    ("ARKAS_PASSWORD".into(), sandi),
                    ("BOS_TOKEN".into(), token_myschool),
                ];
                (program, argumen, env)
            }
            "dapodik" => {
                if !["tes", "tarik", "sinkron", "kirim-nilai", "cek-nilai"].contains(&perintah) {
                    return Err(format!("Perintah Dapodik tidak dikenal: {perintah}"));
                }
                if ["sinkron", "kirim-nilai", "cek-nilai"].contains(&perintah)
                    && token_myschool.is_empty()
                {
                    return Err("Belum masuk sebagai operator. Masuk dulu di Pengaturan.".into());
                }
                let (program, mut argumen) = program_agen("dapodik")?;
                argumen.push(perintah.into());
                if kering {
                    argumen.push("--kering".into());
                }
                if !rombel.trim().is_empty() {
                    argumen.push("--rombel".into());
                    argumen.push(rombel.trim().into());
                }
                let env = vec![
                    ("DAPODIK_HOST".into(), s.dapodik.host.clone()),
                    ("DAPODIK_PORT".into(), s.dapodik.port.clone()),
                    ("DAPODIK_TOKEN".into(), buka_teks(&s.dapodik.token)?),
                    ("DAPODIK_NPSN".into(), s.dapodik.npsn.clone()),
                    ("SEMESTER_DAPODIK".into(), s.dapodik.semester.clone()),
                    ("KKM_KOGNITIF".into(), s.dapodik.kkm.clone()),
                    ("MYSCHOOL_URL".into(), tujuan.url.clone()),
                    ("MYSCHOOL_TOKEN".into(), token_myschool),
                ];
                (program, argumen, env)
            }
            _ => return Err(format!("Jenis sinkron tidak dikenal: {jenis}")),
        };

    let app = app.clone();
    let jenis = jenis.to_string();
    let perintah = if jenis == "arkas" { "sinkron".to_string() } else { perintah.to_string() };
    std::thread::spawn(move || {
        let mut ringkasan: Vec<String> = Vec::new();
        let kirim_baris = |app: &AppHandle, baris: &str, ringkasan: &mut Vec<String>| {
            if baris_ringkasan(baris) {
                ringkasan.push(baris.trim().to_string());
                if ringkasan.len() > 14 {
                    ringkasan.remove(0);
                }
            }
            let _ = app.emit(
                "agen-baris",
                BarisAgen {
                    jenis: jenis.clone(),
                    perintah: perintah.clone(),
                    baris: baris.to_string(),
                },
            );
        };

        let mut perintah_proses = Command::new(&program);
        perintah_proses
            .args(&argumen)
            .envs(env.iter().cloned())
            .env("PYTHONUNBUFFERED", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: jangan munculkan jendela hitam.
            perintah_proses.creation_flags(0x0800_0000);
        }

        let berhasil = match perintah_proses.spawn() {
            Ok(mut anak) => {
                let stdout = anak.stdout.take();
                let stderr = anak.stderr.take();
                let (tx, rx) = std::sync::mpsc::channel::<String>();
                let mut penampung = Vec::new();
                for pipa in [stdout.map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
                             stderr.map(|p| Box::new(p) as Box<dyn std::io::Read + Send>)]
                {
                    if let Some(pipa) = pipa {
                        let tx = tx.clone();
                        penampung.push(std::thread::spawn(move || {
                            for baris in BufReader::new(pipa).lines() {
                                match baris {
                                    Ok(b) => {
                                        let _ = tx.send(b);
                                    }
                                    Err(_) => break,
                                }
                            }
                        }));
                    }
                }
                drop(tx);
                for baris in rx {
                    kirim_baris(&app, &baris, &mut ringkasan);
                }
                for t in penampung {
                    let _ = t.join();
                }
                anak.wait().map(|st| st.success()).unwrap_or(false)
            }
            Err(e) => {
                kirim_baris(
                    &app,
                    &format!("Gagal memulai mesin sinkron: {e}"),
                    &mut ringkasan,
                );
                false
            }
        };

        catat_riwayat(Riwayat {
            jenis: jenis.clone(),
            perintah: perintah.clone(),
            waktu: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            berhasil,
            ringkasan: ringkasan.clone(),
        });
        if let Some(keadaan) = app.try_state::<Keadaan>() {
            *keadaan.berjalan.lock().unwrap() = false;
        }
        let _ = app.emit(
            "agen-selesai",
            SelesaiAgen { jenis, perintah, berhasil, ringkasan },
        );
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn penanda_lingkungan_dikembangkan() {
        std::env::set_var("ARKAS_UJI_FOLDER", "C:\\DataUji");
        let jalur = kembangkan_lokasi("%ARKAS_UJI_FOLDER%\\Arkas\\arkas.db");
        assert_eq!(jalur, PathBuf::from("C:\\DataUji\\Arkas\\arkas.db"));
    }

    #[test]
    fn calon_program_agen_mencakup_nama_pendamping() {
        let calon = calon_program_agen();
        assert!(calon.iter().any(|c| {
            c.file_name().map(|n| n.to_string_lossy().starts_with("sinkron-agen")).unwrap_or(false)
        }));
    }

    #[test]
    fn calon_pertama_yang_ada_dipakai_dan_manual_cadangan() {
        let folder = std::env::temp_dir().join("sinkron-myschool-uji-lokasi");
        let _ = std::fs::create_dir_all(&folder);
        let berkas = folder.join("arkas.db");
        std::fs::write(&berkas, b"uji").unwrap();
        let calon = vec![
            folder.join("tidak-ada.db").to_string_lossy().into_owned(),
            folder.to_string_lossy().into_owned(),
        ];
        let (jalur, dari_server) = cari_database_arkas(&calon, "").unwrap();
        assert_eq!(jalur, berkas);
        assert!(dari_server);

        let (jalur, dari_server) =
            cari_database_arkas(&["C:\\TidakAda\\arkas.db".into()], &berkas.to_string_lossy())
                .unwrap();
        assert_eq!(jalur, berkas);
        assert!(!dari_server);

        let galat = cari_database_arkas(&["C:\\TidakAda\\arkas.db".into()], "").unwrap_err();
        assert!(galat.contains("C:\\TidakAda\\arkas.db"));
        assert!(galat.contains("Hubungi Admin"));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Keadaan::default())
        .invoke_handler(tauri::generate_handler![
            muat_pengaturan,
            simpan_pengaturan,
            login_operator,
            keluar_operator,
            muat_riwayat,
            tes_koneksi,
            pilih_berkas_db,
            jalankan
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan aplikasi Sinkron MySchool");
}

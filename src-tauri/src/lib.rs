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

#[derive(Serialize, Deserialize, Clone)]
struct TujuanCfg {
    url: String,
    /// Token dalam bentuk tersimpan (terenkripsi `dpapi1:...`).
    #[serde(default)]
    token: String,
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
            TujuanCfg { url: URL_HOSTING.into(), token: String::new() },
        );
        tujuan_cfg.insert(
            "lokal".into(),
            TujuanCfg { url: URL_LOKAL.into(), token: String::new() },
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
                token: String::new(),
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
            token: String::new(),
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
        let _ = LocalFree(Some(HLOCAL(keluar.pbData as *mut std::ffi::c_void)));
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
}

#[derive(Deserialize)]
struct SettingsInput {
    db_path: String,
    tujuan: String,
    url_hosting: String,
    url_lokal: String,
    /// Token baru; kosong berarti "tidak diganti".
    token_hosting: String,
    token_lokal: String,
    hapus_token_hosting: bool,
    hapus_token_lokal: bool,
    dapodik_host: String,
    dapodik_port: String,
    token_dapodik: String,
    hapus_token_dapodik: bool,
    npsn: String,
    semester: String,
    kkm: String,
    simpan_sandi: bool,
    /// Kata sandi ARKAS baru untuk disimpan; kosong = tidak diganti.
    sandi: String,
}

fn settings_view(s: &Settings) -> SettingsView {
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

    for (nama, url, token_baru, hapus) in [
        ("hosting", input.url_hosting, input.token_hosting, input.hapus_token_hosting),
        ("lokal", input.url_lokal, input.token_lokal, input.hapus_token_lokal),
    ] {
        let cfg = s.tujuan_cfg.entry(nama.into()).or_insert(TujuanCfg {
            url: String::new(),
            token: String::new(),
        });
        cfg.url = url.trim().trim_end_matches('/').to_string();
        if hapus {
            cfg.token = String::new();
        } else if !token_baru.trim().is_empty() {
            cfg.token = lindungi_teks(token_baru.trim())?;
        }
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

    s.simpan_sandi = input.simpan_sandi;
    if !input.simpan_sandi {
        s.sandi_terenkripsi = String::new();
    } else if !input.sandi.is_empty() {
        s.sandi_terenkripsi = lindungi_teks(&input.sandi)?;
    }

    simpan_settings(&s)?;
    Ok(settings_view(&s))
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
            let url = s.tujuan_aktif().url;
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
            if s.db_path.is_empty() {
                return Err("Berkas database ARKAS belum dipilih.".into());
            }
            if PathBuf::from(&s.db_path).is_file() {
                Ok(format!("Berkas database ARKAS ditemukan: {}", s.db_path))
            } else {
                Err(format!(
                    "Berkas database ARKAS tidak ditemukan: {}. Periksa lokasinya (biasanya di %APPDATA%\\Arkas\\arkas.db).",
                    s.db_path
                ))
            }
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

/// Program agen: exe pendamping di samping aplikasi (bentuk
/// terpasang). Bila tidak ada (pengembangan), jalankan berkas
/// Python-nya langsung dari folder `agen/`.
fn program_agen(mode: &str) -> Result<(String, Vec<String>), String> {
    let nama_exe = if cfg!(windows) { "sinkron-agen.exe" } else { "sinkron-agen" };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(folder) = exe.parent() {
            let pendamping = folder.join(nama_exe);
            if pendamping.is_file() {
                return Ok((pendamping.to_string_lossy().into_owned(), vec![mode.into()]));
            }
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
    Err("Mesin sinkron (sinkron-agen.exe) tidak ditemukan di samping aplikasi. Pasang ulang aplikasi dari pemasang resminya.".into())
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
    let s = muat_settings();
    let tujuan = s.tujuan_aktif();
    let token_myschool = buka_teks(&tujuan.token)?;

    let (program, mut argumen, env): (String, Vec<String>, Vec<(String, String)>) =
        match jenis {
            "arkas" => {
                if s.db_path.is_empty() {
                    return Err("Berkas database ARKAS belum dipilih. Buka Pengaturan dulu.".into());
                }
                if token_myschool.is_empty() {
                    return Err("Token sekolah belum diisi. Buka Pengaturan dulu.".into());
                }
                let sandi = if !sandi_sesi.is_empty() {
                    sandi_sesi.to_string()
                } else if s.simpan_sandi {
                    buka_teks(&s.sandi_terenkripsi)?
                } else {
                    String::new()
                };
                if sandi.is_empty() {
                    return Err("Kata sandi database ARKAS belum diisi.".into());
                }
                let (program, mut argumen) = program_agen("arkas")?;
                argumen.push("--db".into());
                argumen.push(s.db_path.clone());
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Keadaan::default())
        .invoke_handler(tauri::generate_handler![
            muat_pengaturan,
            simpan_pengaturan,
            muat_riwayat,
            tes_koneksi,
            pilih_berkas_db,
            jalankan
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan aplikasi Sinkron MySchool");
}

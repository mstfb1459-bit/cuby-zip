//! Ortak kontrol: süren iş, durdurma ve pencere ile komut satırının ortak kaydı.
//!
//! Pencere ile komut satırı aynı klasörü kullanır; hangisi iş yaparsa yapsın ikisi de görür
//! ve ikisi de durdurabilir.

use crate::bicim::Sonuc;
use corseus_ortak::{ikif, win};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const AD: &str = "CubyZip";

pub fn simdi() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

static HIZ: AtomicU8 = AtomicU8::new(0);

/// Çalışma hızı: 0 normal, 1 sakin (yarı kol), 2 tam hız (öteki programlara yol vermez).
pub fn hiz_koy(h: u8) {
    HIZ.store(h, Relaxed);
}
pub fn hiz() -> u8 {
    HIZ.load(Relaxed)
}
/// İşin en çok kaç kolda yürüyeceği.
pub fn kollar(en_cok: usize) -> usize {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, en_cok);
    if hiz() == 1 { n.div_ceil(2) } else { n }
}

/// Bu kol öteki programların önüne geçmesin.
pub fn nazik() {
    if hiz() == 2 {
        return;
    }
    use windows_sys::Win32::System::Threading::*;
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[derive(Default)]
pub struct Kontrol {
    dur: AtomicBool,
    toplam: AtomicU64,
    biten: AtomicU64,
    metin: Mutex<(String, String)>,
}

impl Kontrol {
    pub fn durdu(&self) -> bool {
        self.dur.load(Relaxed)
    }
    pub fn durdur(&self) {
        self.dur.store(true, Relaxed);
    }
    pub fn toplam(&self, t: u64) {
        self.biten.store(0, Relaxed);
        self.toplam.store(t, Relaxed);
    }
    pub fn ilerle(&self, n: u64) {
        self.biten.fetch_add(n, Relaxed);
    }
    pub fn asama(&self, s: &str) {
        let mut m = self.metin.lock().unwrap();
        m.0 = s.into();
        m.1.clear();
    }
    pub fn dosya(&self, s: &str) {
        self.metin.lock().unwrap().1 = s.into();
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Kim {
    Sen,
    #[serde(alias = "Opus", alias = "Asistan")]
    Komut,
}

impl Kim {
    pub fn ad(self) -> &'static str {
        match self {
            Kim::Sen => corseus_ortak::dil::iki("Sen", "You"),
            Kim::Komut => corseus_ortak::dil::iki("Komut", "Command"),
        }
    }
}

/// Süren işin iki tarafa da görünen hâli.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Durum {
    pub no: u64,
    pub kim: Kim,
    pub ad: String,
    pub asama: String,
    pub dosya: String,
    pub biten: u64,
    pub toplam: u64,
    pub basladi: u64,
    pub duruyor: bool,
    /// Disk taraması gibi arka plan işi: istenen iş gelince çekilir, sonra kaldığı yerden sürer.
    #[serde(default)]
    pub arka: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Kayit {
    pub z: u64,
    pub kim: Kim,
    pub ne: String,
    pub iyi: bool,
}

pub fn klasor() -> PathBuf {
    let k = win::veri_klasoru(AD);
    let _ = fs::create_dir_all(&k);
    k
}

/// Yarım dosya görünmesin: önce yanına yaz, sonra yerine geçir.
pub fn guvenli_yaz(yol: &Path, b: &[u8]) -> std::io::Result<()> {
    let g = yol.with_extension(format!("{}-{}", std::process::id(), "yeni"));
    fs::write(&g, b)?;
    let mut s = Ok(());
    for _ in 0..10 {
        s = fs::rename(&g, yol);
        if s.is_ok() {
            return s;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let _ = fs::remove_file(&g);
    s
}

fn kilit(ad: &str) -> std::io::Result<File> {
    OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(klasor().join(ad))
}

/// Kısa süreli ortak kilit; liste dosyaları aynı anda iki yerden değişmesin.
fn kilitle(ad: &str) -> Option<File> {
    for _ in 0..200 {
        if let Ok(k) = kilit(ad) {
            return Some(k);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

/// Süren iş. Bırakılınca biter ve öteki taraf bunu görür.
pub struct Surec {
    pub k: Arc<Kontrol>,
    pub kim: Kim,
    kapan: Arc<AtomicBool>,
    izci: Option<std::thread::JoinHandle<()>>,
    _kilit: File,
}

/// Tarama yarım kaldıysa duran iz. İçinde `SURDUR` yazıyorsa başka işe yer verdi, iş bitince sürer.
pub fn yarim_tarama() -> PathBuf {
    klasor().join("tarama-yarim")
}
pub const SURDUR: &str = "surdur";
pub fn tarama_surecek() -> bool {
    fs::read_to_string(yarim_tarama()).is_ok_and(|s| s == SURDUR)
}

pub fn basla(kim: Kim, ad: &str) -> Sonuc<Surec> {
    baslat(kim, ad, false)
}
/// Arka plan işi: başka iş istenince yerini ona bırakır.
pub fn basla_arka(kim: Kim, ad: &str) -> Sonuc<Surec> {
    baslat(kim, ad, true)
}

fn baslat(kim: Kim, ad: &str, arka: bool) -> Sonuc<Surec> {
    // Öteki taraf kilide bir an bakıyor olabilir; hemen vazgeçme.
    let al = || {
        (0..10).find_map(|i| {
            std::thread::sleep(Duration::from_millis(i * 5));
            kilit("is.kilit").ok()
        })
    };
    let mut kilit = al();
    if kilit.is_none() && !arka && durum().is_some_and(|s| s.arka) {
        let _ = fs::write(yarim_tarama(), SURDUR);
        let t = std::time::Instant::now();
        while kilit.is_none() && t.elapsed().as_secs() < 20 && durum().is_none_or(|s| s.arka) {
            durdur();
            kilit = al();
        }
    }
    let Some(kilit) = kilit else {
        let s = durum();
        return Err(match s {
            Some(s) => ikif!("Önce süren iş bitsin: {} ({})", "Another job is still running: {} ({})", s.ad, s.kim.ad()),
            None => ikif!("Önce süren iş bitsin.", "Another job is still running."),
        });
    };
    let k = Arc::new(Kontrol::default());
    let kapan = Arc::new(AtomicBool::new(false));
    let d = klasor();
    let no = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
    let (k2, kapan2, ad) = (k.clone(), kapan.clone(), ad.to_string());
    let basladi = simdi();
    let yaz = move |k: &Kontrol, onceki: &mut Option<Durum>| {
        let m = k.metin.lock().unwrap().clone();
        let s = Durum {
            no,
            kim,
            ad: ad.clone(),
            asama: m.0,
            dosya: m.1,
            biten: k.biten.load(Relaxed),
            toplam: k.toplam.load(Relaxed),
            basladi,
            duruyor: k.durdu(),
            arka,
        };
        if onceki.as_ref() != Some(&s) {
            let _ = guvenli_yaz(&klasor().join("is.json"), &serde_json::to_vec(&s).unwrap_or_default());
            *onceki = Some(s);
        }
    };
    let mut onceki = None;
    yaz(&k, &mut onceki);
    let izci = std::thread::spawn(move || {
        while !kapan2.load(Relaxed) {
            // Dur isteği yalnız bu iş içinse geçerli; eskiden kalan istek yeni işi durdurmaz.
            if fs::read_to_string(d.join("dur")).is_ok_and(|s| s.trim() == no.to_string()) {
                k2.durdur();
            }
            yaz(&k2, &mut onceki);
            std::thread::park_timeout(Duration::from_millis(250));
        }
        let _ = fs::remove_file(d.join("is.json"));
        let _ = fs::remove_file(d.join("dur"));
    });
    Ok(Surec { k, kim, kapan, izci: Some(izci), _kilit: kilit })
}

impl Drop for Surec {
    fn drop(&mut self) {
        self.kapan.store(true, Relaxed);
        if let Some(i) = self.izci.take() {
            i.thread().unpark();
            let _ = i.join();
        }
    }
}

/// Şu an süren iş (hangi taraf başlatmış olursa olsun).
pub fn durum() -> Option<Durum> {
    let s: Durum = serde_json::from_slice(&fs::read(klasor().join("is.json")).ok()?).ok()?;
    // Program çökmüşse dosya kalmış olabilir; kilit boştaysa iş yoktur.
    if kilit("is.kilit").is_ok() { None } else { Some(s) }
}

/// Süren işi kim başlattıysa başlatsın durdurur.
pub fn durdur() -> bool {
    durum().is_some_and(|s| fs::write(klasor().join("dur"), s.no.to_string()).is_ok())
}

pub fn kaydet(kim: Kim, ne: &str, iyi: bool) {
    let y = klasor().join("kayit.jsonl");
    let _k = kilitle("kayit.kilit");
    if fs::metadata(&y).is_ok_and(|m| m.len() > 1 << 20) {
        let v = fs::read_to_string(&y).unwrap_or_default();
        let s: Vec<&str> = v.lines().rev().take(1000).collect();
        let _ = guvenli_yaz(&y, (s.into_iter().rev().collect::<Vec<_>>().join("\n") + "\n").as_bytes());
    }
    if let Ok(mut d) = OpenOptions::new().create(true).append(true).open(&y) {
        let _ = writeln!(d, "{}", serde_json::to_string(&Kayit { z: simdi(), kim, ne: ne.into(), iyi }).unwrap_or_default());
    }
}

/// Kaydı boşaltır; paketlere dokunmaz.
pub fn kaydi_temizle() -> std::io::Result<()> {
    let _k = kilitle("kayit.kilit");
    guvenli_yaz(&klasor().join("kayit.jsonl"), b"")
}

/// Son kayıtlar, yeniden eskiye.
pub fn kayitlar(n: usize) -> Vec<Kayit> {
    let v = fs::read_to_string(klasor().join("kayit.jsonl")).unwrap_or_default();
    v.lines().rev().filter_map(|s| serde_json::from_str(s).ok()).take(n).collect()
}

/// 1.234.567 bayt → "1,2 MB"
pub fn boy(b: u64) -> String {
    let (d, a) = match b {
        0..=1023 => return format!("{b} B"),
        1024..=1_048_575 => (b as f64 / 1024.0, "KB"),
        1_048_576..=1_073_741_823 => (b as f64 / 1_048_576.0, "MB"),
        _ => (b as f64 / 1_073_741_824.0, "GB"),
    };
    let s = if d >= 100.0 { format!("{d:.0}") } else { format!("{d:.1}") };
    if corseus_ortak::dil::ingilizce() { format!("{s} {a}") } else { format!("{} {a}", s.replace('.', ",")) }
}

/// "4,2 kat"
pub fn kat(asil: u64, simdi: u64) -> String {
    let k = asil as f64 / simdi.max(1) as f64;
    let s = format!("{k:.1}");
    ikif!("{} kat", "{}x", if corseus_ortak::dil::ingilizce() { s } else { s.replace('.', ",") })
}

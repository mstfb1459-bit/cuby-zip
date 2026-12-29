//! Pencerenin arkası: işler, okuma, arama ve disktekini izleme. Pencere hiçbir zaman beklemez.
//! Komut satırından ve Gezgin'den gelen iş de aynı izleyiciden geçip ekrana gelir.

use crate::{kabuk, pencere};
use corseus_ortak::{
    dil,
    egui::{ColorImage, Context},
    ikif, win,
};
use cuby_motor::{
    arsiv::{self, Aranan, Arsiv, Bulunan},
    bicim::{hata, UZANTI},
    hizli::{self, HizliAlan},
    is::{self, boy, kat, Durum, Kayit, Kim, Kontrol},
    oku::{self, Okuyucu},
    parca::cesit,
    yaz, Dizin, Dosya, Kip, Paket, Sonuc,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Paketten çalışma klasörüne açılmış dosya; değişirse Güncelle pakete geri yazar.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Acilan {
    pub paket: String,
    pub ic: String,
    pub yol: PathBuf,
    pub degisme: u64,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Ayar {
    pub ingilizce: Option<bool>,
    pub paket_klasoru: Option<PathBuf>,
    pub kip: Kip,
    /// Son doğrulanan hâl: paket yolu → (boyut, nesil).
    pub dogrulanan: HashMap<String, (u64, u64)>,
    pub acilanlar: Vec<Acilan>,
    pub kabuk_kapali: bool,
    pub haber_kapali: bool,
    pub sonra_dogrula: bool,
    pub cikinca_acma: bool,
    pub acilista_ac: bool,
    pub acilista_tara: bool,
    pub son_paket: Option<String>,
    /// 0 normal, 1 sakin, 2 tam hız.
    pub hiz: u8,
    pub hizli_mb: Option<u64>,
    pub diskler: Option<Vec<char>>,
}
impl Ayar {
    pub fn hizli_sinir(&self) -> u64 {
        self.hizli_mb.map_or(hizli::EN_COK, |m| m << 20)
    }
    pub fn diskler(&self) -> Vec<char> {
        self.diskler.clone().unwrap_or_else(|| vec!['C', 'D'])
    }
}

/// Ekrandaki paket ya da arşiv.
pub struct Acik {
    pub yol: String,
    pub cuby: bool,
    pub dizin: Arc<Dizin>,
    /// Dosya başına pakette kaplanan yer (yalnız .cuby).
    pub pakette: Vec<u64>,
    /// Türlere göre (asıl, pakette).
    pub turler: [(u64, u64); 5],
    pub asil: u64,
    pub boyut: u64,
    pub nesil: u64,
    pub geri_var: bool,
    okuyucu: Option<Okuyucu>,
    damga: (u64, u64),
}

pub enum Ne {
    Okunuyor,
    Yazi(String, bool),
    Resim(ColorImage, [usize; 2]),
    Yok,
    Hata(String),
}
pub struct Onizleme {
    pub ic: String,
    pub ne: Ne,
    pub ms: f32,
}

pub struct Sonuclar {
    pub soru: String,
    pub arsivler: Arc<Vec<Arsiv>>,
    pub bulunan: Vec<Bulunan>,
    pub ms: f32,
}

#[derive(Default)]
pub struct Ic {
    pub arsivler: Arc<Vec<Arsiv>>,
    pub acik: Option<Arc<Acik>>,
    pub aciliyor: Option<String>,
    pub durum: Option<Durum>,
    pub kayit: Arc<Vec<Kayit>>,
    pub onizleme: Option<Arc<Onizleme>>,
    pub sonuclar: Option<Arc<Sonuclar>>,
    pub mesajlar: Vec<(Instant, String, bool)>,
    pub ayar: Ayar,
    pub degisen: Vec<Acilan>,
    pub hizli_dolu: u64,
    pub hizli_sinir: u64,
    /// Bu pencerenin başlattığı iş; dosyaya yazılmasını beklemeden düğmeler kapanır.
    pub mesgul: bool,
    /// Bu pencerenin taraması sürüyor; düğmeleri kapatmaz.
    pub tariyor: bool,
    onizle: Option<(Arc<Acik>, usize)>,
    ara: Option<String>,
}

pub struct Cekirdek {
    ctx: Context,
    ic: Mutex<Ic>,
    pub hizli: Arc<HizliAlan>,
    oku_zil: Condvar,
    ara_zil: Condvar,
    pub kucuk: AtomicBool,
    /// Açılıştaki Gezgin isteği alındı; ilk tarama onun önüne geçmez.
    hazir: AtomicBool,
}

fn damga(y: &Path) -> (u64, u64) {
    fs::metadata(y).map_or((0, 0), |m| (m.file_size(), m.last_write_time()))
}
pub fn ad(yol: &str) -> String {
    Path::new(yol).file_stem().map_or(yol.into(), |a| a.to_string_lossy().into_owned())
}
/// Bilgisayardaki takılı diskler (sabit ve çıkarılabilir).
pub fn diskler() -> Vec<char> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let m = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| m >> i & 1 == 1)
        .map(|i| (b'A' + i) as char)
        .filter(|h| matches!(unsafe { GetDriveTypeW(win::genis(&format!("{h}:\\")).as_ptr()) }, 2 | 3))
        .collect()
}
fn dosya_adi(y: &Path) -> String {
    y.file_name().map_or_else(|| y.display().to_string(), |a| a.to_string_lossy().into_owned())
}
/// Paketin adı: klasörde klasör adı, dosyada uzantısız ad.
fn kaynak_adi(y: &Path) -> String {
    if y.is_dir() { y.file_name() } else { y.file_stem() }.map_or_else(|| "Disk".into(), |a| a.to_string_lossy().into_owned())
}
/// Birlikte paketlenenler durdukları klasörün adını alır.
fn ortak_ad(v: &[PathBuf]) -> String {
    match v {
        [y] => kaynak_adi(y),
        _ => v[0].parent().and_then(|u| u.file_name()).map_or_else(|| dil::iki("Paket", "Package").into(), |a| a.to_string_lossy().into_owned()),
    }
}
fn toplu_ad(v: &[PathBuf]) -> String {
    let ilk = v.first().map_or_else(|| "?".into(), |y| dosya_adi(y));
    if v.len() < 2 { ilk } else { ikif!("{ilk} ve {} tane daha", "{ilk} and {} more", v.len() - 1) }
}
fn cuby_mi(y: &Path) -> bool {
    y.extension().is_some_and(|u| u.eq_ignore_ascii_case(UZANTI))
}
/// Arşivi `ust` içine çıkarır; `duz` ise kendi klasörünü açmadan doğrudan oraya koyar.
fn disari_cikar(y: &Path, ust: &Path, duz: bool, k: &Kontrol) -> Sonuc<PathBuf> {
    let c = if cuby_mi(y) { oku::cikar(&Paket::ac(y)?, &[], ust, k)? } else { arsiv::cikar(&yaz::sade_yol(y), &[], ust, k)? };
    if duz && !k.durdu() {
        oku::iceri_tasi(&c, ust)?;
        return Ok(ust.into());
    }
    Ok(c)
}

/// Açılırsa çalışacak dosyalar: önce sorulur.
pub fn calisir(yol: &str) -> bool {
    const T: &[&str] = &[
        "exe", "com", "scr", "msi", "msp", "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "lnk", "url", "pif", "reg", "jar", "cpl", "msc", "py", "pyw", "appx",
        "msix", "chm", "scf", "inf", "application", "gadget", "iso", "img", "vhd", "vhdx",
    ];
    yol.rsplit_once('.').is_some_and(|(_, u)| T.iter().any(|t| u.trim_end_matches([' ', '.']).eq_ignore_ascii_case(t)))
}

impl Acik {
    fn yukle(yol: &str, hizli: &Arc<HizliAlan>) -> Sonuc<Acik> {
        let y = Path::new(yol);
        let d0 = damga(y);
        let cuby = yol.to_lowercase().ends_with(&format!(".{UZANTI}"));
        let (dizin, boyut, nesil, geri_var, okuyucu) = if cuby {
            let p = Arc::new(Paket::ac(y)?);
            (p.dizin.clone(), p.boyut, p.nesil, p.geri_var, Some(Okuyucu::yeni(p, Some(hizli.clone()))))
        } else {
            let l = arsiv::icindekiler(yol)?;
            let dosyalar = l.into_iter().map(|(yol, boyut)| Dosya { yol, boyut, degisme: 0, oznitelik: 0, parcalar: Vec::new() }).collect();
            (Arc::new(Dizin { ad: ad(yol), dosyalar, ..Default::default() }), d0.0, 0, false, None)
        };
        let pakette = if cuby { dizin.kaplanan() } else { Vec::new() };
        let mut turler = [(0, 0); 5];
        for (i, d) in dizin.dosyalar.iter().enumerate() {
            let t = &mut turler[crate::gorunum::cesit_no(cesit(&d.yol))];
            t.0 += d.boyut;
            t.1 += pakette.get(i).copied().unwrap_or(0);
        }
        Ok(Acik { yol: yol.into(), cuby, pakette, turler, asil: dizin.asil(), boyut, nesil, geri_var, okuyucu, damga: d0, dizin })
    }

    fn oku(&self, i: usize, sinir: u64) -> Sonuc<Vec<u8>> {
        let d = &self.dizin.dosyalar[i];
        match &self.okuyucu {
            Some(o) => o.oku_hepsi(d, sinir),
            None => arsiv::tek_oku(&self.yol, &d.yol, sinir),
        }
    }
}

fn ayar_yolu() -> PathBuf {
    is::klasor().join("ayar.json")
}

fn ayar_oku() -> Ayar {
    let a: Ayar = fs::read(ayar_yolu()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    dil::sec(a.ingilizce.unwrap_or_else(dil::windows_ingilizce));
    a
}

/// Kurulum programının pencere açmadan çalıştırdığı komutlar.
pub fn kurulum_komutu(komut: &str) -> bool {
    match komut {
        "--kur" => kabuk::kurulum(!ayar_oku().kabuk_kapali),
        "--kaldir" => kabuk::kaldirma(),
        _ => return false,
    }
    true
}

impl Cekirdek {
    pub fn yeni(ctx: Context, zil: kabuk::Zil) -> Arc<Cekirdek> {
        let ayar = ayar_oku();
        let hizli = Arc::new(HizliAlan::ac(is::klasor().join("hizli"), ayar.hizli_sinir()));
        is::hiz_koy(ayar.hiz);
        let c = Arc::new(Cekirdek {
            ctx,
            ic: Mutex::new(Ic { ayar, hizli_dolu: hizli.dolu(), hizli_sinir: hizli.sinir(), ..Default::default() }),
            hizli,
            oku_zil: Condvar::new(),
            ara_zil: Condvar::new(),
            kucuk: AtomicBool::new(false),
            hazir: AtomicBool::new(false),
        });
        c.kabugu_esitle();
        let c2 = c.clone();
        std::thread::spawn(move || c2.istekci(zil));
        for f in [Self::izle, Self::onizleyici, Self::arayici] {
            let c = c.clone();
            std::thread::spawn(move || f(&c));
        }
        c
    }

    pub fn ic(&self) -> MutexGuard<'_, Ic> {
        self.ic.lock().unwrap()
    }

    pub fn ayarla(&self, f: impl FnOnce(&mut Ayar)) {
        let b = {
            let mut ic = self.ic();
            f(&mut ic.ayar);
            serde_json::to_vec_pretty(&ic.ayar).unwrap_or_default()
        };
        if let Err(e) = is::guvenli_yaz(&ayar_yolu(), &b) {
            self.mesaj(ikif!("Ayar kaydedilemedi: {e}", "The setting could not be saved: {e}"), false);
        }
    }

    /// Ayarı kaydeder ve çalışan parçalara hemen uygular.
    pub fn ayarla_uygula(self: &Arc<Self>, f: impl FnOnce(&mut Ayar)) {
        self.ayarla(f);
        let a = self.ic().ayar.clone();
        is::hiz_koy(a.hiz);
        self.kabugu_esitle();
        let c = self.clone();
        std::thread::spawn(move || {
            c.hizli.sinir_koy(a.hizli_sinir());
            let (d, s) = (c.hizli.dolu(), c.hizli.sinir());
            let mut ic = c.ic();
            (ic.hizli_dolu, ic.hizli_sinir) = (d, s);
            drop(ic);
            c.ctx.request_repaint();
        });
    }

    /// Dil, paket yeri ve paketlerin bilgisi kalır; gerisi ilk hâline döner.
    pub fn varsayilan(self: &Arc<Self>) {
        self.ayarla_uygula(|s| {
            let e = std::mem::take(s);
            *s = Ayar { ingilizce: e.ingilizce, paket_klasoru: e.paket_klasoru, dogrulanan: e.dogrulanan, acilanlar: e.acilanlar, son_paket: e.son_paket, ..Default::default() };
        });
    }

    pub fn kaydi_temizle(&self) {
        match is::kaydi_temizle() {
            Ok(()) => self.mesaj(ikif!("Kayıt temizlendi.", "Log cleared."), true),
            Err(e) => self.mesaj(e.to_string(), false),
        }
    }

    /// Gezgin'deki simgeyi ve sağ tık menüsünü ayara uydurur.
    pub fn kabugu_esitle(&self) {
        let acik = !self.ic().ayar.kabuk_kapali;
        std::thread::spawn(move || kabuk::esitle(acik));
    }

    pub fn mesaj(&self, m: String, iyi: bool) {
        let mut ic = self.ic();
        ic.mesajlar.push((Instant::now(), m, iyi));
        let fazla = ic.mesajlar.len().saturating_sub(4);
        ic.mesajlar.drain(..fazla);
        drop(ic);
        self.ctx.request_repaint();
    }

    pub fn paket_klasoru(&self) -> PathBuf {
        self.ic().ayar.paket_klasoru.clone().unwrap_or_else(|| {
            if let Some(k) = std::env::var_os("CORSEUS_VERI") {
                PathBuf::from(k).join("Paketler")
            } else if Path::new("D:\\").exists() {
                "D:\\Cuby Zip Paketleri".into()
            } else {
                std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Cuby Zip Paketleri")
            }
        })
    }

    // ---- Arka kollar ----

    fn izle(self: &Arc<Self>) {
        let k = is::klasor();
        let (mut kd, mut ad) = (None, None);
        let mut son_is = Instant::now();
        let mut ilk = true;
        loop {
            let d = damga(&k.join("kayit.jsonl"));
            if kd != Some(d) {
                kd = Some(d);
                let v = Arc::new(is::kayitlar(200));
                self.ic().kayit = v;
                self.ctx.request_repaint();
            }
            let d = damga(&arsiv::depo_yolu());
            if ad != Some(d) {
                ad = Some(d);
                let v = Arc::new(arsiv::yukle());
                let mut ic = self.ic();
                ic.arsivler = v;
                // Aramanın hazır listesi eskidi; açık arama yenisiyle yinelenir.
                ic.ara = ic.sonuclar.as_ref().map(|s| s.soru.clone());
                self.ara_zil.notify_all();
                self.ctx.request_repaint();
            }
            let s = is::durum();
            let (acik, acilanlar) = {
                let mut ic = self.ic();
                if ic.durum != s {
                    ic.durum = s.clone();
                    self.ctx.request_repaint();
                }
                (ic.acik.clone(), ic.ayar.acilanlar.clone())
            };
            // Paket başka yerden değiştiyse (komut satırı gibi) yenisi okunur; yazma sürerken beklenir.
            if let Some(a) = acik.filter(|_| s.is_none()) {
                let d = damga(Path::new(&a.yol));
                if d == (0, 0) {
                    let mut ic = self.ic();
                    if ic.acik.as_ref().is_some_and(|x| x.yol == a.yol) {
                        ic.acik = None;
                    }
                    self.ctx.request_repaint();
                } else if d != a.damga {
                    self.yukle(a.yol.clone(), true);
                }
            }
            let degisen: Vec<Acilan> = acilanlar.into_iter().filter(|a| a.yol.exists() && damga(&a.yol).1 != a.degisme).collect();
            {
                let mut ic = self.ic();
                if ic.degisen != degisen {
                    ic.degisen = degisen;
                    self.ctx.request_repaint();
                }
            }
            // Başka işe yer veren tarama, iş bitince kaldığı yerden sürer.
            if s.is_some() || self.ic().mesgul {
                son_is = Instant::now();
            } else if !ilk && son_is.elapsed().as_secs() >= 2 && is::tarama_surecek() {
                son_is = Instant::now();
                self.tara();
            }
            if ilk && self.hazir.load(Relaxed) && !self.ic().mesgul {
                ilk = false;
                if self.ic().ayar.acilista_tara || !arsiv::depo_yolu().exists() || is::yarim_tarama().exists() {
                    self.tara();
                }
            }
            std::thread::sleep(Duration::from_millis(if self.kucuk.load(Relaxed) {
                2000
            } else if s.is_some() {
                250
            } else {
                600
            }));
        }
    }

    fn onizleyici(self: &Arc<Self>) {
        loop {
            let (a, i) = {
                let mut ic = self.ic();
                loop {
                    if let Some(x) = ic.onizle.take() {
                        break x;
                    }
                    ic = self.oku_zil.wait(ic).unwrap();
                }
            };
            let t = Instant::now();
            let d = &a.dizin.dosyalar[i];
            let ne = onizle(&a, i).unwrap_or_else(Ne::Hata);
            let o = Onizleme { ic: d.yol.clone(), ne, ms: t.elapsed().as_secs_f32() * 1000.0 };
            let mut ic = self.ic();
            // Bu arada başka dosya seçildiyse eski sonuç ekrana gelmez.
            if ic.onizle.is_none() && ic.onizleme.as_ref().is_some_and(|x| x.ic == o.ic) {
                ic.onizleme = Some(Arc::new(o));
            }
            drop(ic);
            self.ctx.request_repaint();
        }
    }

    fn arayici(self: &Arc<Self>) {
        let mut hazir: Option<(Arc<Vec<Arsiv>>, Aranan)> = None;
        loop {
            let (soru, v) = {
                let mut ic = self.ic();
                loop {
                    if let Some(s) = ic.ara.take() {
                        break (s, ic.arsivler.clone());
                    }
                    // Bir süre aranmazsa hazır liste bellekten bırakılır.
                    let (g, z) = self.ara_zil.wait_timeout(ic, Duration::from_secs(60)).unwrap();
                    ic = g;
                    if z.timed_out() {
                        hazir = None;
                    }
                }
            };
            if soru.trim().is_empty() {
                self.ic().sonuclar = None;
                continue;
            }
            if !hazir.as_ref().is_some_and(|(e, _)| Arc::ptr_eq(e, &v)) {
                hazir = Some((v.clone(), Aranan::yeni(&v)));
            }
            let t = Instant::now();
            let bulunan = hazir.as_ref().unwrap().1.ara(&v, &soru, 200);
            let ms = t.elapsed().as_secs_f32() * 1000.0;
            self.ic().sonuclar = Some(Arc::new(Sonuclar { soru, arsivler: v, bulunan, ms }));
            self.ctx.request_repaint();
        }
    }

    pub fn ara(&self, soru: &str) {
        self.ic().ara = Some(soru.into());
        self.ara_zil.notify_all();
    }

    pub fn onizle(&self, a: &Arc<Acik>, i: usize) {
        let mut ic = self.ic();
        ic.onizleme = Some(Arc::new(Onizleme { ic: a.dizin.dosyalar[i].yol.clone(), ne: Ne::Okunuyor, ms: 0.0 }));
        ic.onizle = Some((a.clone(), i));
        self.oku_zil.notify_all();
    }

    // ---- Paketi açma ----

    fn yukle(&self, yol: String, sessiz: bool) {
        let r = Acik::yukle(&yol, &self.hizli);
        let mut ic = self.ic();
        // Yüklenirken başka bir arşive geçildiyse bu sonuç bırakılır.
        let gecerli = if sessiz { ic.acik.as_ref().is_some_and(|a| a.yol == yol) } else { ic.aciliyor.as_ref() == Some(&yol) };
        if !gecerli {
            return;
        }
        ic.aciliyor = None;
        match r {
            Ok(a) => {
                let hatirla = !sessiz && a.cuby && ic.ayar.son_paket.as_ref() != Some(&yol);
                ic.acik = Some(Arc::new(a));
                drop(ic);
                if hatirla {
                    self.ayarla(|s| s.son_paket = Some(yol));
                }
            }
            Err(e) => {
                ic.acik = None;
                drop(ic);
                self.mesaj(e, false);
            }
        }
        self.ctx.request_repaint();
    }

    pub fn ac(self: &Arc<Self>, yol: &str) {
        let mut ic = self.ic();
        ic.aciliyor = Some(yol.into());
        ic.onizleme = None;
        drop(ic);
        let (c, yol) = (self.clone(), yol.to_string());
        std::thread::spawn(move || c.yukle(yol, false));
    }

    // ---- İşler ----

    /// Arka kolda iş çalıştırır: sıra kilidi, ortak kayıt ve sonuç iletisi burada tek yerdedir.
    fn is(self: &Arc<Self>, ad: String, f: impl FnOnce(&Arc<Cekirdek>, &Kontrol) -> Sonuc<String> + Send + 'static) {
        self.calistir(ad, false, f)
    }

    fn calistir(self: &Arc<Self>, ad: String, arka: bool, f: impl FnOnce(&Arc<Cekirdek>, &Kontrol) -> Sonuc<String> + Send + 'static) {
        let dolu = {
            let mut ic = self.ic();
            if arka {
                ic.mesgul || std::mem::replace(&mut ic.tariyor, true)
            } else {
                std::mem::replace(&mut ic.mesgul, true)
            }
        };
        if dolu {
            return self.mesaj(ikif!("Önce süren iş bitsin.", "Another job is still running."), false);
        }
        let c = self.clone();
        std::thread::spawn(move || {
            let t = Instant::now();
            match if arka { is::basla_arka(Kim::Sen, &ad) } else { is::basla(Kim::Sen, &ad) } {
                Err(e) => c.mesaj(e, false),
                Ok(s) => {
                    let r = f(&c, &s.k);
                    let durdu = s.k.durdu();
                    let cekildi = arka && durdu && is::tarama_surecek();
                    drop(s);
                    let (m, iyi) = match r {
                        Ok(m) if durdu => (ikif!("{ad}: durduruldu. {m}", "{ad}: stopped. {m}"), true),
                        Ok(m) => (format!("{ad}: {m}"), true),
                        Err(e) => (format!("{ad}: {e}"), false),
                    };
                    // Yerini başka işe bırakan tarama kaydı ve ekranı doldurmaz; bitince haber verir.
                    if !cekildi {
                        is::kaydet(Kim::Sen, &m, iyi);
                        c.mesaj(m, iyi);
                    }
                    if !arka && t.elapsed().as_secs() >= 3 && !c.ic().ayar.haber_kapali {
                        kabuk::haber(iyi);
                    }
                }
            }
            let mut ic = c.ic();
            if arka {
                ic.tariyor = false;
            } else {
                ic.mesgul = false;
            }
            ic.durum = None;
            ic.hizli_dolu = c.hizli.dolu();
            ic.hizli_sinir = c.hizli.sinir();
            let yol = ic.acik.as_ref().map(|a| (a.yol.clone(), a.damga));
            drop(ic);
            if let Some((y, _)) = yol.filter(|(y, d)| damga(Path::new(y)) != *d) {
                c.yukle(y, true);
            }
            c.ctx.request_repaint();
        });
    }

    /// Aynı işi sırayla her yola uygular; biri olmazsa ötekiler yine yapılır.
    fn her_biri(self: &Arc<Self>, tr: &'static str, en: &'static str, v: Vec<PathBuf>, f: impl Fn(&Arc<Cekirdek>, &Path, &Kontrol) -> Sonuc<String> + Send + 'static) {
        self.is(format!("{} {}", dil::iki(tr, en), toplu_ad(&v)), move |c, k| {
            let (mut iyi, mut kotu) = (Vec::new(), Vec::new());
            for y in &v {
                if k.durdu() {
                    break;
                }
                let on = if v.len() > 1 { dosya_adi(y) + ": " } else { String::new() };
                match f(c, y, k) {
                    Ok(m) => iyi.push(on + &m),
                    Err(e) => kotu.push(on + &e),
                }
            }
            let n = iyi.len();
            let m = if n > 3 { ikif!("{n} tanesi tamam.", "{n} done.") } else { iyi.join(" · ") };
            if kotu.is_empty() {
                return Ok(m);
            }
            kotu.push(m);
            Err(kotu.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))
        });
    }

    /// Verilenleri tek pakete koyar, listeye ekler ve açar.
    fn paket_kur(self: &Arc<Self>, v: &[PathBuf], hedef: &Path, kip: Kip, k: &Kontrol) -> Sonuc<String> {
        let r = if let [y] = v { yaz::paketle(y, hedef, kip, k)? } else { yaz::birlikte(v, hedef, kip, k)? };
        if !hedef.exists() {
            return Ok(r.ozet());
        }
        let hedef = yaz::sade_yol(hedef);
        arsiv::ekle(&hedef);
        let p = Paket::ac(Path::new(&hedef))?;
        let mut m = r.ozet();
        if !r.durdu {
            let (a, b) = (p.dizin.asil(), p.boyut);
                    m = if a > b { format!("{} → {}, {}. {m}", boy(a), boy(b), kat(a, b)) } else { format!("{} → {}. {m}", boy(a), boy(b)) };
        }
        drop(p);
        self.ac(&hedef);
        if !k.durdu() && self.ic().ayar.sonra_dogrula {
            m = m + ". " + &self.dogrula_yol(&hedef, k)?;
        }
        Ok(m)
    }

    /// Klasörlerin her biri ayrı paket olur; aralarında tek dosya varsa hepsi bir pakete girer.
    pub fn paketle(self: &Arc<Self>, v: Vec<PathBuf>, kip: Kip) {
        let klasor = self.paket_klasoru();
        let tek = v.len() > 1 && v.iter().any(|y| !y.is_dir());
        let ad = format!("{} {}", dil::iki("Paketle", "Pack"), toplu_ad(&v));
        self.is(ad, move |c, k| {
            fs::create_dir_all(&klasor).map_err(|e| hata(&klasor, e))?;
            let mut m = Vec::new();
            for g in v.chunks(if tek { v.len() } else { 1 }) {
                if k.durdu() {
                    break;
                }
                m.push(c.paket_kur(g, &oku::bos_ad(&klasor, &ortak_ad(g), ".cuby"), kip, k)?);
            }
            Ok(m.join(" · "))
        });
    }

    // ---- Gezgin'den ve sağ tık menülerinden gelen istekler ----

    fn istekci(self: &Arc<Self>, zil: kabuk::Zil) {
        let mut ilk = true;
        loop {
            let mut v = kabuk::istekler(ilk);
            // Çok seçimde Windows programı her dosya için ayrı çağırır; arkası kesilene dek toplanır.
            if v.iter().any(|x| x.komut != "ac") {
                loop {
                    std::thread::sleep(Duration::from_millis(500));
                    let y = kabuk::istekler(false);
                    if y.is_empty() {
                        break;
                    }
                    v.extend(y);
                }
            }
            if ilk && v.is_empty() {
                let son = Some(self.ic()).filter(|ic| ic.ayar.acilista_ac).and_then(|ic| ic.ayar.son_paket.clone());
                if let Some(y) = son.filter(|y| Path::new(y).exists()) {
                    self.ac(&y);
                }
            }
            let bos = v.is_empty();
            let mut v = v.into_iter().peekable();
            while let Some(x) = v.next() {
                let mut yollar = vec![x.yol];
                while let Some(z) = v.next_if(|z| z.komut == x.komut) {
                    yollar.push(z.yol);
                }
                let mut haber = false;
                while x.komut != "ac" && (self.ic().mesgul || is::durum().is_some_and(|s| !s.arka)) {
                    if !std::mem::replace(&mut haber, true) {
                        self.mesaj(ikif!("Süren iş bitince {} için istediğin yapılacak.", "Your request for {} starts when the current job ends.", toplu_ad(&yollar)), true);
                    }
                    std::thread::sleep(Duration::from_millis(300));
                }
                self.istek(&x.komut, yollar, true);
            }
            ilk = false;
            self.hazir.store(true, Relaxed);
            if bos {
                zil.bekle();
            }
        }
    }

    /// Sağ tık menüsündeki komutlar. `gezginden` ise klasör zaten kullanıcının önündedir, yeniden açılmaz.
    pub fn istek(self: &Arc<Self>, komut: &str, mut v: Vec<PathBuf>, gezginden: bool) {
        match komut {
            "ac" | "buraya" | "klasore" | "sec" => v.retain(|y| kabuk::arsiv_mi(y) && y.is_file()),
            "dogrula" | "guncelle" | "zip" => v.retain(|y| cuby_mi(y) && y.is_file()),
            _ => v.retain(|y| y.exists()),
        }
        let Some(ust) = v.first().map(|y| y.parent().unwrap_or(y).to_path_buf()) else {
            return self.mesaj(ikif!("Bu işe uygun dosya yok.", "No suitable file for this action."), false);
        };
        match komut {
            "ac" => self.ac(&yaz::sade_yol(&v[v.len() - 1])),
            "buraya" => self.cikart(v, None, true, !gezginden),
            "klasore" => self.cikart(v, None, false, !gezginden),
            "sec" => {
                let c = self.clone();
                std::thread::spawn(move || {
                    if let Some(u) = pencere::sec(kabuk::pencere(), dil::iki("Nereye çıkarayım?", "Where should the files go?"), true).into_iter().next() {
                        c.cikart(v, Some(u), false, true);
                    }
                });
            }
            "dogrula" => self.her_biri("Doğrula", "Verify", v, |c, y, k| {
                let y = yaz::sade_yol(y);
                c.ac(&y);
                c.dogrula_yol(&y, k)
            }),
            "guncelle" => self.her_biri("Güncelle", "Update", v, |c, y, k| {
                let y = yaz::sade_yol(y);
                c.ac(&y);
                c.guncelle_yol(&y, k)
            }),
            "zip" => self.her_biri("Zip'e çevir", "Convert to zip", v, |_, y, k| {
                let h = oku::bos_ad(y.parent().unwrap_or(y), &kaynak_adi(y), ".zip");
                zipe(&Paket::ac(y)?, &h, k)
            }),
            "paketle" | "paketle-kucuk" => {
                let kip = if komut == "paketle" { self.ic().ayar.kip } else { Kip::EnKucuk };
                self.is(format!("{} {}", dil::iki("Paketle", "Pack"), toplu_ad(&v)), move |c, k| c.paket_kur(&v, &oku::bos_ad(&ust, &ortak_ad(&v), ".cuby"), kip, k));
            }
            "zip-yap" => self.is(format!("{} {}", dil::iki("Zip yap", "Make a zip"), toplu_ad(&v)), move |_, k| {
                let h = oku::bos_ad(&ust, &ortak_ad(&v), ".zip");
                let (b, kalan) = yaz::zip_yap(&v, &h, k)?;
                if !h.exists() {
                    return Ok(String::new());
                }
                arsiv::ekle(&yaz::sade_yol(&h));
                let m = format!("{}, {}.", yaz::sade_yol(&h), boy(b));
                Ok(match kalan.first() {
                    Some(i) => m + &ikif!(" {} dosya okunamadı, zipe girmedi: {i}", " {} files could not be read and were left out: {i}", kalan.len()),
                    None => m,
                })
            }),
            _ => {}
        }
    }

    fn cikart(self: &Arc<Self>, v: Vec<PathBuf>, hedef: Option<PathBuf>, duz: bool, goster: bool) {
        self.her_biri("Dışarı çıkar", "Extract", v, move |c, y, k| {
            let ust = hedef.as_deref().or(y.parent()).unwrap_or(y);
            let s = disari_cikar(y, ust, duz, k)?;
            if goster && !k.durdu() && !c.ic().ayar.cikinca_acma {
                pencere::klasoru_ac(&s);
            }
            Ok(yaz::sade_yol(&s))
        });
    }

    fn acik_is(self: &Arc<Self>, tr: &str, en: &str, f: impl FnOnce(&Arc<Cekirdek>, &Arc<Acik>, &Kontrol) -> Sonuc<String> + Send + 'static) {
        let Some(a) = self.ic().acik.clone() else { return };
        let ad = format!("{} {}", if dil::ingilizce() { en } else { tr }, ad(&a.yol));
        self.is(ad, move |c, k| f(c, &a, k));
    }

    /// Paketten açılıp değiştirilen dosyaları pakete yazar; kaç dosya yazdığını döner.
    fn acilanlari_yaz(&self, yol: &str, k: &Kontrol) -> Result<usize, String> {
        let geri: Vec<Acilan> = self.ic().degisen.iter().filter(|d| d.paket == yol).cloned().collect();
        for g in &geri {
            let z = damga(&g.yol).1;
            yaz::degistir(Path::new(yol), &g.ic, &g.yol, k)?;
            self.ayarla(|s| s.acilanlar.iter_mut().filter(|x| x.yol == g.yol).for_each(|x| x.degisme = z));
        }
        Ok(geri.len())
    }

    /// Yalnız açılıp değiştirilen dosyalar; asıl klasöre bakılmaz.
    pub fn geri_yaz(self: &Arc<Self>) {
        self.acik_is("Pakete geri yaz", "Write back", |c, a, k| {
            let n = c.acilanlari_yaz(&a.yol, k)?;
            arsiv::ekle(&a.yol);
            Ok(ikif!("açtığın {n} dosya pakete yazıldı.", "{n} opened files written back."))
        });
    }

    fn guncelle_yol(&self, yol: &str, k: &Kontrol) -> Sonuc<String> {
        let n = self.acilanlari_yaz(yol, k)?;
        let m = match yaz::guncelle(Path::new(yol), k) {
            Ok(r) => r.ozet(),
            // Asılları silinmiş pakette yalnız açılıp değiştirilenler yazılır.
            Err(_) if n > 0 => String::new(),
            Err(e) => return Err(e),
        };
        arsiv::ekle(yol);
        Ok(if n == 0 { m } else { ikif!("açtığın {n} dosya pakete yazıldı. {m}", "{n} opened files written back. {m}") })
    }

    pub fn guncelle(self: &Arc<Self>) {
        self.acik_is("Güncelle", "Update", |c, a, k| c.guncelle_yol(&a.yol, k));
    }

    fn dogrula_yol(&self, yol: &str, k: &Kontrol) -> Sonuc<String> {
        let p = Paket::ac(Path::new(yol))?;
        k.asama(&ikif!("Her dosya okunup karşılaştırılıyor", "Reading and comparing every file"));
        k.toplam(p.dizin.bloklar.iter().map(|b| b.ham as u64).sum());
        let d = oku::dogrula(&p, k)?;
        if k.durdu() {
            return Ok(String::new());
        }
        if let Some(b) = d.bozuk.first() {
            self.ayarla(|s| {
                s.dogrulanan.remove(yol);
            });
            return Err(ikif!("{} dosya bozuk, ilki: {b}", "{} files are damaged, first: {b}", d.bozuk.len()));
        }
        self.ayarla(|s| {
            s.dogrulanan.insert(yol.into(), (p.boyut, p.nesil));
        });
        Ok(ikif!("{} dosya sağlam, {}.", "{} files are fine, {}.", d.dosya, boy(d.bayt)))
    }

    pub fn dogrula(self: &Arc<Self>) {
        self.acik_is("Doğrula", "Verify", |c, a, k| c.dogrula_yol(&a.yol, k));
    }
    pub fn kaydet(self: &Arc<Self>, yollar: Vec<PathBuf>, hedef: String) {
        self.acik_is("Kaydet", "Save", move |_, a, k| {
            let r = yaz::kaydet(Path::new(&a.yol), &yollar, &hedef, k)?;
            arsiv::ekle(&a.yol);
            Ok(r.ozet())
        });
    }

    pub fn sil(self: &Arc<Self>, yollar: Vec<String>) {
        self.acik_is("Sil", "Delete", move |_, a, _| {
            let n = yaz::sil(Path::new(&a.yol), &yollar)?;
            arsiv::ekle(&a.yol);
            Ok(ikif!("{n} dosya paketten çıkarıldı. Geri al ile döner.", "{n} files removed from the package. Undo brings them back."))
        });
    }

    pub fn geri_al(self: &Arc<Self>) {
        self.acik_is("Geri al", "Undo", |_, a, _| {
            yaz::geri_al(Path::new(&a.yol))?;
            arsiv::ekle(&a.yol);
            Ok(ikif!("son değişiklik geri alındı.", "the last change was undone."))
        });
    }

    pub fn yer_ac(self: &Arc<Self>) {
        self.acik_is("Yer aç", "Free space", |_, a, k| {
            let (o, y) = yaz::yer_ac(Path::new(&a.yol), k)?;
            arsiv::ekle(&a.yol);
            Ok(format!("{} → {}", boy(o), boy(y)))
        });
    }

    pub fn cikar(self: &Arc<Self>, yollar: Vec<String>, ust: PathBuf) {
        self.acik_is("Dışarı çıkar", "Extract", move |c, a, k| {
            let y = match &a.okuyucu {
                Some(o) => oku::cikar(&o.paket, &yollar, &ust, k)?,
                None => arsiv::cikar(&a.yol, &yollar, &ust, k)?,
            };
            if !k.durdu() && !c.ic().ayar.cikinca_acma {
                pencere::klasoru_ac(&y);
            }
            Ok(yaz::sade_yol(&y))
        });
    }

    pub fn zip(self: &Arc<Self>, hedef: PathBuf) {
        self.acik_is("Zip'e çevir", "Convert to zip", move |_, a, k| {
            let Some(o) = &a.okuyucu else { return Ok(String::new()) };
            zipe(&o.paket, &hedef, k)
        });
    }

    pub fn hizliya_al(self: &Arc<Self>, yollar: Vec<String>) {
        self.acik_is("Hızlı alana al", "Add to fast area", move |_, a, k| {
            let Some(o) = &a.okuyucu else { return Ok(String::new()) };
            k.asama(&ikif!("C'ye sıkışık hâlde alınıyor", "Copying to C in packed form"));
            let b = o.hizliya_al(&yollar, k)?;
            Ok(ikif!("{} C'de hazır.", "{} ready on C.", boy(b)))
        });
    }

    pub fn hizli_bosalt(&self) {
        self.hizli.bosalt();
        let mut ic = self.ic();
        ic.hizli_dolu = self.hizli.dolu();
        ic.hizli_sinir = self.hizli.sinir();
    }

    pub fn asillari_sil(self: &Arc<Self>) {
        self.acik_is("Asılları sil", "Delete originals", |_, a, k| {
            let (n, b, kalan) = yaz::asillari_sil(Path::new(&a.yol), k)?;
            let m = ikif!("{n} dosya silindi, {} boşaldı.", "{n} files deleted, {} freed.", boy(b));
            Ok(if kalan > 0 { m + &ikif!(" Paketle aynı olmayan {kalan} dosya yerinde bırakıldı.", " {kalan} files that differ from the package were kept.") } else { m })
        });
    }

    pub fn tara(self: &Arc<Self>) {
        self.calistir(ikif!("Arşivleri tara", "Scan archives"), true, |c, k| {
            let secili = c.ic().ayar.diskler();
            let paket = c.paket_klasoru();
            let mut kokler: Vec<PathBuf> = match std::env::var_os("CORSEUS_KOK") {
                Some(k) => std::env::split_paths(&k).collect(),
                None => secili.iter().map(|h| PathBuf::from(format!("{h}:\\"))).filter(|k| k.exists()).collect(),
            };
            // Kendi paketlerin, diskleri seçili olmasa da listede kalır.
            if !kokler.iter().any(|k| paket.starts_with(k)) && paket.exists() {
                kokler.push(paket);
            }
            // Tarama yarım kalırsa (pencere kapandı, elektrik gitti) sonraki açılışta sürer.
            let iz = is::yarim_tarama();
            let _ = fs::write(&iz, "");
            let v = arsiv::tara(&kokler, arsiv::yukle(), k, &arsiv::sakla);
            if !k.durdu() {
                let _ = fs::remove_file(&iz);
            }
            let d: usize = v.iter().filter_map(|a| a.icerik.as_ref()).map(Vec::len).sum();
            Ok(ikif!("{} arşiv bulundu, içlerinde {d} dosya var.", "{} archives found, holding {d} files.", v.len()))
        });
    }

    /// Dosyayı çalışma klasörüne açıp Windows'taki programıyla gösterir.
    pub fn dosyayi_ac(self: &Arc<Self>, a: Arc<Acik>, i: usize) {
        let c = self.clone();
        std::thread::spawn(move || {
            if let Err(e) = c.ac_ve_goster(&a, i) {
                c.mesaj(e, false);
            }
        });
    }

    fn ac_ve_goster(&self, a: &Acik, i: usize) -> Sonuc<()> {
        let d = &a.dizin.dosyalar[i];
        let ad = d.yol.rsplit('/').next().unwrap_or(&d.yol);
        if !cuby_motor::bicim::yol_guvenli(ad) {
            return Err(ikif!("Bu dosyanın adı Windows'ta açılmaya uygun değil.", "This file name cannot be opened on Windows."));
        }
        let kok = is::klasor().join("acilan");
        let bos = hizli::bos_yer(&is::klasor()).unwrap_or(0);
        if bos < d.boyut + (1 << 30) {
            return Err(ikif!("C diskinde bu dosyayı açacak yer yok. Dışarı çıkar ile başka diske al.", "There is not enough space on C. Use Extract to put it on another drive."));
        }
        let mut h = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&(&a.yol, &d.yol), &mut h);
        let k = kok.join(format!("{:016x}", std::hash::Hasher::finish(&h)));
        fs::create_dir_all(&k).map_err(|e| hata(&k, e))?;
        let y = k.join(ad);
        let degisen = self.ic().degisen.iter().any(|x| x.yol == y);
        // Kullanıcının henüz geri yazmadığı değişikliğin üstüne yazma.
        if !degisen {
            let v = a.oku(i, u64::MAX)?;
            fs::write(&y, v).map_err(|e| hata(&y, e))?;
            // İnternetten inmiş arşivden çıkan dosya Windows'un uyarısını da taşısın.
            if let Ok(z) = fs::read(format!("{}:Zone.Identifier", a.yol)) {
                let _ = fs::write(format!("{}:Zone.Identifier", y.display()), z);
            }
            if a.cuby {
                let x = Acilan { paket: a.yol.clone(), ic: d.yol.clone(), yol: y.clone(), degisme: damga(&y).1 };
                self.ayarla(|s| {
                    s.acilanlar.retain(|e| e.yol != x.yol && e.yol.exists());
                    s.acilanlar.push(x);
                });
            }
        }
        if !pencere::dosyayi_ac(&y) {
            pencere::gezginde_goster(&y);
        }
        Ok(())
    }

    pub fn dogrulandi(ic: &Ic, a: &Acik) -> bool {
        ic.ayar.dogrulanan.get(&a.yol) == Some(&(a.boyut, a.nesil))
    }
}

fn zipe(p: &Paket, hedef: &Path, k: &Kontrol) -> Sonuc<String> {
    let b = oku::zipe_cevir(p, hedef, k)?;
    if b == 0 {
        return Ok(String::new());
    }
    arsiv::ekle(&yaz::sade_yol(hedef));
    Ok(format!("{}, {}", yaz::sade_yol(hedef), boy(b)))
}

fn onizle(a: &Acik, i: usize) -> Sonuc<Ne> {
    const YAZI: u64 = 64 << 10;
    let d = &a.dizin.dosyalar[i];
    let uz = d.yol.rsplit_once('.').map(|u| u.1.to_ascii_lowercase()).unwrap_or_default();
    if ["png", "jpg", "jpeg", "gif", "bmp", "webp", "ico"].contains(&uz.as_str()) {
        if d.boyut > 60 << 20 {
            return Ok(Ne::Yok);
        }
        let mut r = image::ImageReader::new(std::io::Cursor::new(a.oku(i, u64::MAX)?)).with_guessed_format().map_err(|e| e.to_string())?;
        let mut s = image::Limits::default();
        s.max_alloc = Some(400 << 20);
        s.max_image_width = Some(16_000);
        s.max_image_height = Some(16_000);
        r.limits(s);
        let Ok(g) = r.decode() else { return Ok(Ne::Yok) };
        let asil = [g.width() as usize, g.height() as usize];
        let g = if g.width().max(g.height()) > 900 { g.thumbnail(900, 900) } else { g }.to_rgba8();
        return Ok(Ne::Resim(ColorImage::from_rgba_unmultiplied([g.width() as usize, g.height() as usize], g.as_raw()), asil));
    }
    let v = a.oku(i, YAZI)?;
    let m = match &v[..] {
        [0xFF, 0xFE, k @ ..] => String::from_utf16_lossy(&k.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()),
        v if v.contains(&0) => return Ok(Ne::Yok),
        v => String::from_utf8_lossy(v.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(v)).into_owned(),
    };
    Ok(Ne::Yazi(m.replace('\t', "    ").replace('\r', ""), d.boyut > YAZI))
}

/// Pencere tutamacı olmadan da çalışsın diye ayrı: "Farklı kaydet" ile zip yeri sorar.
pub fn zip_yeri(sahip: isize, ad: &str) -> Option<PathBuf> {
    win::kaydet_penceresi(sahip, dil::iki("Zip dosyasını nereye koyayım?", "Where should the zip file go?"), &format!("{ad}.zip"), "Zip", "zip")
}


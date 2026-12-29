//! Paketten okuma: tek dosya, dışarı çıkarma, doğrulama, normal zip'e çevirme.
//! Her parça okunurken özetiyle karşılaştırılır; bozuk içerik asla sessizce verilmez.

use crate::bicim::*;
use crate::hizli::HizliAlan;
use crate::is::Kontrol;
use crate::parca::coz;
use corseus_ortak::ikif;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn bozuk() -> String {
    ikif!("Paketin bu bölümü bozuk.", "This part of the package is damaged.")
}

/// Bloğu diskten okuyup açar.
pub fn blok_oku(p: &Paket, no: u32) -> Sonuc<Vec<u8>> {
    let b = p.dizin.bloklar[no as usize];
    let mut v = vec![0; b.boy as usize];
    tam_oku(&p.dosya, b.konum, &mut v).map_err(|e| hata(&p.yol, e))?;
    coz(v, b.yontem, b.ham as usize).ok_or_else(bozuk)
}

/// Açık paketten dosya okuyan. Son açılan bloklar bellekte kalır; yanındaki dosyaya
/// geçince diske bir daha gidilmez.
pub struct Okuyucu {
    pub paket: Arc<Paket>,
    pub hizli: Option<Arc<HizliAlan>>,
    son: Mutex<VecDeque<(u32, Arc<Vec<u8>>)>>,
}

const BELLEK: usize = 96 << 20;

impl Okuyucu {
    pub fn yeni(paket: Arc<Paket>, hizli: Option<Arc<HizliAlan>>) -> Okuyucu {
        Okuyucu { paket, hizli, son: Mutex::new(VecDeque::new()) }
    }

    fn blok(&self, no: u32) -> Sonuc<Arc<Vec<u8>>> {
        {
            let mut s = self.son.lock().unwrap();
            if let Some(i) = s.iter().position(|b| b.0 == no) {
                let b = s.remove(i).unwrap();
                let v = b.1.clone();
                s.push_front(b);
                return Ok(v);
            }
        }
        let b = self.paket.dizin.bloklar[no as usize];
        let v = match self.hizli.as_ref().and_then(|h| h.al(&b.ozet, b.boy)) {
            // C'deki kopya sıkıştırılmış hâlde durur, burada açılır.
            Some(c) => coz(c, b.yontem, b.ham as usize).ok_or_else(bozuk)?,
            None => {
                let mut c = vec![0; b.boy as usize];
                tam_oku(&self.paket.dosya, b.konum, &mut c).map_err(|e| hata(&self.paket.yol, e))?;
                if let Some(h) = &self.hizli {
                    h.koy(&b.ozet, &c);
                }
                coz(c, b.yontem, b.ham as usize).ok_or_else(bozuk)?
            }
        };
        let v = Arc::new(v);
        let mut s = self.son.lock().unwrap();
        s.push_front((no, v.clone()));
        let mut t = 0;
        s.retain(|b| {
            t += b.1.len();
            t <= BELLEK.max(b.1.len())
        });
        Ok(v)
    }

    pub fn bul(&self, yol: &str) -> Option<&Dosya> {
        self.paket.dizin.dosyalar.iter().find(|d| d.yol == yol)
    }

    /// Dosyayı parça parça verir; `sinir` baytta durur.
    pub fn oku(&self, d: &Dosya, sinir: u64, mut ver: impl FnMut(&[u8]) -> Sonuc<()>) -> Sonuc<()> {
        let mut kalan = sinir;
        for p in &d.parcalar {
            if kalan == 0 {
                break;
            }
            let p = self.paket.dizin.parcalar[*p as usize];
            let b = self.blok(p.blok)?;
            let v = &b[p.ofs as usize..(p.ofs + p.boy) as usize];
            if blake3::hash(v).as_bytes() != &p.ozet {
                return Err(bozuk());
            }
            let n = (v.len() as u64).min(kalan) as usize;
            ver(&v[..n])?;
            kalan -= n as u64;
        }
        Ok(())
    }

    pub fn oku_hepsi(&self, d: &Dosya, sinir: u64) -> Sonuc<Vec<u8>> {
        let mut v = Vec::with_capacity(d.boyut.min(sinir).min(64 << 20) as usize);
        self.oku(d, sinir, |b| {
            v.extend_from_slice(b);
            Ok(())
        })?;
        Ok(v)
    }

    /// Dosyaların bloklarını sıkıştırılmış hâlde C'ye alır.
    pub fn hizliya_al(&self, yollar: &[String], k: &Kontrol) -> Sonuc<u64> {
        let Some(h) = &self.hizli else { return Ok(0) };
        let s = Secim::yeni(yollar);
        let z = &self.paket.dizin;
        let bloklar: HashSet<u32> = z.dosyalar.iter().filter(|d| s.var(&d.yol)).flat_map(|d| d.parcalar.iter().map(|p| z.parcalar[*p as usize].blok)).collect();
        let mut v: Vec<Blok> = bloklar.into_iter().map(|b| z.bloklar[b as usize]).collect();
        v.sort_by_key(|b| b.konum);
        let toplam = v.iter().map(|b| b.boy as u64).sum::<u64>();
        if toplam > h.sinir() {
            return Err(ikif!(
                "Seçilenler {} tutuyor, C hızlı alanda en çok {} yer var. Daha az dosya seç.",
                "The selection needs {}, but the C fast area can hold {}. Choose fewer files.",
                crate::is::boy(toplam),
                crate::is::boy(h.sinir())
            ));
        }
        k.toplam(toplam);
        for b in v {
            if k.durdu() {
                break;
            }
            if h.al(&b.ozet, b.boy).is_none() {
                let mut c = vec![0; b.boy as usize];
                tam_oku(&self.paket.dosya, b.konum, &mut c).map_err(|e| hata(&self.paket.yol, e))?;
                h.koy(&b.ozet, &c);
            }
            k.ilerle(b.boy as u64);
        }
        Ok(toplam)
    }
}

fn cekirdek() -> usize {
    crate::is::kollar(8)
}

#[derive(Debug, Default)]
pub struct Dogrulama {
    pub dosya: usize,
    pub bayt: u64,
    pub bozuk: Vec<String>,
}

/// Paketteki her baytı okuyup özetlerle karşılaştırır.
pub fn dogrula(p: &Paket, k: &Kontrol) -> Sonuc<Dogrulama> {
    let z = &p.dizin;
    let yasa = z.yasayan();
    let mut icinde: Vec<Vec<u32>> = vec![Vec::new(); z.bloklar.len()];
    for (i, c) in z.parcalar.iter().enumerate().filter(|(i, _)| yasa[*i]) {
        icinde[c.blok as usize].push(i as u32);
    }
    let mut sira: Vec<usize> = (0..z.bloklar.len()).filter(|i| !icinde[*i].is_empty()).collect();
    sira.sort_by_key(|i| z.bloklar[*i].konum);
    let bozuklar = Mutex::new(HashSet::new());
    let (ver, al) = sync_channel::<(usize, Vec<u8>)>(2);
    let al = Mutex::new(al);
    std::thread::scope(|s| {
        for _ in 0..cekirdek() {
            s.spawn(|| {
                crate::is::nazik();
                loop {
                    let Ok((i, v)) = al.lock().unwrap().recv() else { return };
                    let b = z.bloklar[i];
                    let v = coz(v, b.yontem, b.ham as usize);
                    for c in &icinde[i] {
                        let q = &z.parcalar[*c as usize];
                        let iyi = v.as_ref().is_some_and(|v| blake3::hash(&v[q.ofs as usize..(q.ofs + q.boy) as usize]).as_bytes() == &q.ozet);
                        if !iyi {
                            bozuklar.lock().unwrap().insert(*c);
                        }
                    }
                    k.ilerle(b.ham as u64);
                }
            });
        }
        for i in sira {
            if k.durdu() {
                break;
            }
            let b = z.bloklar[i];
            let mut v = vec![0; b.boy as usize];
            // Okunamayan yer (bozuk disk dilimi) de bozuk sayılır, tarama sürer.
            if tam_oku(&p.dosya, b.konum, &mut v).is_err() {
                v.clear();
            }
            if ver.send((i, v)).is_err() {
                break;
            }
        }
        drop(ver);
    });
    let b = bozuklar.into_inner().unwrap();
    Ok(Dogrulama {
        dosya: z.dosyalar.len(),
        bayt: z.asil(),
        bozuk: z.dosyalar.iter().filter(|d| d.parcalar.iter().any(|p| b.contains(p))).map(|d| d.yol.clone()).collect(),
    })
}

/// Dosyaları blok sırasıyla gezer; her seferinde gereken bloklar toplu okunup birlikte açılır.
fn gruplar(z: &Dizin, s: &Secim) -> Vec<Vec<usize>> {
    let mut d: Vec<usize> = (0..z.dosyalar.len()).filter(|i| s.var(&z.dosyalar[*i].yol)).collect();
    let konum = |i: &usize| z.dosyalar[*i].parcalar.first().map_or(0, |p| {
        let p = &z.parcalar[*p as usize];
        (z.bloklar[p.blok as usize].konum as u128) << 32 | p.ofs as u128
    });
    d.sort_by_cached_key(konum);
    let (mut v, mut g, mut var, mut boy) = (Vec::new(), Vec::new(), HashSet::new(), 0u64);
    for i in d {
        // Çok büyük dosya kendi başına, akıtılarak okunur.
        if z.dosyalar[i].boyut > BUYUK && !g.is_empty() {
            v.push(std::mem::take(&mut g));
            var.clear();
            boy = 0;
        }
        for p in &z.dosyalar[i].parcalar {
            let b = z.parcalar[*p as usize].blok;
            if var.insert(b) {
                boy += z.bloklar[b as usize].ham as u64;
            }
        }
        g.push(i);
        if boy > 160 << 20 || g.len() >= 4096 {
            v.push(std::mem::take(&mut g));
            var.clear();
            boy = 0;
        }
    }
    if !g.is_empty() {
        v.push(g);
    }
    v
}

const BUYUK: u64 = 256 << 20;
type Bloklar = HashMap<u32, Arc<Vec<u8>>>;

/// Bir grubun bloklarını diskten sırayla okuyup bütün çekirdeklerde açar.
fn bloklari_ac(p: &Paket, no: impl Iterator<Item = u32>, eski: &Bloklar) -> Sonuc<Bloklar> {
    let mut yeni = Bloklar::new();
    let mut eksik = Vec::new();
    for n in no {
        match eski.get(&n) {
            Some(b) => {
                yeni.insert(n, b.clone());
            }
            None => eksik.push(n),
        }
    }
    eksik.sort_by_key(|n| p.dizin.bloklar[*n as usize].konum);
    eksik.dedup();
    let (ver, al) = sync_channel::<(u32, Vec<u8>)>(2);
    let al = Mutex::new(al);
    let cikti = Mutex::new((yeni, None));
    let sonuc: Sonuc<()> = std::thread::scope(|s| {
        for _ in 0..cekirdek().min(eksik.len()) {
            s.spawn(|| {
                crate::is::nazik();
                loop {
                    let Ok((n, v)) = al.lock().unwrap().recv() else { return };
                    let b = p.dizin.bloklar[n as usize];
                    let v = coz(v, b.yontem, b.ham as usize);
                    let mut c = cikti.lock().unwrap();
                    match v {
                        Some(v) => {
                            c.0.insert(n, Arc::new(v));
                        }
                        None => c.1 = Some(bozuk()),
                    }
                }
            });
        }
        for n in eksik {
            let b = p.dizin.bloklar[n as usize];
            let mut v = vec![0; b.boy as usize];
            tam_oku(&p.dosya, b.konum, &mut v).map_err(|e| hata(&p.yol, e))?;
            ver.send((n, v)).map_err(|e| e.to_string())?;
        }
        drop(ver);
        Ok(())
    });
    sonuc?;
    let (y, h) = cikti.into_inner().unwrap();
    match h {
        Some(h) => Err(h),
        None => Ok(y),
    }
}

/// Seçilen dosyaları sırayla `yaz`a verir. `yaz` birden çok koldan çağrılır (`kol` > 1 ise).
fn dagit(p: &Paket, s: &Secim, kol: usize, k: &Kontrol, yaz: impl Fn(&Dosya, &mut dyn FnMut(&mut dyn FnMut(&[u8]) -> Sonuc<()>) -> Sonuc<()>) -> Sonuc<()> + Sync) -> Sonuc<()> {
    let z = &p.dizin;
    k.toplam(z.dosyalar.iter().filter(|d| s.var(&d.yol)).map(|d| d.boyut).sum());
    let mut eski = Bloklar::new();
    for g in gruplar(z, s) {
        if k.durdu() {
            return Ok(());
        }
        k.dosya(&z.dosyalar[g[0]].yol);
        let blok_no = |i: usize| z.dosyalar[i].parcalar.iter().map(|p| z.parcalar[*p as usize].blok);
        // Tek başına çok büyük dosya belleğe sığdırılmaz, akıtılarak yazılır.
        if g.len() == 1 && z.dosyalar[g[0]].boyut > BUYUK {
            let d = &z.dosyalar[g[0]];
            yaz(d, &mut |ver| {
                let mut b = Bloklar::new();
                for dilim in d.parcalar.chunks(512) {
                    if k.durdu() {
                        return Err(String::new());
                    }
                    b = bloklari_ac(p, dilim.iter().map(|p| z.parcalar[*p as usize].blok), &b)?;
                    for c in dilim {
                        let c = &z.parcalar[*c as usize];
                        parca_ver(&b, c, ver)?;
                        k.ilerle(c.boy as u64);
                    }
                }
                Ok(())
            })?;
            continue;
        }
        let bloklar = bloklari_ac(p, g.iter().flat_map(|i| blok_no(*i)), &eski)?;
        let sira = AtomicUsize::new(0);
        let ilk_hata = Mutex::new(None);
        let calis = || loop {
            let i = sira.fetch_add(1, Relaxed);
            if i >= g.len() || k.durdu() || ilk_hata.lock().unwrap().is_some() {
                return;
            }
            let d = &z.dosyalar[g[i]];
            let r = yaz(d, &mut |ver| d.parcalar.iter().try_for_each(|c| parca_ver(&bloklar, &z.parcalar[*c as usize], ver)));
            if let Err(e) = r {
                ilk_hata.lock().unwrap().get_or_insert(e);
                return;
            }
            k.ilerle(d.boyut);
        };
        if kol == 1 {
            calis();
        } else {
            std::thread::scope(|s| (0..kol.min(g.len())).for_each(|_| drop(s.spawn(calis))));
        }
        if let Some(e) = ilk_hata.into_inner().unwrap() {
            return Err(e);
        }
        eski = bloklar;
    }
    Ok(())
}

fn parca_ver(b: &Bloklar, c: &Parca, ver: &mut dyn FnMut(&[u8]) -> Sonuc<()>) -> Sonuc<()> {
    let v = &b[&c.blok][c.ofs as usize..(c.ofs + c.boy) as usize];
    if blake3::hash(v).as_bytes() != &c.ozet {
        return Err(bozuk());
    }
    ver(v)
}

/// Windows dosya zamanı → sistem zamanı.
pub fn zaman(t: u64) -> SystemTime {
    const FARK: u64 = 116_444_736_000_000_000;
    if t >= FARK { UNIX_EPOCH + Duration::from_nanos((t - FARK).saturating_mul(100)) } else { UNIX_EPOCH }
}

fn oznitelik_ver(yol: &Path, o: u32) {
    if o & 7 != 0 {
        use std::os::windows::ffi::OsStrExt;
        let y: Vec<u16> = yol.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            windows_sys::Win32::Storage::FileSystem::SetFileAttributesW(y.as_ptr(), o & 7);
        }
    }
}

/// Olmayan bir ad bulur: "ad", "ad (2)", "ad (3)"…
pub fn bos_ad(klasor: &Path, ad: &str, uzanti: &str) -> PathBuf {
    (1..)
        .map(|i| klasor.join(if i == 1 { format!("{ad}{uzanti}") } else { format!("{ad} ({i}){uzanti}") }))
        .find(|y| !y.exists())
        .unwrap()
}

fn temiz_ad(ad: &str) -> String {
    let a: String = ad.chars().map(|c| if c < ' ' || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let a = a.trim().trim_end_matches('.');
    if a.is_empty() { "paket".into() } else { a.into() }
}

/// Seçilenleri (boş: hepsini) `ust` içinde yeni bir klasöre çıkarır. Var olanın üstüne yazmaz.
pub fn cikar(p: &Paket, yollar: &[String], ust: &Path, k: &Kontrol) -> Sonuc<PathBuf> {
    k.asama(&ikif!("Dışarı çıkarılıyor", "Extracting"));
    let s = if yollar.is_empty() { Secim::yeni(&[String::new()]) } else { Secim::yeni(yollar) };
    let z = &p.dizin;
    if let Some(d) = z.dosyalar.iter().map(|d| &d.yol).chain(&z.klasorler).find(|y| s.var(y) && !yol_guvenli(y)) {
        return Err(ikif!("Pakette klasör dışına çıkmaya çalışan bir ad var, durduruldu: {d}", "The package has a name that escapes the folder, stopped: {d}"));
    }
    fs::create_dir_all(ust).map_err(|e| hata(ust, e))?;
    // Normal zip gibi: klasör paketin dosya adını taşır.
    let ad = p.yol.file_stem().map_or_else(|| z.ad.clone(), |a| a.to_string_lossy().into_owned());
    let kok = bos_ad(&crate::yaz::tam_yol(ust), &temiz_ad(&ad), "");
    fs::create_dir(&kok).map_err(|e| hata(&kok, e))?;
    let yer = |y: &str| kok.join(y.replace('/', "\\"));
    let mut klasorler: HashSet<PathBuf> = z.klasorler.iter().filter(|y| s.var(y)).map(|y| yer(y)).collect();
    klasorler.extend(z.dosyalar.iter().filter(|d| s.var(&d.yol)).filter_map(|d| yer(&d.yol).parent().map(Path::to_path_buf)));
    for y in klasorler {
        fs::create_dir_all(&y).map_err(|e| hata(&y, e))?;
    }
    dagit(p, &s, 4, k, |d, akit| {
        let y = yer(&d.yol);
        let mut f = OpenOptions::new().write(true).create_new(true).open(&y).map_err(|e| hata(&y, e))?;
        let r = akit(&mut |b| f.write_all(b).map_err(|e| hata(&y, e)));
        if let Err(e) = r {
            drop(f);
            let _ = fs::remove_file(&y);
            return if e.is_empty() { Ok(()) } else { Err(ikif!("{}: {e}", "{}: {e}", d.yol)) };
        }
        let _ = f.set_modified(zaman(d.degisme));
        drop(f);
        oznitelik_ver(&y, d.oznitelik);
        Ok(())
    })?;
    Ok(kok)
}

/// Yeni çıkarılmış `kok` klasörünün içini `ust`e taşır ve boşalan klasörü kaldırır ("Buraya çıkar").
/// Aynı adda bir şey varsa üstüne yazılmaz, yeni gelen "ad (2)" olur.
pub fn iceri_tasi(kok: &Path, ust: &Path) -> Sonuc<()> {
    // İçinde kendi adında klasör olan arşivler için önce kenara alınır.
    let gecici = bos_ad(ust, "cuby-zip-gecici", "");
    fs::rename(kok, &gecici).map_err(|e| hata(kok, e))?;
    for o in fs::read_dir(&gecici).map_err(|e| hata(&gecici, e))? {
        let o = o.map_err(|e| hata(&gecici, e))?.path();
        let ad = |a: Option<&std::ffi::OsStr>| a.map_or(String::new(), |a| a.to_string_lossy().into_owned());
        let hedef = if o.is_dir() {
            bos_ad(ust, &ad(o.file_name()), "")
        } else {
            let uz = ad(o.extension());
            bos_ad(ust, &ad(o.file_stem()), &if uz.is_empty() { uz } else { format!(".{uz}") })
        };
        fs::rename(&o, &hedef).map_err(|e| hata(&o, e))?;
    }
    fs::remove_dir(&gecici).map_err(|e| hata(&gecici, e))
}

/// Zip kaydının ayarı. Zaten sıkışık içerik (`ham`) olduğu gibi konur.
pub(crate) fn zip_ayari(t: u64, boyut: u64, ham: bool) -> zip::write::SimpleFileOptions {
    use chrono::{Datelike, Timelike};
    use zip::CompressionMethod::{Deflated, Stored};
    let t: chrono::DateTime<chrono::Local> = zaman(t).into();
    let t = zip::DateTime::from_date_and_time(t.year().clamp(1980, 2107) as u16, t.month() as u8, t.day() as u8, t.hour() as u8, t.minute() as u8, t.second().min(59) as u8).unwrap_or_default();
    zip::write::SimpleFileOptions::default()
        .compression_method(if ham { Stored } else { Deflated })
        .last_modified_time(t)
        .large_file(boyut >= 0xFFF0_0000)
}

pub(crate) type ZipYazici = zip::ZipWriter<std::io::BufWriter<fs::File>>;

/// Zip dosyasını yanda geçici adla yazdırır, baştan sona yeniden okuyup denetler, sonra asıl adını verir.
/// `yaz` içine kaç kayıt koyduğunu ve toplam boyutunu döndürür. Durdurulursa geriye dosya kalmaz, 0 döner.
pub(crate) fn zip_kur(hedef: &Path, k: &Kontrol, yaz: impl FnOnce(&Mutex<ZipYazici>, &Path) -> Sonuc<(usize, u64)>) -> Sonuc<u64> {
    let h = |e: &dyn std::fmt::Display| hata(hedef, e);
    let var = || h(&ikif!("aynı adda dosya var", "a file with this name exists"));
    if hedef.exists() {
        return Err(var());
    }
    let gecici = hedef.with_extension("zip-yeni");
    let f = OpenOptions::new().read(true).write(true).create_new(true).open(&gecici).map_err(|e| h(&e))?;
    let sonuc = (|| {
        let w = Mutex::new(zip::ZipWriter::new(std::io::BufWriter::with_capacity(1 << 20, f)));
        let (sayi, boyut) = yaz(&w, &gecici)?;
        if k.durdu() {
            return Err(String::new());
        }
        w.into_inner().unwrap().finish().map_err(|e| h(&e))?.into_inner().map_err(|e| h(&e))?.sync_all().map_err(|e| h(&e))?;
        k.asama(&ikif!("Zip denetleniyor", "Checking the zip"));
        k.toplam(boyut);
        let mut a = zip::ZipArchive::new(std::io::BufReader::with_capacity(1 << 20, fs::File::open(&gecici).map_err(|e| h(&e))?)).map_err(|e| h(&e))?;
        if a.len() != sayi {
            return Err(h(&ikif!("dosya sayısı tutmuyor", "file count mismatch")));
        }
        for i in 0..a.len() {
            if k.durdu() {
                return Err(String::new());
            }
            // Sonuna kadar okunan her dosyanın sağlaması zip okuyucuda denetlenir.
            let n = std::io::copy(&mut a.by_index(i).map_err(|e| h(&e))?, &mut std::io::sink()).map_err(|e| h(&e))?;
            k.ilerle(n);
        }
        drop(a);
        if hedef.exists() {
            return Err(var());
        }
        fs::rename(&gecici, hedef).map_err(|e| h(&e))?;
        fs::metadata(hedef).map(|m| m.len()).map_err(|e| h(&e))
    })();
    match sonuc {
        Err(e) => {
            let _ = fs::remove_file(&gecici);
            if e.is_empty() { Ok(0) } else { Err(e) }
        }
        ok => ok,
    }
}

/// Her programın açabildiği normal zip yapar.
pub fn zipe_cevir(p: &Paket, hedef: &Path, k: &Kontrol) -> Sonuc<u64> {
    k.asama(&ikif!("Zip'e çevriliyor", "Converting to zip"));
    let z = &p.dizin;
    let h = |e: &dyn std::fmt::Display| hata(hedef, e);
    if let Some(d) = z.dosyalar.iter().find(|d| !yol_guvenli(&d.yol)) {
        return Err(ikif!("Pakette uygunsuz bir ad var: {}", "The package has an unsafe name: {}", d.yol));
    }
    zip_kur(hedef, k, |w, _| {
        for y in &z.klasorler {
            w.lock().unwrap().add_directory(y.as_str(), zip_ayari(0, 0, true)).map_err(|e| h(&e))?;
        }
        dagit(p, &Secim::yeni(&[String::new()]), 1, k, |d, akit| {
            let ham = d.parcalar.iter().all(|c| z.bloklar[z.parcalar[*c as usize].blok as usize].tur == crate::parca::HAM);
            let mut w = w.lock().unwrap();
            w.start_file(d.yol.as_str(), zip_ayari(d.degisme, d.boyut, ham)).map_err(|e| h(&e))?;
            akit(&mut |b| w.write_all(b).map_err(|e| h(&e)))
        })?;
        Ok((z.dosyalar.len() + z.klasorler.len(), z.asil()))
    })
}
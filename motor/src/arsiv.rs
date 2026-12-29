//! C ve D'deki arşivler: bulma, içindekileri listeleme, arama, tek dosya okuma.
//! zip, 7z ve rar bilgisayarda kurulu 7-Zip ile okunur.

use crate::bicim::{hata, Paket, Sonuc, UZANTI};
use crate::is::{guvenli_yaz, klasor, Kontrol};
use corseus_ortak::ikif;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Arsiv {
    pub yol: String,
    pub boyut: u64,
    pub degisme: u64,
    /// İçindekiler okunduysa: (ad, boyut).
    pub icerik: Option<Vec<(String, u64)>>,
    pub sorun: Option<String>,
}

impl Arsiv {
    pub fn tur(&self) -> String {
        self.yol.rsplit('.').next().unwrap_or("").to_lowercase()
    }
    pub fn ad(&self) -> &str {
        self.yol.rsplit('\\').next().unwrap_or(&self.yol)
    }
    pub fn cuby(&self) -> bool {
        self.tur() == UZANTI
    }
}

/// Çok dosyalı arşivlerde liste bu kadarla kalır.
const EN_COK_AD: usize = 300_000;

pub fn yedi_zip() -> Option<PathBuf> {
    let yan = std::env::current_exe().ok().and_then(|e| e.parent().map(|k| k.join("7z.exe")));
    let prog = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"].iter().filter_map(|a| std::env::var_os(a)).map(|k| PathBuf::from(k).join("7-Zip\\7z.exe"));
    yan.into_iter().chain(prog).find(|y| y.is_file())
}

fn yedi(args: &[&str]) -> Sonuc<Command> {
    let y = yedi_zip().ok_or_else(|| ikif!("zip, 7z ve rar okumak için 7-Zip gerekli; bilgisayarda bulunamadı.", "7-Zip is needed to read zip, 7z and rar files, and it was not found."))?;
    let mut c = Command::new(y);
    // Pencere açma, parola sorup bekleme.
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000 | if crate::is::hiz() == 2 { 0 } else { 0x4000 });
    Ok(c)
}

pub fn depo_yolu() -> PathBuf {
    klasor().join("arsivler.bin")
}

pub fn yukle() -> Vec<Arsiv> {
    fs::read(depo_yolu())
        .ok()
        .and_then(|b| zstd::decode_all(&b[..]).ok())
        .and_then(|b| postcard::from_bytes(&b).ok())
        .unwrap_or_default()
}

pub fn sakla(v: &[Arsiv]) {
    if let Some(b) = postcard::to_stdvec(v).ok().and_then(|b| zstd::encode_all(&b[..], 3).ok()) {
        let _ = guvenli_yaz(&depo_yolu(), &b);
    }
}

/// Bir paketi listeye ekler ya da oradaki kaydını tazeler; silinmişse düşürür.
pub fn ekle(yol: &str) {
    let mut v = yukle();
    v.retain(|a| !a.yol.eq_ignore_ascii_case(yol));
    if let Ok(m) = fs::metadata(yol) {
        let (icerik, sorun) = match icindekiler(yol) {
            Ok(l) => (Some(l), None),
            Err(e) => (None, Some(e)),
        };
        v.push(Arsiv { yol: yol.into(), boyut: m.file_size(), degisme: m.last_write_time(), icerik, sorun });
    }
    sakla(&v);
}

/// Bir diski birkaç kolla gezer: dönen disk sıradaki istekleri kafanın yoluna göre dizer, SSD zaten aynı anda yanıtlar.
fn gez(kol: usize, kok: &Path, k: &Kontrol, bul: &(dyn Fn(Arsiv) + Sync)) {
    // (bekleyen klasörler, şu an okunan klasör sayısı)
    let is = Mutex::new((vec![kok.to_path_buf()], 0usize));
    let zil = Condvar::new();
    std::thread::scope(|s| {
        for _ in 0..kol {
            s.spawn(|| {
                crate::is::nazik();
                loop {
                    let y = {
                        let mut o = is.lock().unwrap();
                        loop {
                            if k.durdu() {
                                o.0.clear();
                            }
                            if let Some(y) = o.0.pop() {
                                o.1 += 1;
                                break y;
                            }
                            if o.1 == 0 {
                                zil.notify_all();
                                return;
                            }
                            o = zil.wait(o).unwrap();
                        }
                    };
                    let alt = klasor_oku(&y, y == kok, k, bul);
                    let mut o = is.lock().unwrap();
                    o.0.extend(alt);
                    o.1 -= 1;
                    zil.notify_all();
                }
            });
        }
    });
}
const KOL: usize = 4;

fn klasor_oku(y: &Path, ust: bool, k: &Kontrol, bul: &(dyn Fn(Arsiv) + Sync)) -> Vec<PathBuf> {
    k.dosya(&crate::yaz::sade_yol(y));
    let mut alt = Vec::new();
    for g in fs::read_dir(y).into_iter().flatten().flatten() {
        if k.durdu() {
            break;
        }
        let Ok(m) = g.metadata() else { continue };
        if m.file_attributes() & 0x400 != 0 {
            continue;
        }
        let ad = g.file_name();
        let ad = ad.to_string_lossy();
        if m.is_dir() {
            if !(ust && ["Windows", "$Recycle.Bin", "System Volume Information", "$WinREAgent", "Recovery"].iter().any(|h| ad.eq_ignore_ascii_case(h))) {
                alt.push(g.path());
            }
        } else if ad.rsplit_once('.').is_some_and(|(_, u)| ["zip", "7z", "rar", UZANTI].iter().any(|t| u.eq_ignore_ascii_case(t))) {
            bul(Arsiv { yol: crate::yaz::sade_yol(&g.path()), boyut: m.file_size(), degisme: m.last_write_time(), ..Default::default() });
        }
    }
    alt
}

#[cfg(test)]
mod gezi {
    use super::*;
    /// Eldeki klasörleri gezip süreyi yazar: CORSEUS_GEZ=klasör. CORSEUS_KOL ile kol sayısı seçilir.
    #[test]
    #[ignore]
    fn sure() {
        let v = std::env::var("CORSEUS_GEZ").unwrap();
        let t = Instant::now();
        let n = std::sync::atomic::AtomicUsize::new(0);
        let kol = std::env::var("CORSEUS_KOL").map_or(KOL, |k| k.parse().unwrap());
        gez(kol, &crate::yaz::tam_yol(Path::new(&v)), &Kontrol::default(), &|_| {
            n.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        println!("{kol} kol {v}: {} arsiv, {:.1} sn", n.into_inner(), t.elapsed().as_secs_f32());
    }
}

/// Süren taramada bulunanlar bu arayla listeye yazılır; yarıda kalan tarama emeğini yitirmez.
const ARA_KAYIT: Duration = Duration::from_secs(5);

/// Diskleri aynı anda gezer, sonra yeni ve değişmiş arşivlerin içini listeler.
/// Eski listede aynen duranlar yeniden okunmaz.
pub fn tara(kokler: &[PathBuf], eski: Vec<Arsiv>, k: &Kontrol, haber: &(dyn Fn(&[Arsiv]) + Sync)) -> Vec<Arsiv> {
    k.asama(&ikif!("Arşivler aranıyor", "Looking for archives"));
    let e: HashMap<String, Arsiv> = eski.into_iter().map(|a| (a.yol.to_lowercase(), a)).collect();
    let ortak = Mutex::new((Vec::<Arsiv>::new(), e, Instant::now()));
    let bul = |mut a: Arsiv| {
        let mut o = ortak.lock().unwrap();
        let (v, e, z) = &mut *o;
        if let Some(x) = e.remove(&a.yol.to_lowercase()).filter(|x| x.boyut == a.boyut && x.degisme == a.degisme) {
            a.icerik = x.icerik;
            a.sorun = x.sorun;
        }
        v.push(a);
        if z.elapsed() >= ARA_KAYIT {
            let mut hepsi: Vec<Arsiv> = v.iter().chain(e.values()).cloned().collect();
            hepsi.sort_by_cached_key(|a| a.yol.to_lowercase());
            haber(&hepsi);
            *z = Instant::now();
        }
    };
    std::thread::scope(|s| {
        for y in kokler {
            let bul = &bul;
            s.spawn(move || {
                crate::is::nazik();
                gez(crate::is::kollar(KOL), &crate::yaz::tam_yol(y), k, bul)
            });
        }
    });
    let (mut v, e, _) = ortak.into_inner().unwrap();
    if k.durdu() {
        // Yarım gezi eski listeyi eksiltmesin; silinenleri tamamlanan gezi düşürür.
        v.extend(e.into_values());
    }
    v.sort_by_cached_key(|a| a.yol.to_lowercase());
    haber(&v);
    let eksik: Vec<(usize, String)> = v.iter().enumerate().filter(|(_, a)| a.icerik.is_none() && a.sorun.is_none()).map(|(i, a)| (i, a.yol.clone())).collect();
    if eksik.is_empty() || k.durdu() {
        return v;
    }
    k.asama(&ikif!("Arşivlerin içi okunuyor", "Reading archive contents"));
    k.toplam(eksik.len() as u64);
    let sira = Mutex::new(eksik.into_iter());
    let ortak = Mutex::new((v, Instant::now()));
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                crate::is::nazik();
                loop {
                    let Some((i, yol)) = sira.lock().unwrap().next() else { return };
                    if k.durdu() {
                        return;
                    }
                    k.dosya(&yol);
                    let r = oku_liste(&yol, Some(k));
                    // Yarıda kesilen liste sayılmaz; sonraki taramada baştan okunur.
                    if k.durdu() {
                        return;
                    }
                    let mut o = ortak.lock().unwrap();
                    match r {
                        Ok(l) => o.0[i].icerik = Some(l),
                        Err(e) => o.0[i].sorun = Some(e),
                    }
                    if o.1.elapsed() >= ARA_KAYIT {
                        haber(&o.0);
                        o.1 = Instant::now();
                    }
                    drop(o);
                    k.ilerle(1);
                }
            });
        }
    });
    let v = ortak.into_inner().unwrap().0;
    haber(&v);
    v
}

pub fn icindekiler(yol: &str) -> Sonuc<Vec<(String, u64)>> {
    oku_liste(yol, None)
}

fn oku_liste(yol: &str, k: Option<&Kontrol>) -> Sonuc<Vec<(String, u64)>> {
    if yol.to_lowercase().ends_with(".cuby") {
        return Ok(Paket::ac(Path::new(yol))?.dizin.dosyalar.iter().take(EN_COK_AD).map(|d| (d.yol.clone(), d.boyut)).collect());
    }
    const SINIR: usize = 200 << 20;
    let mut c = yedi(&["l", "-slt", "-sccUTF-8", "-p", "--", yol])?.spawn().map_err(|e| e.to_string())?;
    let mut o = c.stdout.take().unwrap();
    let (mut b, mut t) = (Vec::new(), vec![0u8; 64 << 10]);
    let r = loop {
        if b.len() >= SINIR || k.is_some_and(|k| k.durdu()) {
            let _ = c.kill();
            break Ok(());
        }
        match o.read(&mut t) {
            Ok(0) => break Ok(()),
            Ok(n) => b.extend_from_slice(&t[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => {
                let _ = c.kill();
                break Err(e);
            }
        }
    };
    let s = c.wait().map_err(|e| e.to_string())?;
    r.map_err(|e| e.to_string())?;
    let l = liste_coz(&String::from_utf8_lossy(&b));
    if l.is_empty() && !s.success() {
        return Err(ikif!("Açılamadı: parolalı, bozuk ya da çok parçalı olabilir.", "Could not open: it may be password protected, damaged or split."));
    }
    Ok(l)
}

/// 7-Zip'in ayrıntılı liste çıktısı: `----------` çizgisinden sonra her dosya bir öbek.
fn liste_coz(s: &str) -> Vec<(String, u64)> {
    let mut v = Vec::new();
    let mut o: Option<(String, u64, bool)> = None;
    let mut basladi = false;
    for l in s.lines() {
        if !basladi {
            basladi = l.starts_with("----------");
            continue;
        }
        if let Some(y) = l.strip_prefix("Path = ") {
            if let Some((y, b, false)) = o.take() {
                v.push((y, b));
            }
            if v.len() >= EN_COK_AD {
                return v;
            }
            o = Some((y.replace('\\', "/"), 0, false));
        } else if let Some(o) = &mut o {
            if let Some(b) = l.strip_prefix("Size = ") {
                o.1 = b.trim().parse().unwrap_or(0);
            } else if l == "Folder = +" || l.strip_prefix("Attributes = ").is_some_and(|a| a.starts_with('D')) {
                o.2 = true;
            }
        }
    }
    if let Some((y, b, false)) = o {
        v.push((y, b));
    }
    v
}

/// Arşivin tamamını açmadan tek dosyayı belleğe okur; `sinir` baytta durur.
pub fn tek_oku(arsiv: &str, ic: &str, sinir: u64) -> Sonuc<Vec<u8>> {
    // Dolu (solid) 7z'de istenen dosyaya kadarki bölüm açılır; bu, biçimin kendi kuralı.
    let sec = format!("-i!{}", ic.replace('/', "\\"));
    let mut c = yedi(&["e", "-so", "-spd", "-p", "-bd", &sec, "--", arsiv])?.spawn().map_err(|e| e.to_string())?;
    let mut b = Vec::new();
    let r = c.stdout.take().unwrap().take(sinir).read_to_end(&mut b);
    if b.len() as u64 >= sinir {
        let _ = c.kill();
        let _ = c.wait();
        return Ok(b);
    }
    r.map_err(|e| e.to_string())?;
    if c.wait().is_ok_and(|s| s.success()) {
        Ok(b)
    } else {
        Err(ikif!("Bu dosya okunamadı: parolalı ya da bozuk olabilir.", "Could not read this file: it may be password protected or damaged."))
    }
}

/// Kapsamdan çıkınca silinen geçici dosya.
struct Gecici(PathBuf);
impl Drop for Gecici {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Arşivi (ya da yalnız `yollar`ı) `ust` içinde yeni bir klasöre açar.
pub fn cikar(arsiv: &str, yollar: &[String], ust: &Path, k: &Kontrol) -> Sonuc<PathBuf> {
    k.asama(&ikif!("Dışarı çıkarılıyor", "Extracting"));
    let ad = Path::new(arsiv).file_stem().map_or("arsiv".into(), |a| a.to_string_lossy().into_owned());
    fs::create_dir_all(ust).map_err(|e| hata(ust, e))?;
    let kok = crate::oku::bos_ad(ust, &ad, "");
    fs::create_dir(&kok).map_err(|e| hata(&kok, e))?;
    k.toplam(100);
    let o = format!("-o{}", kok.display());
    let mut arg = vec!["x", "-y", "-p", "-bso0", "-bsp1", "-scsUTF-8", "-spd", &o];
    // Seçim komut satırına sığmayabilir, liste dosyasıyla verilir.
    let liste = crate::is::klasor().join(format!("secim-{}.txt", std::process::id()));
    let _temizle = Gecici(liste.clone());
    let sec = format!("-i@{}", liste.display());
    if !yollar.is_empty() {
        fs::create_dir_all(crate::is::klasor()).and_then(|_| fs::write(&liste, yollar.join("\r\n").replace('/', "\\"))).map_err(|e| hata(&liste, e))?;
        arg.push(&sec);
    }
    arg.extend(["--", arsiv]);
    let mut c = yedi(&arg)?.spawn().map_err(|e| e.to_string())?;
    let mut cikti = c.stdout.take().unwrap();
    // Yüzde satırlarını ayrı kol okur ki Durdur beklemesin.
    let (ver, al) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut b, mut sayi) = ([0u8; 256], 0u64);
        while let Ok(n @ 1..) = cikti.read(&mut b) {
            for c in &b[..n] {
                match c {
                    b'0'..=b'9' => sayi = (sayi * 10 + (c - b'0') as u64).min(1000),
                    b'%' => {
                        let _ = ver.send(sayi.min(100));
                        sayi = 0;
                    }
                    _ => sayi = 0,
                }
            }
        }
    });
    let mut son = 0;
    loop {
        while let Ok(y) = al.try_recv() {
            if y > son {
                k.ilerle(y - son);
                son = y;
            }
        }
        if k.durdu() {
            let _ = c.kill();
            let _ = c.wait();
            return Ok(kok);
        }
        match c.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(kok),
            Ok(Some(_)) | Err(_) => {
                // Yalnız boş kaldıysa gider; açılabilen dosyalar kullanıcıda kalır.
                let _ = fs::remove_dir(&kok);
                return Err(ikif!("Arşiv tam açılamadı: parolalı ya da bozuk olabilir.", "The archive did not extract fully: it may be password protected or damaged."));
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(80)),
        }
    }
}

/// Büyük/küçük harf ve Türkçe i'ler fark etmesin.
pub fn sade(s: &str) -> String {
    s.chars().flat_map(|c| match c {
        'İ' | 'I' | 'ı' => 'i'.to_lowercase(),
        c => c.to_lowercase(),
    }).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bulunan {
    pub arsiv: usize,
    /// Boş: arşivin kendi adı tuttu.
    pub ic: String,
    pub boyut: u64,
}

/// Aramaya hazır, sadeleştirilmiş ad listesi.
pub struct Aranan(Vec<(String, Vec<String>)>);

impl Aranan {
    pub fn yeni(v: &[Arsiv]) -> Aranan {
        Aranan(v.iter().map(|a| (sade(a.ad()), a.icerik.iter().flatten().map(|d| sade(&d.0)).collect())).collect())
    }

    /// Boşlukla ayrılan bütün kelimeler geçmeli.
    pub fn ara(&self, v: &[Arsiv], soru: &str, en_cok: usize) -> Vec<Bulunan> {
        let s = sade(soru);
        let k: Vec<&str> = s.split_whitespace().collect();
        let mut c = Vec::new();
        if k.is_empty() {
            return c;
        }
        let var = |a: &str| k.iter().all(|k| a.contains(k));
        for (i, a) in self.0.iter().enumerate().filter(|(_, a)| var(&a.0)) {
            let _ = a;
            c.push(Bulunan { arsiv: i, ic: String::new(), boyut: v[i].boyut });
        }
        for (i, a) in self.0.iter().enumerate() {
            for (j, ad) in a.1.iter().enumerate() {
                if c.len() >= en_cok {
                    return c;
                }
                if var(ad) {
                    let d = &v[i].icerik.as_ref().unwrap()[j];
                    c.push(Bulunan { arsiv: i, ic: d.0.clone(), boyut: d.1 });
                }
            }
        }
        c
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn liste() {
        let s = "7-Zip\n\nPath = a.zip\nType = zip\n\n----------\nPath = k\nFolder = +\nSize = 0\n\nPath = k\\Işık.txt\nFolder = -\nSize = 12\nAttributes = A\n\nPath = b.txt\nSize = 3\n";
        let v = liste_coz(s);
        assert_eq!(v, vec![("k/Işık.txt".into(), 12), ("b.txt".into(), 3)]);
        let a = vec![Arsiv { yol: "C:\\x\\a.zip".into(), icerik: Some(v), ..Default::default() }];
        let h = Aranan::yeni(&a);
        assert_eq!(h.ara(&a, "IŞIK k/", 9).len(), 1);
        assert_eq!(h.ara(&a, "a.zip", 9)[0].ic, "");
        assert!(h.ara(&a, " ", 9).is_empty());
    }
}

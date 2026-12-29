//! Paketleme, kaydetme, güncelleme, silme ve yer açma.
//!
//! Akış: küçük dosyalar birkaç koldan, büyükler tek koldan okunur; parçalanıp özetlenir;
//! pakette olmayan parçalar türüne göre tampona girer; dolan tampon arkada sıkıştırılıp yazılır.

use crate::bicim::*;
use crate::is::Kontrol;
use crate::oku::{blok_oku, Okuyucu};
use crate::parca::{self, kes, sikisik, sikistir, tur, HAM, TUR_SAYISI};
use corseus_ortak::ikif;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};

const BUYUK: u64 = 24 << 20;
const PARTI: u64 = 48 << 20;
/// Bu kadar yeni veride bir ara kayıt yapılır; yarıda kalırsa en çok bu kadarı yeniden okunur.
const ARA_KAYIT: u64 = 8 << 30;
const YENIDEN_NOKTASI: u32 = 0x400;
const COK_KOL: usize = 4;

#[derive(Default, Debug, Clone)]
pub struct Rapor {
    pub yeni: usize,
    pub degisen: usize,
    pub ayni: usize,
    /// Kaynağı pakettekinden eski olduğu için dokunulmayanlar.
    pub eski: usize,
    /// Kaynakta artık bulunmayan ama pakette duranlar.
    pub kaynakta_yok: usize,
    /// Daha önce Sil ile çıkarıldığı için geri alınmayanlar.
    pub haric: usize,
    pub baglanti: usize,
    pub atlanan: Vec<String>,
    pub okunan: u64,
    pub yazilan: u64,
    pub durdu: bool,
}

impl Rapor {
    /// "3 yeni, 1 değişen dosya; 2 okunamadı"
    pub fn ozet(&self) -> String {
        let mut v = Vec::new();
        let mut e = |n: usize, tr: &'static str, en: &'static str| {
            if n > 0 {
                v.push(format!("{n} {}", corseus_ortak::dil::iki(tr, en)));
            }
        };
        e(self.yeni, "yeni dosya", "new files");
        e(self.degisen, "değişen dosya", "changed files");
        e(self.eski, "dosya paketteki sürümden eski, dokunulmadı", "files older than the package copy, skipped");
        e(self.haric, "dosya daha önce silinmişti, alınmadı", "files were deleted earlier, skipped");
        e(self.baglanti, "bağlantı atlandı", "links skipped");
        e(self.atlanan.len(), "dosya okunamadı", "files could not be read");
        if self.durdu {
            let s = if v.is_empty() { ikif!("Yeni dosya eklenmedi", "No files were added") } else { v.join(", ") };
            return ikif!("{s}; Güncelle kalanı tamamlar", "{s}; Update adds the rest");
        }
        if v.is_empty() { ikif!("değişen bir şey yok", "nothing changed") } else { v.join(", ") }
    }
}

struct Aday {
    yol: PathBuf,
    ad: String,
    boyut: u64,
    degisme: u64,
    oznitelik: u32,
}

/// Klasörü gezer. Bağlantıların (kısayol klasör, sembolik bağlantı) içine girmez.
fn gez(kok: &Path, on: &str, haric: &Path, k: &Kontrol, cikti: &mut Vec<Aday>, klasorler: &mut Vec<String>, r: &mut Rapor) {
    let mut yigin = vec![(kok.to_path_buf(), on.to_string())];
    while let Some((y, on)) = yigin.pop() {
        if k.durdu() {
            return;
        }
        let liste = match fs::read_dir(&y) {
            Ok(l) => l,
            Err(e) => {
                r.atlanan.push(hata(&y, e));
                continue;
            }
        };
        if !on.is_empty() {
            klasorler.push(on.clone());
        }
        let mut alt = Vec::new();
        for g in liste {
            let (g, m) = match g.and_then(|g| g.metadata().map(|m| (g, m))) {
                Ok(x) => x,
                Err(e) => {
                    r.atlanan.push(hata(&y, e));
                    continue;
                }
            };
            let yol = g.path();
            if m.file_attributes() & YENIDEN_NOKTASI != 0 {
                r.baglanti += 1;
                continue;
            }
            let adi = g.file_name();
            let Some(ad) = adi.to_str() else {
                r.atlanan.push(hata(&yol, ikif!("adı okunamıyor", "unreadable name")));
                continue;
            };
            let ad = if on.is_empty() { ad.to_string() } else { format!("{on}/{ad}") };
            if m.is_dir() {
                alt.push((yol, ad));
            } else if yol != haric {
                cikti.push(Aday { yol, ad, boyut: m.file_size(), degisme: m.last_write_time(), oznitelik: m.file_attributes() & 0x7 });
            }
        }
        yigin.extend(alt.into_iter().rev());
    }
}

/// Bölünmüş dosya: parçaların yeri, özeti ve türü.
struct Bolunmus {
    veri: Vec<u8>,
    parcalar: Vec<(usize, usize, [u8; 32], u8)>,
}

fn bol(veri: Vec<u8>, t: u8, son: bool) -> (Bolunmus, Vec<u8>) {
    let mut p = Vec::new();
    let mut i = 0;
    while i < veri.len() && (son || veri.len() - i >= parca::EN_COK) {
        let n = kes(&veri[i..]);
        let d = &veri[i..i + n];
        p.push((i, n, *blake3::hash(d).as_bytes(), if sikisik(d, t) { HAM } else { t }));
        i += n;
    }
    let artan = veri[i..].to_vec();
    (Bolunmus { veri, parcalar: p }, artan)
}

struct Is {
    no: u32,
    tur: u8,
    veri: Vec<u8>,
}

struct Yazilan {
    no: u32,
    blok: Option<Blok>,
}

/// Dolan blokları sıkıştırıp dosyanın sonuna ekleyen kollar.
fn kol(al: &Mutex<Receiver<Is>>, ver: Sender<Sonuc<Yazilan>>, d: &File, son: &Mutex<u64>, kip: Kip, k: &Kontrol) {
    crate::is::nazik();
    loop {
        let Ok(is) = al.lock().unwrap().recv() else { return };
        let ham = is.veri.len() as u32;
        let s = (|| {
            if k.durdu() {
                return Ok(Yazilan { no: is.no, blok: None });
            }
            let (yontem, b) = match sikistir(is.veri, is.tur, kip, &|| k.durdu()) {
                Err(_) if k.durdu() => return Ok(Yazilan { no: is.no, blok: None }),
                s => s?,
            };
            let konum = {
                let mut s = son.lock().unwrap();
                let y = *s;
                *s += b.len() as u64;
                y
            };
            tam_yaz(d, konum, &b).map_err(|e| ikif!("Pakete yazılamadı: {e}", "Could not write to the package: {e}"))?;
            let ozet = blake3::hash(&b).as_bytes()[..16].try_into().unwrap();
            Ok(Yazilan { no: is.no, blok: Some(Blok { konum, boy: b.len() as u32, ham, tur: is.tur, yontem, ozet }) })
        })();
        if ver.send(s).is_err() {
            return;
        }
    }
}

#[derive(Default)]
struct Tampon {
    veri: Vec<u8>,
}

struct Yazici<'a> {
    dizin: Dizin,
    harita: HashMap<[u8; 32], u32>,
    tampon: Vec<Tampon>,
    /// Tamponun bloğa dönüşünce alacağı numara.
    acik: Vec<Option<u32>>,
    bitti: Vec<bool>,
    bekleyen: usize,
    is_ver: &'a SyncSender<Is>,
    sonuc: &'a Receiver<Sonuc<Yazilan>>,
    kip: Kip,
}

impl Yazici<'_> {
    fn parca(&mut self, d: &[u8], ozet: [u8; 32], t: u8) -> Sonuc<u32> {
        if let Some(p) = self.harita.get(&ozet) {
            return Ok(*p);
        }
        let i = t as usize;
        if self.tampon[i].veri.len() + d.len() > self.kip.blok_boyu() {
            self.bosalt(i)?;
        }
        let blok = *self.acik[i].get_or_insert_with(|| {
            self.dizin.bloklar.push(Blok::default());
            self.bitti.push(false);
            self.dizin.bloklar.len() as u32 - 1
        });
        let v = &mut self.tampon[i].veri;
        let no = u32::try_from(self.dizin.parcalar.len()).map_err(|_| ikif!("Paket çok büyük.", "The package is too large."))?;
        self.dizin.parcalar.push(Parca { ozet, blok, ofs: v.len() as u32, boy: d.len() as u32 });
        v.extend_from_slice(d);
        self.harita.insert(ozet, no);
        Ok(no)
    }

    fn yerlestir(&mut self, s: Sonuc<Yazilan>) -> Sonuc<()> {
        self.bekleyen -= 1;
        let y = s?;
        if let Some(b) = y.blok {
            self.dizin.bloklar[y.no as usize] = b;
            self.bitti[y.no as usize] = true;
        }
        Ok(())
    }

    fn bosalt(&mut self, i: usize) -> Sonuc<()> {
        let Some(no) = self.acik[i].take() else { return Ok(()) };
        let veri = std::mem::take(&mut self.tampon[i].veri);
        self.bekleyen += 1;
        self.is_ver.send(Is { no, tur: i as u8, veri }).map_err(|e| e.to_string())?;
        while let Ok(s) = self.sonuc.try_recv() {
            self.yerlestir(s)?;
        }
        Ok(())
    }

    /// Her şeyi diske indirir.
    fn indir(&mut self) -> Sonuc<()> {
        for i in 0..TUR_SAYISI {
            self.bosalt(i)?;
        }
        while self.bekleyen > 0 {
            let s = self.sonuc.recv().map_err(|e| e.to_string())?;
            self.yerlestir(s)?;
        }
        Ok(())
    }
}

/// Sıkıştırma kollarını kurar, `is`i çalıştırır, sonunda paketi yeni hâline geçirir.
/// Hata olursa paket son sağlam hâlinde kalır.
fn yazarak(
    p: &mut Paket,
    kip: Kip,
    dizin: Dizin,
    k: &Kontrol,
    is: impl FnOnce(&mut Yazici, &mut dyn FnMut(&mut Yazici) -> Sonuc<()>) -> Sonuc<()>,
) -> Sonuc<()> {
    let kollar = crate::is::kollar(if kip == Kip::EnKucuk { 4 } else { 8 });
    let (is_ver, is_al) = sync_channel::<Is>(2);
    let (s_ver, s_al) = channel();
    let is_al = Mutex::new(is_al);
    let d = p.dosya.try_clone().map_err(|e| e.to_string())?;
    let son = Mutex::new(p.son);
    std::thread::scope(|kapsam| {
        for _ in 0..kollar {
            let s = s_ver.clone();
            let (is_al, d, son) = (&is_al, &d, &son);
            kapsam.spawn(move || kol(is_al, s, d, son, kip, k));
        }
        drop(s_ver);
        let harita = dizin.parcalar.iter().enumerate().map(|(i, p)| (p.ozet, i as u32)).collect();
        let bitti = vec![true; dizin.bloklar.len()];
        let ilk = dizin.dosyalar.clone();
        let mut y = Yazici {
            dizin,
            harita,
            tampon: (0..TUR_SAYISI).map(|_| Tampon::default()).collect(),
            acik: vec![None; TUR_SAYISI],
            bitti,
            bekleyen: 0,
            is_ver: &is_ver,
            sonuc: &s_al,
            kip,
        };
        let mut kaydet = |y: &mut Yazici| -> Sonuc<()> {
            y.indir()?;
            let mut z = y.dizin.clone();
            if y.bitti.contains(&false) {
                // Durduruldu: yazılamamış parçalara dayanan dosyalar listeye girmez.
                // Yeni hâli yazılamayan değişmiş dosyanın eski hâli yerinde kalır.
                let b = &y.bitti;
                for (d, e) in z.dosyalar.iter_mut().zip(&ilk) {
                    if d.parcalar.iter().any(|i| !b[z.parcalar[*i as usize].blok as usize]) {
                        *d = e.clone();
                    }
                }
                z.sadelestir(|_, p| b[p.blok as usize]);
            }
            p.son = *son.lock().unwrap();
            p.isle(z)?;
            *son.lock().unwrap() = p.son;
            Ok(())
        };
        let s = is(&mut y, &mut kaydet).and_then(|()| kaydet(&mut y));
        drop(y);
        drop(is_ver);
        s
    })
}

/// Hazır dosya kaydı ya da neden atlandığı.
type Okunan = Result<(Aday, Vec<Bolunmus>), String>;

/// Diski yormadan toplu okuma: küçükler birkaç koldan, 1 MB üstü tek sırada.
fn parti_oku(adaylar: Vec<Aday>, k: &Kontrol) -> Vec<Okunan> {
    let n = adaylar.len();
    let sira = AtomicUsize::new(0);
    let tek = Mutex::new(());
    let gir: Vec<Mutex<Option<Aday>>> = adaylar.into_iter().map(|a| Mutex::new(Some(a))).collect();
    let cik: Vec<Mutex<Option<Okunan>>> = (0..n).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..COK_KOL.min(n) {
            s.spawn(|| {
                crate::is::nazik();
                loop {
                    let i = sira.fetch_add(1, Relaxed);
                    if i >= n || k.durdu() {
                        return;
                    }
                    let mut a = gir[i].lock().unwrap().take().unwrap();
                    let veri = {
                        let _b = (a.boyut > 1 << 20).then(|| tek.lock().unwrap());
                        fs::read(&a.yol)
                    };
                    let boy = a.boyut;
                    let o = match veri {
                        Ok(v) => {
                            a.boyut = v.len() as u64;
                            let t = tur(&a.ad);
                            Ok((a, vec![bol(v, t, true).0]))
                        }
                        Err(e) => Err(hata(&a.yol, e)),
                    };
                    k.ilerle(boy);
                    *cik[i].lock().unwrap() = Some(o);
                }
            });
        }
    });
    cik.into_iter().filter_map(|o| o.into_inner().unwrap()).collect()
}

/// Büyük dosyayı bir kol okurken öteki parçalar; bellek dosya boyuyla büyümez.
fn buyuk_oku(mut a: Aday, k: &Kontrol, y: &mut Yazici) -> Sonuc<Result<Dosya, String>> {
    let mut d = match File::open(&a.yol) {
        Ok(d) => d,
        Err(e) => return Ok(Err(hata(&a.yol, e))),
    };
    let t = tur(&a.ad);
    let (ver, al) = sync_channel::<std::io::Result<Vec<u8>>>(2);
    std::thread::scope(|s| {
        s.spawn(move || loop {
            let mut v = Vec::with_capacity(8 << 20);
            let r = (&mut d).take(8 << 20).read_to_end(&mut v);
            let bitti = !matches!(r, Ok(n) if n > 0);
            if ver.send(r.map(|_| v)).is_err() || bitti {
                return;
            }
        });
        let (mut artan, mut parcalar, mut toplam) = (Vec::new(), Vec::new(), 0u64);
        loop {
            if k.durdu() {
                drop(al);
                return Ok(Err(String::new()));
            }
            let v = match al.recv() {
                Ok(Ok(v)) => v,
                Ok(Err(e)) => return Ok(Err(hata(&a.yol, e))),
                Err(_) => Vec::new(),
            };
            let son = v.is_empty();
            toplam += v.len() as u64;
            k.ilerle(v.len() as u64);
            artan.extend_from_slice(&v);
            let (b, kalan) = bol(artan, t, son);
            for (i, n, o, t) in &b.parcalar {
                parcalar.push(y.parca(&b.veri[*i..i + n], *o, *t)?);
            }
            artan = kalan;
            if son {
                break;
            }
        }
        a.boyut = toplam;
        Ok(Ok(Dosya { yol: a.ad, boyut: toplam, degisme: a.degisme, oznitelik: a.oznitelik, parcalar }))
    })
}

/// Kaynakları tarayıp pakette olmayanı ve değişeni yazar. Paketleme, Kaydet ve Güncelle'nin ortak yolu.
fn topla(p: &mut Paket, kaynaklar: &[Kaynak], zorla: bool, k: &Kontrol) -> Sonuc<Rapor> {
    let mut r = Rapor::default();
    let (mut adaylar, mut klasorler) = (Vec::new(), Vec::new());
    k.asama(&ikif!("Dosyalar sayılıyor", "Counting files"));
    let kendi = tam_yol(&p.yol);
    for y in kaynaklar {
        let kok = tam_yol(Path::new(&y.yol));
        match fs::symlink_metadata(&kok) {
            Ok(m) if m.is_dir() => gez(&kok, &y.on, &kendi, k, &mut adaylar, &mut klasorler, &mut r),
            Ok(m) if kok != kendi => adaylar.push(Aday { yol: kok, ad: y.on.clone(), boyut: m.file_size(), degisme: m.last_write_time(), oznitelik: m.file_attributes() & 7 }),
            Ok(_) => {}
            Err(e) => r.atlanan.push(hata(Path::new(&y.yol), e)),
        }
    }
    if k.durdu() {
        r.durdu = true;
        return Ok(r);
    }
    let mut dizin = (*p.dizin).clone();
    if zorla {
        let yeni = Secim::yeni(&kaynaklar.iter().map(|y| y.on.clone()).collect::<Vec<_>>());
        dizin.haric.retain(|h| !yeni.var(h));
    } else {
        let h = Secim::yeni(&dizin.haric);
        let once = adaylar.len();
        adaylar.retain(|a| !h.var(&a.ad));
        klasorler.retain(|a| !h.var(a));
        r.haric = once - adaylar.len();
    }
    let mut yerler: HashMap<String, usize> = dizin.dosyalar.iter().enumerate().map(|(i, d)| (d.yol.to_lowercase(), i)).collect();
    let mut goruldu = vec![false; dizin.dosyalar.len()];
    adaylar.retain(|a| {
        let Some(i) = yerler.get(&a.ad.to_lowercase()) else {
            r.yeni += 1;
            return true;
        };
        // Aynı seçimde iki kez geçen yeni dosya da burada elenmez; sonuncusu geçerli olur.
        goruldu[*i] = true;
        let e = &dizin.dosyalar[*i];
        if e.boyut == a.boyut && e.degisme == a.degisme {
            r.ayni += 1;
            false
        } else if !zorla && a.degisme < e.degisme {
            r.eski += 1;
            false
        } else {
            r.degisen += 1;
            true
        }
    });
    r.kaynakta_yok = goruldu.iter().filter(|g| !**g).count();
    let mut var: HashSet<String> = dizin.klasorler.iter().map(|k| k.to_lowercase()).collect();
    let once = dizin.klasorler.len();
    dizin.klasorler.extend(klasorler.into_iter().filter(|k| var.insert(k.to_lowercase())));
    let klasor_degisti = dizin.klasorler.len() != once;
    let yarimdi = dizin.yarim;
    if adaylar.is_empty() && !klasor_degisti && !yarimdi && p.nesil > 0 && dizin.kaynaklar == p.dizin.kaynaklar {
        return Ok(r);
    }
    let toplam: u64 = adaylar.iter().map(|a| a.boyut).sum();
    k.toplam(toplam);
    k.asama(&ikif!("Paketleniyor", "Packing"));
    let kip = dizin.kip;
    let basla = p.son;
    let ilk = p.dizin.clone();
    let mut okunan = 0u64;
    let sonuc = yazarak(p, kip, dizin, k, |y, kaydet| {
        let mut koy = |y: &mut Yazici, d: Dosya| match yerler.get(&d.yol.to_lowercase()) {
            Some(i) => y.dizin.dosyalar[*i] = d,
            None => {
                yerler.insert(d.yol.to_lowercase(), y.dizin.dosyalar.len());
                y.dizin.dosyalar.push(d);
            }
        };
        let mut ara = 0u64;
        let mut sira = adaylar.into_iter().peekable();
        while !k.durdu() {
            let (mut parti, mut boy) = (Vec::new(), 0);
            while let Some(a) = sira.next_if(|a| a.boyut < BUYUK && boy + a.boyut <= PARTI && parti.len() < 1024) {
                boy += a.boyut;
                parti.push(a);
            }
            if !parti.is_empty() {
                k.dosya(&parti[0].ad);
                for o in parti_oku(parti, k) {
                    match o {
                        Ok((a, bs)) => {
                            let mut parcalar = Vec::new();
                            for b in &bs {
                                for (i, n, o, t) in &b.parcalar {
                                    parcalar.push(y.parca(&b.veri[*i..i + n], *o, *t)?);
                                }
                            }
                            okunan += a.boyut;
                            koy(y, Dosya { yol: a.ad, boyut: a.boyut, degisme: a.degisme, oznitelik: a.oznitelik, parcalar });
                        }
                        Err(e) => r.atlanan.push(e),
                    }
                }
            } else if let Some(a) = sira.next() {
                k.dosya(&a.ad);
                boy = a.boyut;
                match buyuk_oku(a, k, y)? {
                    Ok(d) => {
                        okunan += d.boyut;
                        koy(y, d);
                    }
                    Err(e) if e.is_empty() => {}
                    Err(e) => r.atlanan.push(e),
                }
            } else {
                break;
            }
            ara += boy;
            if ara > ARA_KAYIT {
                ara = 0;
                y.dizin.yarim = true;
                kaydet(y)?;
            }
        }
        y.dizin.yarim = k.durdu();
        k.asama(&ikif!("Son bloklar yazılıyor", "Writing the last blocks"));
        Ok(())
    });
    r.okunan = okunan;
    r.durdu = k.durdu();
    r.yazilan = p.son - basla;
    if let Err(e) = sonuc {
        // Listeye girmemiş artıkları at; paket son sağlam hâlinde kalsın.
        let _ = p.dosya.set_len(p.son.max(BAS));
        return Err(e);
    }
    if r.durdu {
        // Durdurulunca sayılanlar değil, pakete gerçekten girenler söylenir.
        let once: HashMap<&str, (u64, u64)> = ilk.dosyalar.iter().map(|d| (d.yol.as_str(), (d.boyut, d.degisme))).collect();
        (r.yeni, r.degisen) = (0, 0);
        for d in &p.dizin.dosyalar {
            match once.get(d.yol.as_str()) {
                None => r.yeni += 1,
                Some(e) if *e != (d.boyut, d.degisme) => r.degisen += 1,
                _ => {}
            }
        }
    }
    Ok(r)
}

/// Uzun yolları da açabilen tam yol.
pub fn tam_yol(y: &Path) -> PathBuf {
    fs::canonicalize(y).unwrap_or_else(|_| y.to_path_buf())
}

/// Kullanıcıya gösterilen hâli (`\\?\` olmadan).
pub fn sade_yol(y: &Path) -> String {
    let s = y.to_string_lossy();
    match s.strip_prefix(r"\\?\UNC\") {
        Some(k) => format!(r"\\{k}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_string(),
    }
}

/// Klasörü (ya da tek dosyayı) yeni bir pakete koyar. Asıllarına dokunmaz.
pub fn paketle(kaynak: &Path, paket: &Path, kip: Kip, k: &Kontrol) -> Sonuc<Rapor> {
    let kok = fs::canonicalize(kaynak).map_err(|e| hata(kaynak, e))?;
    let ad = kok.file_name().map_or_else(|| sade_yol(&kok).replace([':', '\\'], ""), |a| a.to_string_lossy().into_owned());
    let on = if kok.is_dir() { String::new() } else { ad.clone() };
    yeni_paket(vec![Kaynak { yol: sade_yol(&kok), on }], ad, paket, kip, k)
}

/// Birden çok dosya ve klasörü tek pakete koyar; her biri kendi adıyla durur.
pub fn birlikte(kaynaklar: &[PathBuf], paket: &Path, kip: Kip, k: &Kontrol) -> Sonuc<Rapor> {
    let mut v = Vec::new();
    for y in kaynaklar {
        let t = fs::canonicalize(y).map_err(|e| hata(y, e))?;
        let on = t.file_name().ok_or_else(|| ikif!("Diskin tamamı eklenemez.", "A whole drive cannot be added."))?.to_string_lossy().into_owned();
        v.push(Kaynak { yol: sade_yol(&t), on });
    }
    let ad = paket.file_stem().map_or(String::new(), |a| a.to_string_lossy().into_owned());
    yeni_paket(v, ad, paket, kip, k)
}

/// Dosya ve klasörlerden her programın açabildiği normal bir zip yapar. Asıllarına dokunmaz.
/// Zip'in uzunluğunu ve okunamadığı için dışarıda kalanları döndürür.
pub fn zip_yap(kaynaklar: &[PathBuf], hedef: &Path, k: &Kontrol) -> Sonuc<(u64, Vec<String>)> {
    use std::io::Write;
    k.asama(&ikif!("Dosyalar bulunuyor", "Finding files"));
    let haric = hedef.parent().map(tam_yol).unwrap_or_default().join(hedef.file_name().unwrap_or_default());
    let (mut dosyalar, mut klasorler, mut r) = (Vec::new(), Vec::new(), Rapor::default());
    let mut adlar = HashSet::new();
    for y in kaynaklar {
        let t = fs::canonicalize(y).map_err(|e| hata(y, e))?;
        let ad = t.file_name().ok_or_else(|| ikif!("Diskin tamamı eklenemez.", "A whole drive cannot be added."))?.to_string_lossy().into_owned();
        // Ayrı klasörlerden aynı adda iki kaynak gelebilir.
        let ad = (1..).map(|i| if i == 1 { ad.clone() } else { format!("({i}) {ad}") }).find(|a| adlar.insert(a.to_lowercase())).unwrap();
        let m = fs::metadata(&t).map_err(|e| hata(&t, e))?;
        if m.is_dir() {
            gez(&t, &ad, &haric, k, &mut dosyalar, &mut klasorler, &mut r);
        } else {
            dosyalar.push(Aday { yol: t, ad, boyut: m.file_size(), degisme: m.last_write_time(), oznitelik: 0 });
        }
    }
    k.asama(&ikif!("Zip yapılıyor", "Making the zip"));
    k.toplam(dosyalar.iter().map(|d| d.boyut).sum());
    let h = |e: &dyn std::fmt::Display| hata(hedef, e);
    let n = crate::oku::zip_kur(hedef, k, |w, gecici| {
        let mut w = w.lock().unwrap();
        for y in &klasorler {
            w.add_directory(y.as_str(), crate::oku::zip_ayari(0, 0, true)).map_err(|e| h(&e))?;
        }
        let (mut sayi, mut boyut) = (klasorler.len(), 0);
        let mut b = vec![0u8; 1 << 20];
        for d in dosyalar.iter().filter(|d| d.yol.file_name() != gecici.file_name()) {
            if k.durdu() {
                break;
            }
            let mut f = match File::open(&d.yol) {
                Ok(f) => f,
                Err(e) => {
                    r.atlanan.push(hata(&d.yol, e));
                    continue;
                }
            };
            let mut n = f.read(&mut b).map_err(|e| hata(&d.yol, e))?;
            let ham = sikisik(&b[..n], tur(&d.ad));
            w.start_file(d.ad.as_str(), crate::oku::zip_ayari(d.degisme, d.boyut, ham)).map_err(|e| h(&e))?;
            while n > 0 && !k.durdu() {
                w.write_all(&b[..n]).map_err(|e| h(&e))?;
                boyut += n as u64;
                k.ilerle(n as u64);
                n = f.read(&mut b).map_err(|e| hata(&d.yol, e))?;
            }
            sayi += 1;
        }
        Ok((sayi, boyut))
    })?;
    Ok((n, r.atlanan))
}

fn yeni_paket(kaynaklar: Vec<Kaynak>, ad: String, paket: &Path, kip: Kip, k: &Kontrol) -> Sonuc<Rapor> {
    if let Some(u) = paket.parent() {
        fs::create_dir_all(u).map_err(|e| hata(u, e))?;
    }
    let mut p = Paket::yarat(paket, Dizin { ad, kip, olusma: crate::is::simdi(), kaynaklar: kaynaklar.clone(), ..Default::default() })?;
    let s = topla(&mut p, &kaynaklar, false, k);
    let bos = p.nesil == 0;
    drop(p);
    if bos {
        // Hiç kayıt yapılamadı: az önce kendi açtığımız boş dosya kalmasın.
        let _ = fs::remove_file(paket);
    }
    s
}

/// Kaynak klasörde yeni ya da değişmiş ne varsa pakete alır. Kaynakta silineni paketten silmez.
pub fn guncelle(paket: &Path, k: &Kontrol) -> Sonuc<Rapor> {
    let mut p = Paket::yazmaya_ac(paket)?;
    let kaynaklar = p.dizin.kaynaklar.clone();
    if kaynaklar.iter().all(|y| !Path::new(&y.yol).exists()) {
        return Err(ikif!(
            "Kaynak klasör artık yerinde değil. Yeni dosyaları Kaydet ile ekleyebilirsin.",
            "The source folder is no longer there. You can add new files with Save."
        ));
    }
    topla(&mut p, &kaynaklar, false, k)
}

/// Verilen dosya ve klasörleri paketin `hedef` klasörüne ekler.
pub fn kaydet(paket: &Path, yollar: &[PathBuf], hedef: &str, k: &Kontrol) -> Sonuc<Rapor> {
    let hedef = hedef.trim_matches('/');
    if !hedef.is_empty() && !yol_guvenli(hedef) {
        return Err(ikif!("Hedef klasör adı uygun değil: {hedef}", "Invalid target folder: {hedef}"));
    }
    let mut p = Paket::yazmaya_ac(paket)?;
    let mut kaynaklar = Vec::new();
    for y in yollar {
        let t = fs::canonicalize(y).map_err(|e| hata(y, e))?;
        let ad = t.file_name().ok_or_else(|| ikif!("Diskin tamamı eklenemez.", "A whole drive cannot be added."))?.to_string_lossy().into_owned();
        kaynaklar.push(Kaynak { yol: sade_yol(&t), on: if hedef.is_empty() { ad } else { format!("{hedef}/{ad}") } });
    }
    let mut z = (*p.dizin).clone();
    for y in &kaynaklar {
        if !z.kaynaklar.contains(y) {
            z.kaynaklar.push(y.clone());
        }
    }
    p.dizin = Arc::new(z);
    topla(&mut p, &kaynaklar, true, k)
}

/// Paketteki tek dosyanın yerine verilen dosyayı koyar (paketten açılıp değiştirilen dosya).
pub fn degistir(paket: &Path, yol: &str, dosya: &Path, k: &Kontrol) -> Sonuc<Rapor> {
    let mut p = Paket::yazmaya_ac(paket)?;
    if !p.dizin.dosyalar.iter().any(|d| d.yol == yol) {
        return Err(ikif!("Pakette böyle bir dosya yok: {yol}", "No such file in the package: {yol}"));
    }
    topla(&mut p, &[Kaynak { yol: sade_yol(&tam_yol(dosya)), on: yol.into() }], true, k)
}

/// Dosya ya da klasörleri paketten çıkarır. Geri al ile dönülebilir; yer Yer aç'ta boşalır.
pub fn sil(paket: &Path, yollar: &[String]) -> Sonuc<usize> {
    let mut p = Paket::yazmaya_ac(paket)?;
    let mut z = (*p.dizin).clone();
    let s = Secim::yeni(yollar);
    let once = z.dosyalar.len() + z.klasorler.len();
    let dosya = z.dosyalar.len();
    z.dosyalar.retain(|d| !s.var(&d.yol));
    z.klasorler.retain(|d| !s.var(d));
    if once == z.dosyalar.len() + z.klasorler.len() {
        return Err(ikif!("Pakette böyle bir dosya yok.", "No such file in the package."));
    }
    // Silinen klasör Güncelle ile geri gelmesin diye onu ekleyen kaynak kaydı da gider.
    z.kaynaklar.retain(|y| y.on.is_empty() || !s.var(&y.on));
    z.haric.extend(yollar.iter().map(|y| y.trim_matches('/').to_string()));
    z.haric.sort();
    z.haric.dedup();
    let n = dosya - z.dosyalar.len();
    p.isle(z)?;
    Ok(n)
}

pub fn geri_al(paket: &Path) -> Sonuc<()> {
    Paket::yazmaya_ac(paket)?.geri_al()
}

/// Silinmiş ve eskimiş içeriğin yerini gerçekten boşaltır: yalnız yaşayanlar yeni dosyaya
/// taşınır, yeni dosya baştan sona doğrulanır, ancak ondan sonra eskisinin yerine geçer.
pub fn yer_ac(paket: &Path, k: &Kontrol) -> Sonuc<(u64, u64)> {
    let eski = Paket::yazmaya_ac(paket)?;
    let once = eski.boyut;
    let gecici = paket.with_extension("cuby-yeni");
    if gecici.exists() {
        // Yarıda kalmış önceki denememiz; asıl paket yerinde duruyor.
        fs::remove_file(&gecici).map_err(|e| hata(&gecici, e))?;
    }
    let sonuc = tasi(&eski, &gecici, k).and_then(|()| {
        k.asama(&ikif!("Yeni paket doğrulanıyor", "Verifying the new package"));
        let yeni = Paket::ac(&gecici)?;
        k.toplam(yeni.dizin.bloklar.iter().map(|b| b.ham as u64).sum());
        let d = crate::oku::dogrula(&yeni, k)?;
        let ayni = d.bozuk.is_empty() && !k.durdu() && {
            let iz = |p: &Paket| -> Vec<(String, u64, Vec<[u8; 32]>)> {
                p.dizin.dosyalar.iter().map(|d| (d.yol.clone(), d.boyut, d.parcalar.iter().map(|i| p.dizin.parcalar[*i as usize].ozet).collect())).collect()
            };
            iz(&eski) == iz(&yeni)
        };
        if ayni { Ok(yeni.boyut) } else if k.durdu() { Err(String::new()) } else { Err(ikif!("Yeni paket eskisiyle aynı çıkmadı, eskisi yerinde bırakıldı.", "The new package did not match, so the old one was kept.")) }
    });
    let yeni_boy = match sonuc {
        Ok(b) => b,
        Err(e) => {
            let _ = fs::remove_file(&gecici);
            return if e.is_empty() { Ok((once, once)) } else { Err(e) };
        }
    };
    drop(eski);
    let mut son = Ok(());
    for _ in 0..20 {
        son = fs::rename(&gecici, paket);
        if son.is_ok() {
            return Ok((once, yeni_boy));
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    let _ = fs::remove_file(&gecici);
    son.map_err(|e| hata(paket, e))?;
    Ok((once, yeni_boy))
}

fn tasi(eski: &Paket, gecici: &Path, k: &Kontrol) -> Sonuc<()> {
    let z = &eski.dizin;
    let yasa = z.yasayan();
    let mut canli = vec![0u64; z.bloklar.len()];
    let mut icinde: Vec<Vec<u32>> = vec![Vec::new(); z.bloklar.len()];
    for (i, p) in z.parcalar.iter().enumerate().filter(|(i, _)| yasa[*i]) {
        canli[p.blok as usize] += p.boy as u64;
        icinde[p.blok as usize].push(i as u32);
    }
    // Tamamı yaşayan ve yeterince dolu bloklar açılmadan taşınır; gerisi yeniden toplanır.
    let aynen: Vec<bool> = z.bloklar.iter().zip(&canli).map(|(b, c)| *c == b.ham as u64 && b.ham as usize * 2 >= z.kip.blok_boyu()).collect();
    let mut sira: Vec<usize> = (0..z.bloklar.len()).filter(|i| canli[*i] > 0).collect();
    sira.sort_by_key(|i| z.bloklar[*i].konum);
    k.toplam(sira.iter().map(|i| z.bloklar[*i].ham as u64).sum());
    k.asama(&ikif!("Yer açılıyor", "Freeing space"));

    let mut yeni = Paket::yarat(gecici, Dizin::default())?;
    let mut d = Dizin { dosyalar: Vec::new(), parcalar: Vec::new(), bloklar: Vec::new(), ..(**z).clone() };
    let mut no = vec![u32::MAX; z.parcalar.len()];
    for i in sira.iter().copied().filter(|i| aynen[*i]) {
        if k.durdu() {
            return Err(String::new());
        }
        let b = z.bloklar[i];
        let mut v = vec![0; b.boy as usize];
        tam_oku(&eski.dosya, b.konum, &mut v).map_err(|e| hata(&eski.yol, e))?;
        tam_yaz(&yeni.dosya, yeni.son, &v).map_err(|e| hata(gecici, e))?;
        let blok = d.bloklar.len() as u32;
        d.bloklar.push(Blok { konum: yeni.son, ..b });
        yeni.son += b.boy as u64;
        for p in &icinde[i] {
            no[*p as usize] = d.parcalar.len() as u32;
            d.parcalar.push(Parca { blok, ..z.parcalar[*p as usize] });
        }
        k.ilerle(b.ham as u64);
    }
    yazarak(&mut yeni, z.kip, d, k, |y, _| {
        for i in sira.iter().copied().filter(|i| !aynen[*i]) {
            if k.durdu() {
                return Err(String::new());
            }
            let b = z.bloklar[i];
            let v = blok_oku(eski, i as u32)?;
            for p in &icinde[i] {
                let c = &z.parcalar[*p as usize];
                let d = &v[c.ofs as usize..(c.ofs + c.boy) as usize];
                if blake3::hash(d).as_bytes() != &c.ozet {
                    return Err(ikif!("Pakette bozuk bir blok var; önce Doğrula ile bak.", "The package has a damaged block; run Verify first."));
                }
                no[*p as usize] = y.parca(d, c.ozet, b.tur)?;
            }
            k.ilerle(b.ham as u64);
        }
        y.dizin.dosyalar = z.dosyalar.iter().map(|f| Dosya { parcalar: f.parcalar.iter().map(|p| no[*p as usize]).collect(), ..f.clone() }).collect();
        Ok(())
    })
}

/// Paketteki hâliyle birebir aynı olduğu kanıtlanan asılları siler; tek bayt farklı olan kalır.
/// Yalnız kullanıcı pencerede onay verince çağrılır. (silinen dosya, bayt, kalan)
pub fn asillari_sil(paket: &Path, k: &Kontrol) -> Sonuc<(usize, u64, usize)> {
    let p = Paket::ac(paket)?;
    if p.dizin.yarim {
        return Err(ikif!("Paket yarım. Önce Güncelle ile tamamla.", "The package is incomplete. Finish it with Update first."));
    }
    k.asama(&ikif!("Paket doğrulanıyor", "Verifying the package"));
    k.toplam(p.dizin.bloklar.iter().map(|b| b.ham as u64).sum::<u64>() + p.dizin.asil());
    let d = crate::oku::dogrula(&p, k)?;
    if !d.bozuk.is_empty() {
        return Err(ikif!("Pakette bozuk dosya var, asıllar silinmedi.", "The package has damaged files, so the originals were kept."));
    }
    k.asama(&ikif!("Karşılaştırılıp siliniyor", "Comparing and deleting"));
    let (mut n, mut boy, mut kalan) = (0, 0, 0);
    let mut klasorler = Vec::new();
    for y in &p.dizin.kaynaklar {
        let kok = tam_yol(Path::new(&y.yol));
        let yer = |ad: &str| -> Option<PathBuf> {
            if !altinda(ad, &y.on) || !yol_guvenli(ad) {
                return None;
            }
            let ic = ad[y.on.len()..].trim_start_matches('/');
            Some(if ic.is_empty() { kok.clone() } else { kok.join(ic.replace('/', "\\")) })
        };
        for f in &p.dizin.dosyalar {
            if k.durdu() {
                return Ok((n, boy, kalan));
            }
            let Some(yol) = yer(&f.yol) else { continue };
            let Ok(m) = fs::symlink_metadata(&yol) else { continue };
            if m.file_attributes() & YENIDEN_NOKTASI != 0 || !m.is_file() {
                continue;
            }
            k.dosya(&f.yol);
            if ayni_ve_sil(&p.dizin, f, &yol) {
                n += 1;
                boy += f.boyut;
            } else {
                kalan += 1;
            }
            k.ilerle(f.boyut);
        }
        klasorler.extend(p.dizin.klasorler.iter().filter_map(|a| yer(a)));
        klasorler.push(kok.clone());
    }
    // Yalnız boş kalan klasörler gider; içinde bir şey duranı Windows zaten sildirmez.
    klasorler.sort_by_key(|k| std::cmp::Reverse(k.as_os_str().len()));
    for y in klasorler {
        let _ = fs::remove_dir(y);
    }
    Ok((n, boy, kalan))
}

fn ayni_ve_sil(z: &Dizin, f: &Dosya, yol: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    // Karşılaştırma sürerken kimse yazamasın; silme izni açık kalsın.
    let Ok(mut d) = fs::OpenOptions::new().read(true).share_mode(1 | 4).open(yol) else { return false };
    let mut v = Vec::new();
    for p in &f.parcalar {
        let p = &z.parcalar[*p as usize];
        v.clear();
        if (&mut d).take(p.boy as u64).read_to_end(&mut v).is_err() || blake3::hash(&v).as_bytes() != &p.ozet {
            return false;
        }
    }
    let mut fazla = [0u8; 1];
    if !matches!(d.read(&mut fazla), Ok(0)) {
        return false;
    }
    fs::remove_file(yol).is_ok()
}

/// Seçilen dosyaları tek pakette okuyan yardımcı.
pub fn okuyucu(paket: &Path) -> Sonuc<Okuyucu> {
    Ok(Okuyucu::yeni(Arc::new(Paket::ac(paket)?), None))
}

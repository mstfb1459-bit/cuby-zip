//! Gidip gelme, bozulma, yarıda kalma ve kötü niyetli paket denemeleri. Hepsi geçici klasörde.

use crate::bicim::*;
use crate::is::Kontrol;
use crate::oku::{cikar, dogrula, iceri_tasi, zipe_cevir, Okuyucu};
use crate::yaz::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

struct Yer(PathBuf);
impl Yer {
    fn yeni() -> Yer {
        static N: AtomicU32 = AtomicU32::new(0);
        let y = std::env::temp_dir().join(format!("cuby-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&y);
        fs::create_dir_all(&y).unwrap();
        Yer(y)
    }
    fn y(&self, s: &str) -> PathBuf {
        self.0.join(s)
    }
}
impl Drop for Yer {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn rastgele(n: usize, mut s: u64) -> Vec<u8> {
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 24) as u8
        })
        .collect()
}

fn yaz(y: &Path, b: impl AsRef<[u8]>) {
    fs::create_dir_all(y.parent().unwrap()).unwrap();
    fs::write(y, b).unwrap();
}

fn hepsi(k: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fn g(k: &Path, on: &str, v: &mut BTreeMap<String, Option<Vec<u8>>>) {
        for e in fs::read_dir(k).unwrap().map(|e| e.unwrap()) {
            let ad = format!("{on}{}", e.file_name().to_str().unwrap());
            if e.path().is_dir() {
                v.insert(ad.clone(), None);
                g(&e.path(), &format!("{ad}/"), v);
            } else {
                v.insert(ad, Some(fs::read(e.path()).unwrap()));
            }
        }
    }
    let mut v = BTreeMap::new();
    g(&fs::canonicalize(k).unwrap(), "", &mut v);
    v
}

fn proje(y: &Yer) -> PathBuf {
    let k = y.y("Işıklı Proje");
    yaz(&k.join("ana.rs"), "fn main() { println!(\"selam\"); }\n".repeat(400));
    yaz(&k.join("boş.txt"), "");
    yaz(&k.join("ğüşıöç/İçerik dosyası.md"), "# Başlık\nmetin\n".repeat(99));
    yaz(&k.join("resim.png"), rastgele(300_000, 5));
    yaz(&k.join("kopya/resim2.png"), rastgele(300_000, 5));
    yaz(&k.join("prog.exe"), [vec![0xE8, 1, 2, 0, 0, 0x90, 0xE9, 4, 0xFF, 0xFF, 0xFF].repeat(9000), rastgele(50_000, 9)].concat());
    // Akıtılarak okunan büyük dosya (24 MB üstü).
    yaz(&k.join("büyük.bin"), [rastgele(9 << 20, 1), vec![7; 12 << 20], rastgele(5 << 20, 1), rastgele(3, 4)].concat());
    fs::create_dir_all(k.join("boş klasör/içi")).unwrap();
    let uzun = (0..12).map(|i| format!("çok uzun klasör adı {i:02}")).collect::<Vec<_>>().join("\\");
    let u = fs::canonicalize(&k).unwrap().join(uzun);
    fs::create_dir_all(&u).unwrap();
    fs::write(u.join("dipte.txt"), "derin").unwrap();
    k
}

#[test]
fn gidip_gelir_her_kipte() {
    let y = Yer::yeni();
    let k = proje(&y);
    let asil = hepsi(&k);
    for (i, kip) in [Kip::Hizli, Kip::Dengeli, Kip::EnKucuk].into_iter().enumerate() {
        let p = y.y(&format!("{i}.cuby"));
        let c = Kontrol::default();
        let r = paketle(&k, &p, kip, &c).unwrap();
        assert_eq!((r.yeni, r.atlanan.len()), (8, 0));
        let a = Paket::ac(&p).unwrap();
        // İki aynı resim tek yer tutar.
        let kap = a.dizin.kaplanan();
        let yeri = |ad: &str| kap[a.dizin.dosyalar.iter().position(|d| d.yol.ends_with(ad)).unwrap()];
        assert_eq!(yeri("resim.png").min(yeri("resim2.png")), 0);
        assert!(dogrula(&a, &c).unwrap().bozuk.is_empty());
        let d = cikar(&a, &[], &y.y("cikan"), &c).unwrap();
        assert!(hepsi(&d) == asil);
        assert_eq!(fs::metadata(d.join("ana.rs")).unwrap().modified().unwrap(), fs::metadata(k.join("ana.rs")).unwrap().modified().unwrap());
        // Tek dosya okuma.
        let o = Okuyucu::yeni(Arc::new(a), None);
        for (ad, v) in asil.iter().filter_map(|(a, v)| v.as_ref().map(|v| (a, v))) {
            assert!(&o.oku_hepsi(o.bul(ad).unwrap(), u64::MAX).unwrap() == v, "{ad}");
        }
        assert_eq!(o.oku_hepsi(o.bul("ana.rs").unwrap(), 10).unwrap(), b"fn main() ");
    }
    assert!(hepsi(&k) == asil);
}

#[test]
fn guncelle_kaydet_sil_geri_al_yer_ac() {
    let y = Yer::yeni();
    let k = proje(&y);
    let p = y.y("a.cuby");
    let c = Kontrol::default();
    paketle(&k, &p, Kip::Hizli, &c).unwrap();
    let boy = fs::metadata(&p).unwrap().len();

    // Değişiklik yoksa hiçbir şey yazılmaz.
    let r = guncelle(&p, &c).unwrap();
    assert_eq!((r.ayni, r.yeni, r.degisen, fs::metadata(&p).unwrap().len()), (8, 0, 0, boy));

    // Büyük dosyanın ortasında küçük değişiklik: yalnız o parça yazılır.
    let mut b = fs::read(k.join("büyük.bin")).unwrap();
    b.splice(1_000_000..1_000_000, *b"araya giren");
    fs::write(k.join("büyük.bin"), &b).unwrap();
    yaz(&k.join("yeni/dosya.txt"), "yeni");
    fs::remove_file(k.join("boş.txt")).unwrap();
    let r = guncelle(&p, &c).unwrap();
    assert_eq!((r.degisen, r.yeni, r.kaynakta_yok), (1, 1, 1));
    assert!(r.yazilan < 2 << 20, "{}", r.yazilan);
    let a = Paket::ac(&p).unwrap();
    assert_eq!(a.dizin.dosyalar.len(), 9);
    let o = Okuyucu::yeni(Arc::new(a), None);
    assert!(o.oku_hepsi(o.bul("büyük.bin").unwrap(), u64::MAX).unwrap() == b);
    drop(o);

    // Kaynak pakettekinden eskiyse üstüne yazmaz.
    let f = fs::OpenOptions::new().write(true).open(k.join("ana.rs")).unwrap();
    f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)).unwrap();
    drop(f);
    assert_eq!(guncelle(&p, &c).unwrap().eski, 1);

    // Sil, geri al, yeniden sil. Güncelle silineni geri getirmez.
    assert_eq!(sil(&p, &["büyük.bin".into(), "kopya".into()]).unwrap(), 2);
    assert!(sil(&p, &["yok".into()]).is_err());
    assert_eq!(Paket::ac(&p).unwrap().dizin.dosyalar.len(), 7);
    geri_al(&p).unwrap();
    assert_eq!(Paket::ac(&p).unwrap().dizin.dosyalar.len(), 9);
    geri_al(&p).unwrap();
    assert_eq!(Paket::ac(&p).unwrap().dizin.dosyalar.len(), 7);
    assert_eq!(guncelle(&p, &c).unwrap().haric, 2);

    // Kaydet: dışarıdan klasör ve dosya; içeriği pakette olan yer tutmaz.
    yaz(&y.y("dis/not.txt"), "dışarıdan");
    yaz(&y.y("dis/resim3.png"), rastgele(300_000, 5));
    let r = kaydet(&p, &[y.y("dis"), y.y("dis/not.txt")], "ekler", &c).unwrap();
    assert_eq!(r.yeni, 3);
    assert!(r.yazilan < 20_000, "{}", r.yazilan);
    assert!(kaydet(&p, &[y.y("dis")], "../kac", &c).is_err());

    // Yer aç: küçülür, içindekiler aynı kalır.
    let once = cikar(&Paket::ac(&p).unwrap(), &[], &y.y("c1"), &c).unwrap();
    let (e, n) = yer_ac(&p, &c).unwrap();
    assert!(n + (9 << 20) < e, "{e} {n}");
    let a = Paket::ac(&p).unwrap();
    assert!(dogrula(&a, &c).unwrap().bozuk.is_empty());
    let sonra = cikar(&a, &[], &y.y("c2"), &c).unwrap();
    assert!(hepsi(&once) == hepsi(&sonra));
    assert!(!p.with_extension("cuby-yeni").exists());
    drop(a);

    // Açılıp değiştirilen dosya yerine konur, kaynak listesine karışmaz.
    yaz(&y.y("gecici/ana.rs"), "yeni ana");
    degistir(&p, "ana.rs", &y.y("gecici/ana.rs"), &c).unwrap();
    let o = okuyucu(&p).unwrap();
    assert_eq!(o.oku_hepsi(o.bul("ana.rs").unwrap(), 99).unwrap(), b"yeni ana");
    assert!(!o.paket.dizin.kaynaklar.iter().any(|k| k.yol.ends_with("ana.rs")));
}

#[test]
fn yarida_kesilen_yazma_eskiyi_bozmaz() {
    let y = Yer::yeni();
    let k = y.y("p");
    yaz(&k.join("a.txt"), "bir");
    let p = y.y("a.cuby");
    let c = Kontrol::default();
    paketle(&k, &p, Kip::Hizli, &c).unwrap();
    let ilk = fs::read(&p).unwrap();
    yaz(&k.join("b.txt"), rastgele(400_000, 2));
    guncelle(&p, &c).unwrap();
    let son = fs::read(&p).unwrap();

    // Yuva yazılmadan kesilmiş: sonda artık var, eski hâl açılır; sonraki güncelleme düzeltir.
    for kes in [ilk.len() + 1, ilk.len() + 200_000, son.len() - 1, son.len()] {
        let mut v = son[..kes].to_vec();
        v[..BAS as usize].copy_from_slice(&ilk[..BAS as usize]);
        fs::write(&p, &v).unwrap();
        assert_eq!(Paket::ac(&p).unwrap().dizin.dosyalar.len(), 1);
        guncelle(&p, &c).unwrap();
        let a = Paket::ac(&p).unwrap();
        assert_eq!(a.dizin.dosyalar.len(), 2);
        assert!(dogrula(&a, &c).unwrap().bozuk.is_empty());
    }
    // Yuvanın kendisi yarım yazılmış: öteki yuva geçerli.
    let mut v = son.clone();
    v[40] ^= 1; // ikinci kayıt 0. yuvada
    fs::write(&p, &v).unwrap();
    assert_eq!(Paket::ac(&p).unwrap().dizin.dosyalar.len(), 1);
}

#[test]
fn durdurulan_paket_surer() {
    let y = Yer::yeni();
    let k = proje(&y);
    let p = y.y("a.cuby");
    let c = Arc::new(Kontrol::default());
    let c2 = c.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(60));
        c2.durdur();
    });
    paketle(&k, &p, Kip::EnKucuk, &c).unwrap();
    t.join().unwrap();
    let c = Kontrol::default();
    if p.exists() {
        let a = Paket::ac(&p).unwrap();
        assert!(dogrula(&a, &c).unwrap().bozuk.is_empty());
        drop(a);
        guncelle(&p, &c).unwrap();
    } else {
        paketle(&k, &p, Kip::EnKucuk, &c).unwrap();
    }
    let a = Paket::ac(&p).unwrap();
    assert!(!a.dizin.yarim);
    let d = cikar(&a, &[], &y.y("c"), &c).unwrap();
    assert!(hepsi(&d) == hepsi(&k));
}

#[test]
fn bozulma_yakalanir() {
    let y = Yer::yeni();
    let k = proje(&y);
    let p = y.y("a.cuby");
    let c = Kontrol::default();
    paketle(&k, &p, Kip::Hizli, &c).unwrap();
    let iyi = fs::read(&p).unwrap();
    let z = Paket::ac(&p).unwrap().dizin.clone();
    for b in z.bloklar.iter() {
        let mut v = iyi.clone();
        v[b.konum as usize + b.boy as usize / 2] ^= 0x10;
        fs::write(&p, &v).unwrap();
        let a = Paket::ac(&p).unwrap();
        assert!(!dogrula(&a, &c).unwrap().bozuk.is_empty());
        assert!(cikar(&a, &[], &y.y("c"), &c).is_err());
        assert!(asillari_sil(&p, &c).is_err());
    }
    // Rastgele bozulmuş dosya programı düşürmez.
    for s in 0..200u64 {
        let mut v = iyi.clone();
        for r in rastgele(24, s + 1).chunks(8) {
            let i = u64::from_le_bytes(r.try_into().unwrap()) as usize;
            let n = v.len();
            let i = if s % 2 == 0 { n - 1 - i % 3000 } else { i % 200 };
            v[i] = v[i].wrapping_add(1 + s as u8 % 200);
        }
        fs::write(&p, &v).unwrap();
        if let Ok(a) = Paket::ac(&p) {
            let _ = dogrula(&a, &c);
        }
    }
    fs::write(&p, b"kisa").unwrap();
    assert!(Paket::ac(&p).is_err());
    assert_eq!(hepsi(&k).len(), 8 + 4 + 12);
}

#[test]
fn klasor_disina_yazamaz() {
    let y = Yer::yeni();
    let k = y.y("p");
    yaz(&k.join("a.txt"), "kötü");
    let c = Kontrol::default();
    for (i, ad) in ["../kacak.txt", "x/../../kacak.txt", "C:/kacak.txt", "\\kacak.txt", "/kacak.txt", "a.txt:gizli", "x//y", "."].iter().enumerate() {
        assert!(!yol_guvenli(ad), "{ad}");
        let p = y.y(&format!("{i}.cuby"));
        paketle(&k, &p, Kip::Hizli, &c).unwrap();
        let mut a = Paket::yazmaya_ac(&p).unwrap();
        let mut z = (*a.dizin).clone();
        z.dosyalar[0].yol = ad.to_string();
        a.isle(z).unwrap();
        drop(a);
        let a = Paket::ac(&p).unwrap();
        assert!(cikar(&a, &[], &y.y("c"), &c).is_err());
        assert!(zipe_cevir(&a, &y.y("k.zip"), &c).is_err());
    }
    assert!(!y.y("kacak.txt").exists() && !y.y("c").exists());
    // Listesi tutarsız paket hiç açılmaz.
    let p = y.y("t.cuby");
    paketle(&k, &p, Kip::Hizli, &c).unwrap();
    for boz in [|z: &mut Dizin| z.parcalar[0].boy = 1 << 30, |z: &mut Dizin| z.bloklar[0].konum = u64::MAX - 2, |z: &mut Dizin| z.dosyalar[0].parcalar[0] = 77, |z: &mut Dizin| z.bloklar[0].ham = u32::MAX] {
        let _ = fs::copy(&p, y.y("t2.cuby")).unwrap();
        let mut a = Paket::yazmaya_ac(&y.y("t2.cuby")).unwrap();
        let mut z = (*a.dizin).clone();
        boz(&mut z);
        a.isle(z).unwrap();
        drop(a);
        // Bozuk liste reddedilir, bir önceki sağlam liste açılır.
        assert_eq!(Paket::ac(&y.y("t2.cuby")).unwrap().dizin.dosyalar[0].boyut, "kötü".len() as u64);
        assert_eq!(Paket::ac(&y.y("t2.cuby")).unwrap().dizin.bloklar[0].konum, BAS);
    }
}

#[test]
fn zipe_cevrilir() {
    let y = Yer::yeni();
    let k = proje(&y);
    let p = y.y("a.cuby");
    let c = Kontrol::default();
    paketle(&k, &p, Kip::Hizli, &c).unwrap();
    zipe_cevir(&Paket::ac(&p).unwrap(), &y.y("a.zip"), &c).unwrap();
    assert!(zipe_cevir(&Paket::ac(&p).unwrap(), &y.y("a.zip"), &c).is_err());
    let mut a = zip::ZipArchive::new(fs::File::open(y.y("a.zip")).unwrap()).unwrap();
    for (ad, v) in hepsi(&k).into_iter().filter_map(|(a, v)| v.map(|v| (a, v))) {
        let mut b = Vec::new();
        std::io::Read::read_to_end(&mut a.by_name(&ad).unwrap(), &mut b).unwrap();
        assert!(b == v, "{ad}");
    }
    if crate::arsiv::yedi_zip().is_some() {
        let z = y.y("a.zip");
        let z = z.to_str().unwrap();
        let l = crate::arsiv::icindekiler(z).unwrap();
        assert_eq!(l.len(), 8);
        assert!(l.contains(&("ğüşıöç/İçerik dosyası.md".into(), fs::metadata(k.join("ğüşıöç/İçerik dosyası.md")).unwrap().len())));
        assert!(crate::arsiv::tek_oku(z, "ğüşıöç/İçerik dosyası.md", 1 << 20).unwrap() == fs::read(k.join("ğüşıöç/İçerik dosyası.md")).unwrap());
        assert_eq!(crate::arsiv::tek_oku(z, "ana.rs", 12).unwrap(), b"fn main() { ");
        let d = crate::arsiv::cikar(z, &[], &y.y("cz"), &c).unwrap();
        assert!(hepsi(&d) == hepsi(&k));
    }
}

#[test]
fn asillar_yalniz_birebir_ayniysa_silinir() {
    let y = Yer::yeni();
    let k = proje(&y);
    let p = y.y("a.cuby");
    let c = Kontrol::default();
    let asil = hepsi(&k);
    paketle(&k, &p, Kip::Hizli, &c).unwrap();
    // Biri değişti, biri uzadı, biri pakette hiç yok.
    yaz(&k.join("ana.rs"), "değişti");
    yaz(&k.join("resim.png"), [rastgele(300_000, 5), vec![1]].concat());
    yaz(&k.join("yeni.txt"), "pakette yok");
    let (n, _, kalan) = asillari_sil(&p, &c).unwrap();
    assert_eq!((n, kalan), (6, 2));
    let v = hepsi(&k);
    assert_eq!(v.keys().map(|s| s.as_str()).collect::<Vec<_>>(), ["ana.rs", "resim.png", "yeni.txt"]);
    assert!(hepsi(&cikar(&Paket::ac(&p).unwrap(), &[], &y.y("c"), &c).unwrap()) == asil);
}

#[test]
fn ayni_anda_iki_yazan_olmaz() {
    let y = Yer::yeni();
    yaz(&y.y("p/a.txt"), "x");
    let p = y.y("a.cuby");
    paketle(&y.y("p"), &p, Kip::Hizli, &Kontrol::default()).unwrap();
    let a = Paket::yazmaya_ac(&p).unwrap();
    assert!(Paket::yazmaya_ac(&p).is_err());
    assert!(Paket::ac(&p).is_ok());
    drop(a);
    assert!(Paket::yazmaya_ac(&p).is_ok());
}

#[test]
fn birlikte_paketlenen_dosyalar_ayni_cikar() {
    let y = Yer::yeni();
    let p = proje(&y);
    yaz(&y.y("tek.txt"), "yalnız");
    let h = y.y("iki.cuby");
    birlikte(&[p.clone(), y.y("tek.txt")], &h, Kip::Hizli, &Kontrol::default()).unwrap();
    let k = cikar(&Paket::ac(&h).unwrap(), &[], &y.y("c"), &Kontrol::default()).unwrap();
    assert_eq!(hepsi(&k.join("Işıklı Proje")), hepsi(&p));
    assert_eq!(fs::read(k.join("tek.txt")).unwrap(), "yalnız".as_bytes());
}

#[test]
fn iceri_tasima_var_olani_ezmez() {
    let y = Yer::yeni();
    yaz(&y.y("kok/a.txt"), "yeni");
    yaz(&y.y("kok/alt/b.txt"), "b");
    yaz(&y.y("ust/a.txt"), "eski");
    iceri_tasi(&y.y("kok"), &y.y("ust")).unwrap();
    let h = hepsi(&y.y("ust"));
    assert_eq!(h["a.txt"].as_deref(), Some(&b"eski"[..]));
    assert!(h.values().flatten().any(|v| v == b"yeni"), "yeni dosya kaybolmamalı: {:?}", h.keys());
    assert!(h.values().flatten().any(|v| v == b"b"));
}

#[test]
fn siradan_dosyalar_zip_olur() {
    let y = Yer::yeni();
    let p = proje(&y);
    yaz(&y.y("x/not.txt"), "bir");
    yaz(&y.y("z/not.txt"), "iki");
    let h = y.y("o.zip");
    let (_, atlanan) = zip_yap(&[p.clone(), y.y("x/not.txt"), y.y("z/not.txt")], &h, &Kontrol::default()).unwrap();
    assert!(atlanan.is_empty());
    let mut z = zip::ZipArchive::new(fs::File::open(&h).unwrap()).unwrap();
    z.extract(y.y("c")).unwrap();
    let c = hepsi(&y.y("c"));
    assert_eq!(hepsi(&y.y("c/Işıklı Proje")), hepsi(&p));
    for v in [&b"bir"[..], b"iki"] {
        assert!(c.values().flatten().any(|x| x == v), "aynı adlı iki dosya da durmalı: {:?}", c.keys());
    }
    let once = fs::read(&h).unwrap();
    assert!(zip_yap(&[p], &h, &Kontrol::default()).is_err(), "var olan zip ezilmemeli");
    assert_eq!(fs::read(&h).unwrap(), once);
}

#[test]
fn yedi_zipten_yalniz_secilen_cikar() {
    let Some(yz) = crate::arsiv::yedi_zip() else { return };
    let y = Yer::yeni();
    let p = proje(&y);
    let a = y.y("a.7z");
    assert!(std::process::Command::new(yz).args(["a", "-bso0", "-mx1"]).arg(&a).arg(&p).status().unwrap().success());
    let k = crate::arsiv::cikar(a.to_str().unwrap(), &["Işıklı Proje/ğüşıöç".into(), "Işıklı Proje/ana.rs".into()], &y.y("c"), &Kontrol::default()).unwrap();
    let h = hepsi(&k);
    let mut d: Vec<_> = h.iter().filter(|e| e.1.is_some()).map(|e| e.0.rsplit('/').next().unwrap()).collect();
    d.sort();
    assert_eq!(d, ["ana.rs", "İçerik dosyası.md"]);
}
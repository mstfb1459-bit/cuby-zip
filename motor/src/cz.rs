//! `cz`: aynı motorun komut satırı. Buradan yapılan her iş pencerede görünür
//! ve oradan durdurulabilir. Asılları silme komutu bilerek yoktur, onu yalnız pencere yapar.

use cuby_motor::is::{basla, boy, kat, kaydet as kayda, Kim, Surec};
use cuby_motor::{arsiv, is, oku, yaz, Kip, Paket, Sonuc};
use std::path::{Path, PathBuf};
use std::time::Instant;

const YARDIM: &str = "cz paketle <klasör> <paket.cuby> [hizli|dengeli|enkucuk]
cz guncelle <paket>                 kaynaktaki yeni ve değişenleri al
cz kaydet <paket> <pakette klasör|-> <dosya ya da klasör>...
cz sil <paket> <pakette yol>...     cz geri-al <paket>     cz yer-ac <paket>
cz liste <paket> [klasör]           cz oku <paket> <yol>   cz bilgi <paket>
cz dogrula <paket>                  cz cikar <paket> <üst klasör> [yol...]
cz zip <paket> <hedef.zip>          cz zip-yap <hedef.zip> <dosya ya da klasör>...
cz tara [kök...]                    cz ara <kelime...>
cz durum   cz dur   cz kayit";

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    // Paketin tam yolu yerine adı da yeter: pencerenin listesinden bulunur.
    let paketli = ["guncelle", "kaydet", "sil", "geri-al", "yer-ac", "liste", "oku", "bilgi", "dogrula", "cikar", "zip"];
    if a.len() > 1 && paketli.contains(&a[0].as_str()) && !Path::new(&a[1]).exists() {
        let ara = a[1].to_lowercase();
        let ad = |y: &str| Path::new(y).file_stem().map_or(String::new(), |s| s.to_string_lossy().to_lowercase());
        let v = arsiv::yukle();
        let uyan: Vec<_> = v.iter().filter(|x| x.cuby() && ad(&x.yol) == ara).collect();
        match uyan[..] {
            [b] => a[1] = b.yol.clone(),
            [] => {
                eprintln!("\"{}\" adında bir paket yok.", a[1]);
                std::process::exit(1);
            }
            _ => {
                eprintln!("Bu adda {} paket var, tam yolunu yaz:", uyan.len());
                uyan.iter().for_each(|x| eprintln!("  {}", x.yol));
                std::process::exit(1);
            }
        }
    }
    if let Err(e) = calis(&a) {
        eprintln!("{e}");
        std::process::exit(1);
    }
    // Pencerenin arşiv listesi de bu değişikliği görsün.
    let paket = match a.first().map_or("", |s| s) {
        "paketle" => a.get(2),
        "guncelle" | "kaydet" | "sil" | "geri-al" | "yer-ac" => a.get(1),
        _ => None,
    };
    if let Some(p) = paket {
        arsiv::ekle(&yaz::sade_yol(&yaz::tam_yol(Path::new(p))));
    }
}

fn yap<T>(ad: &str, f: impl FnOnce(&Surec) -> Sonuc<(T, String)>) -> Sonuc<T> {
    let s = basla(Kim::Komut, ad)?;
    let t = Instant::now();
    let r = f(&s);
    let durdu = s.k.durdu();
    match r {
        Ok((v, m)) => {
            let m = if durdu { format!("{ad}: durduruldu. {m}") } else { format!("{ad}: {m}") };
            kayda(Kim::Komut, &m, true);
            println!("{m} ({:.1} sn)", t.elapsed().as_secs_f32());
            Ok(v)
        }
        Err(e) => {
            kayda(Kim::Komut, &format!("{ad}: {e}"), false);
            Err(e)
        }
    }
}

fn ozet(r: &yaz::Rapor) -> String {
    for a in r.atlanan.iter().take(20) {
        eprintln!("atlandı: {a}");
    }
    r.ozet()
}

fn calis(a: &[String]) -> Sonuc<()> {
    let g = |i: usize| a.get(i).map(String::as_str).ok_or(YARDIM.to_string());
    let ad = |y: &str| Path::new(y).file_stem().map_or(String::new(), |a| a.to_string_lossy().into_owned());
    match a.first().map_or("", |s| s) {
        "paketle" => {
            let kip = match a.get(3).map_or("dengeli", |s| s) {
                "hizli" => Kip::Hizli,
                "dengeli" => Kip::Dengeli,
                "enkucuk" => Kip::EnKucuk,
                _ => return Err(YARDIM.into()),
            };
            let (k, p) = (g(1)?, g(2)?);
            yap(&format!("Paketle {}", ad(p)), |s| {
                let r = yaz::paketle(Path::new(k), Path::new(p), kip, &s.k)?;
                let m = if Path::new(p).exists() && !r.durdu {
                    let q = Paket::ac(Path::new(p))?;
                    format!(" {} → {}, {}", boy(q.dizin.asil()), boy(q.boyut), kat(q.dizin.asil(), q.boyut))
                } else {
                    String::new()
                };
                Ok(((), ozet(&r) + &m))
            })
        }
        "guncelle" => yap(&format!("Güncelle {}", ad(g(1)?)), |s| Ok(((), ozet(&yaz::guncelle(Path::new(g(1)?), &s.k)?)))),
        "kaydet" => {
            let h = g(2)?;
            g(3)?;
            let y: Vec<PathBuf> = a[3..].iter().map(PathBuf::from).collect();
            yap(&format!("Kaydet {}", ad(g(1)?)), |s| Ok(((), ozet(&yaz::kaydet(Path::new(g(1)?), &y, if h == "-" { "" } else { h }, &s.k)?))))
        }
        "sil" => {
            g(2)?;
            yap(&format!("Sil {}", ad(g(1)?)), |_| Ok(((), format!("{} dosya çıkarıldı", yaz::sil(Path::new(g(1)?), &a[2..])?))))
        }
        "geri-al" => yap(&format!("Geri al {}", ad(g(1)?)), |_| Ok(((), yaz::geri_al(Path::new(g(1)?)).map(|()| "oldu".to_string())?))),
        "yer-ac" => yap(&format!("Yer aç {}", ad(g(1)?)), |s| {
            let (o, y) = yaz::yer_ac(Path::new(g(1)?), &s.k)?;
            Ok(((), format!("{} → {}", boy(o), boy(y))))
        }),
        "dogrula" => {
            let p = Paket::ac(Path::new(g(1)?))?;
            let b = yap(&format!("Doğrula {}", ad(g(1)?)), |s| {
                s.k.toplam(p.dizin.bloklar.iter().map(|b| b.ham as u64).sum());
                let d = oku::dogrula(&p, &s.k)?;
                let m = if d.bozuk.is_empty() { format!("{} dosya, {} sağlam", d.dosya, boy(d.bayt)) } else { format!("{} dosya BOZUK", d.bozuk.len()) };
                Ok((d.bozuk, m))
            })?;
            b.iter().for_each(|b| println!("bozuk: {b}"));
            if b.is_empty() { Ok(()) } else { Err("Paket sağlam değil.".into()) }
        }
        "cikar" => {
            let p = Paket::ac(Path::new(g(1)?))?;
            let h = g(2)?;
            yap(&format!("Dışarı çıkar {}", ad(g(1)?)), |s| {
                let y = oku::cikar(&p, &a[3..], Path::new(h), &s.k)?;
                Ok(((), yaz::sade_yol(&y)))
            })
        }
        "zip" => {
            let p = Paket::ac(Path::new(g(1)?))?;
            let h = g(2)?;
            yap(&format!("Zip'e çevir {}", ad(g(1)?)), |s| Ok(((), format!("{h}, {}", boy(oku::zipe_cevir(&p, Path::new(h), &s.k)?)))))
        }
        "zip-yap" => {
            let h = g(1)?;
            g(2)?;
            let y: Vec<PathBuf> = a[2..].iter().map(PathBuf::from).collect();
            yap(&format!("Zip yap {}", ad(h)), |s| {
                let (n, atlanan) = yaz::zip_yap(&y, Path::new(h), &s.k)?;
                atlanan.iter().for_each(|a| eprintln!("okunamadı: {a}"));
                Ok(((), format!("{h}, {}, okunamayan {}", boy(n), atlanan.len())))
            })
        }
        "bilgi" => {
            let p = Paket::ac(Path::new(g(1)?))?;
            let z = &p.dizin;
            println!("ad: {}\ndosya: {}\nasıl: {}\npaket: {}\n{} küçük\nkip: {}\nblok: {}  parça: {}\nyarım: {}", z.ad, z.dosyalar.len(), boy(z.asil()), boy(p.boyut), kat(z.asil(), p.boyut), z.kip.ad(), z.bloklar.len(), z.parcalar.len(), z.yarim);
            let mut t = std::collections::BTreeMap::<u8, (u64, u64)>::new();
            for b in &z.bloklar {
                let e = t.entry(b.tur).or_default();
                e.0 += b.ham as u64;
                e.1 += b.boy as u64;
            }
            t.iter().for_each(|(t, (h, b))| println!("  tür {t}: {} → {} ({})", boy(*h), boy(*b), kat(*h, *b)));
            Ok(())
        }
        "liste" => {
            let p = Paket::ac(Path::new(g(1)?))?;
            let on = a.get(2).map_or("", |s| s);
            let k = p.dizin.kaplanan();
            for (d, k) in p.dizin.dosyalar.iter().zip(k).filter(|d| cuby_motor::bicim::altinda(&d.0.yol, on)) {
                println!("{:>10} {:>10}  {}", boy(d.boyut), boy(k), d.yol);
            }
            Ok(())
        }
        "oku" => {
            use std::io::Write;
            let o = yaz::okuyucu(Path::new(g(1)?))?;
            let d = o.bul(g(2)?).ok_or("Pakette böyle bir dosya yok.")?;
            let mut c = std::io::stdout().lock();
            o.oku(d, u64::MAX, |b| c.write_all(b).map_err(|e| e.to_string()))
        }
        "tara" => {
            let k: Vec<PathBuf> = if a.len() > 1 { a[1..].iter().map(PathBuf::from).collect() } else { vec!["C:\\".into(), "D:\\".into()] };
            yap("Arşivleri tara", |s| {
                let v = arsiv::tara(&k, arsiv::yukle(), &s.k, &arsiv::sakla);
                let d: usize = v.iter().filter_map(|a| a.icerik.as_ref()).map(|i| i.len()).sum();
                Ok(((), format!("{} arşiv, içinde {d} dosya, {}", v.len(), boy(v.iter().map(|a| a.boyut).sum()))))
            })
        }
        "ara" => {
            g(1)?;
            let v = arsiv::yukle();
            let t = Instant::now();
            let h = arsiv::Aranan::yeni(&v);
            let t2 = Instant::now();
            let r = h.ara(&v, &a[1..].join(" "), 200);
            for b in &r {
                println!("{}  {}  {}", v[b.arsiv].yol, b.ic, boy(b.boyut));
            }
            println!("{} sonuç (hazırlık {:?}, arama {:?})", r.len(), t2 - t, t2.elapsed());
            Ok(())
        }
        "durum" => {
            match is::durum() {
                Some(s) => println!("{}: {} · {} {} {}/{}", s.kim.ad(), s.ad, s.asama, s.dosya, boy(s.biten), boy(s.toplam)),
                None => println!("Süren iş yok."),
            }
            Ok(())
        }
        "dur" => {
            println!("{}", if is::durdur() { "Durdurma istendi." } else { "Süren iş yok." });
            Ok(())
        }
        "kayit" => {
            is::kayitlar(30).iter().rev().for_each(|k| println!("{} {}: {}", k.z, k.kim.ad(), k.ne));
            Ok(())
        }
        _ => Err(YARDIM.into()),
    }
}

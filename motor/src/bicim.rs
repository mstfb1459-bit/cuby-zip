//! Paket dosyasının biçimi.
//!
//! Dosya yalnız sona eklenerek büyür: önce bloklar, sonra liste (dizin) yazılır, en son baştaki
//! iki yuvadan eskisi yeni listeyi gösterecek şekilde değişir. Elektrik kesilse bile öteki yuva
//! sağlam kalır, yani paket ya eski hâlinde ya yeni hâlinde açılır.

use corseus_ortak::ikif;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub type Sonuc<T> = Result<T, String>;

pub const UZANTI: &str = "cuby";
const SIHIR: &[u8; 8] = b"CUBYZIP1";
/// İki yuva ayrı 4 KB dilimlerde durur; yarım kalan yazma ikisini birden bozamaz.
const YUVA_ARASI: u64 = 4096;
pub const BAS: u64 = 2 * YUVA_ARASI;
/// Bozuk ya da kötü niyetli dosya belleği dolduramasın diye üst sınırlar.
pub const EN_COK_BLOK: u32 = 128 << 20;
const EN_COK_DIZIN: usize = 3 << 30;

/// Bir içerik parçası. Aynı içerik kaç dosyada geçerse geçsin bir kez saklanır.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Parca {
    pub ozet: [u8; 32],
    pub blok: u32,
    pub ofs: u32,
    pub boy: u32,
}

/// Birlikte sıkıştırılmış parçalar.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct Blok {
    pub konum: u64,
    pub boy: u32,
    pub ham: u32,
    pub tur: u8,
    /// 0: olduğu gibi, 1: zstd, 2: zstd + program kodu süzgeci, 3 ve 4: aynısı lzma ile.
    pub yontem: u8,
    pub ozet: [u8; 16],
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Dosya {
    /// Paket içindeki yol, `/` ile ayrılır.
    pub yol: String,
    pub boyut: u64,
    /// Windows dosya zamanı (100 ns).
    pub degisme: u64,
    pub oznitelik: u32,
    pub parcalar: Vec<u32>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub enum Kip {
    Hizli,
    #[default]
    Dengeli,
    EnKucuk,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Kaynak {
    pub yol: String,
    /// Pakette hangi klasörün altına gelir (boş: kök).
    pub on: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Dizin {
    pub ad: String,
    pub kip: Kip,
    pub olusma: u64,
    /// Son paketleme yarıda kesildi; Güncelle kaldığı yerden sürdürür.
    pub yarim: bool,
    pub kaynaklar: Vec<Kaynak>,
    /// Kullanıcının sildikleri: kaynakta dursa da Güncelle bunları geri getirmez.
    pub haric: Vec<String>,
    pub dosyalar: Vec<Dosya>,
    pub klasorler: Vec<String>,
    pub parcalar: Vec<Parca>,
    pub bloklar: Vec<Blok>,
}

#[derive(Clone, Copy, Debug)]
struct Yuva {
    nesil: u64,
    konum: u64,
    boy: u64,
    ozet: [u8; 32],
}

impl Yuva {
    fn yaz(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(96);
        b.extend(SIHIR);
        b.extend(self.nesil.to_le_bytes());
        b.extend(self.konum.to_le_bytes());
        b.extend(self.boy.to_le_bytes());
        b.extend(self.ozet);
        let o = blake3::hash(&b);
        b.extend(o.as_bytes());
        b
    }
    fn oku(b: &[u8; 96]) -> Option<Yuva> {
        if &b[..8] != SIHIR || blake3::hash(&b[..64]).as_bytes()[..] != b[64..] {
            return None;
        }
        let s = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        Some(Yuva { nesil: s(8), konum: s(16), boy: s(24), ozet: b[32..64].try_into().unwrap() })
    }
}

pub fn hata(yol: &Path, e: impl std::fmt::Display) -> String {
    format!("{}: {e}", yol.display())
}

pub fn tam_oku(d: &File, mut konum: u64, mut b: &mut [u8]) -> std::io::Result<()> {
    while !b.is_empty() {
        match d.seek_read(b, konum)? {
            0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            n => {
                konum += n as u64;
                b = &mut b[n..];
            }
        }
    }
    Ok(())
}

pub fn tam_yaz(d: &File, mut konum: u64, mut b: &[u8]) -> std::io::Result<()> {
    while !b.is_empty() {
        match d.seek_write(b, konum)? {
            0 => return Err(std::io::ErrorKind::WriteZero.into()),
            n => {
                konum += n as u64;
                b = &b[n..];
            }
        }
    }
    Ok(())
}

/// Açık paket.
pub struct Paket {
    pub yol: PathBuf,
    pub dosya: File,
    pub dizin: Arc<Dizin>,
    pub boyut: u64,
    pub nesil: u64,
    /// Geri al'ın döneceği liste var mı.
    pub geri_var: bool,
    /// Yazmaya buradan devam edilir.
    pub son: u64,
}

const OKU: u32 = 1;
const YAZ: u32 = 2;
const SIL: u32 = 4;

fn yuvalar(d: &File) -> [Option<Yuva>; 2] {
    [0, 1].map(|i| {
        let mut b = [0u8; 96];
        tam_oku(d, i * YUVA_ARASI, &mut b).ok()?;
        Yuva::oku(&b)
    })
}

fn dizin_oku(d: &File, boyut: u64, y: &Yuva) -> Sonuc<Dizin> {
    let bozuk = || ikif!("Paketin listesi bozuk.", "The package list is damaged.");
    if y.konum < BAS || y.konum.checked_add(y.boy).is_none_or(|s| s > boyut) || y.boy as usize > EN_COK_DIZIN {
        return Err(bozuk());
    }
    let mut b = vec![0u8; y.boy as usize];
    tam_oku(d, y.konum, &mut b).map_err(|e| e.to_string())?;
    if blake3::hash(&b).as_bytes() != &y.ozet {
        return Err(bozuk());
    }
    let mut ham = Vec::new();
    use std::io::Read;
    zstd::Decoder::new(&b[..]).map_err(|e| e.to_string())?.take(EN_COK_DIZIN as u64).read_to_end(&mut ham).map_err(|_| bozuk())?;
    let z: Dizin = postcard::from_bytes(&ham).map_err(|_| bozuk())?;
    // Sayılar tutarlı mı? Sonraki bütün okumalar buna güvenir.
    let blok_iyi = z.bloklar.iter().all(|b| b.ham <= EN_COK_BLOK && b.konum >= BAS && b.konum.saturating_add(b.boy as u64) <= boyut);
    let parca_iyi = z.parcalar.iter().all(|p| z.bloklar.get(p.blok as usize).is_some_and(|b| p.ofs as u64 + p.boy as u64 <= b.ham as u64));
    let dosya_iyi = z.dosyalar.iter().all(|f| {
        let mut t = 0u64;
        f.parcalar.iter().all(|p| z.parcalar.get(*p as usize).map(|p| t += p.boy as u64).is_some()) && t == f.boyut
    });
    if blok_iyi && parca_iyi && dosya_iyi { Ok(z) } else { Err(bozuk()) }
}

impl Paket {
    pub fn ac(yol: &Path) -> Sonuc<Paket> {
        Self::ac_ile(yol, false)
    }

    /// Yazmak için açar. Aynı anda ikinci bir yazan olamaz, okuyanlar olabilir.
    pub fn yazmaya_ac(yol: &Path) -> Sonuc<Paket> {
        Self::ac_ile(yol, true)
    }

    fn ac_ile(yol: &Path, yaz: bool) -> Sonuc<Paket> {
        let d = OpenOptions::new()
            .read(true)
            .write(yaz)
            .share_mode(if yaz { OKU | SIL } else { OKU | YAZ | SIL })
            .open(yol)
            .map_err(|e| hata(yol, e))?;
        let boyut = d.metadata().map_err(|e| hata(yol, e))?.len();
        let mut y: Vec<Yuva> = yuvalar(&d).into_iter().flatten().collect();
        y.sort_by_key(|y| std::cmp::Reverse(y.nesil));
        if y.is_empty() {
            let mut bas = vec![0u8; boyut.min(8192) as usize];
            if boyut >= 8192 && d.seek_read(&mut bas, 0).is_ok_and(|n| n == bas.len()) && bas.iter().all(|b| *b == 0) {
                return Err(hata(yol, ikif!("Bu paket henüz tamamlanmadı, içinde kayıtlı dosya yok.", "This package was never finished and holds no files yet.")));
            }
            return Err(hata(yol, ikif!("Bu bir Cuby paketi değil ya da başı bozuk.", "Not a Cuby package, or its header is damaged.")));
        }
        let mut ilk_hata = String::new();
        for (i, a) in y.iter().enumerate() {
            match dizin_oku(&d, boyut, a) {
                Ok(z) => {
                    let geri = i == 0 && y.len() == 2;
                    let son = y.iter().map(|y| y.konum.saturating_add(y.boy)).max().unwrap_or(BAS).clamp(BAS, boyut);
                    return Ok(Paket { yol: yol.into(), dosya: d, dizin: Arc::new(z), boyut, nesil: a.nesil, geri_var: geri, son });
                }
                Err(e) => ilk_hata = e,
            }
        }
        Err(hata(yol, ilk_hata))
    }

    /// Yeni, boş dosya. Var olanın üstüne yazmaz.
    pub fn yarat(yol: &Path, dizin: Dizin) -> Sonuc<Paket> {
        let d = OpenOptions::new().read(true).write(true).create_new(true).share_mode(OKU | SIL).open(yol).map_err(|e| hata(yol, e))?;
        tam_yaz(&d, 0, &vec![0u8; BAS as usize]).map_err(|e| hata(yol, e))?;
        Ok(Paket { yol: yol.into(), dosya: d, dizin: Arc::new(dizin), boyut: BAS, nesil: 0, geri_var: false, son: BAS })
    }

    /// Listeyi yazar ve paketi yeni hâline geçirir.
    pub fn isle(&mut self, dizin: Dizin) -> Sonuc<()> {
        let h = |e: std::io::Error| hata(&self.yol, e);
        let ham = postcard::to_stdvec(&dizin).map_err(|e| e.to_string())?;
        let b = zstd::bulk::compress(&ham, 6).map_err(|e| e.to_string())?;
        let y = Yuva { nesil: self.nesil + 1, konum: self.son, boy: b.len() as u64, ozet: *blake3::hash(&b).as_bytes() };
        tam_yaz(&self.dosya, y.konum, &b).map_err(h)?;
        self.dosya.set_len(y.konum + y.boy).map_err(h)?;
        self.dosya.sync_data().map_err(h)?;
        tam_yaz(&self.dosya, y.nesil % 2 * YUVA_ARASI, &y.yaz()).map_err(h)?;
        self.dosya.sync_data().map_err(h)?;
        self.geri_var = self.nesil > 0;
        self.nesil = y.nesil;
        self.son = y.konum + y.boy;
        self.boyut = self.son;
        self.dizin = Arc::new(dizin);
        Ok(())
    }

    /// Son değişiklikten önceki listeye döner. İkinci kez çağrılırsa ileri alır.
    pub fn geri_al(&mut self) -> Sonuc<()> {
        let h = |e: std::io::Error| hata(&self.yol, e);
        let yok = || ikif!("Geri alınacak bir değişiklik yok.", "There is nothing to undo.");
        let mut y: Vec<Yuva> = yuvalar(&self.dosya).into_iter().flatten().collect();
        y.sort_by_key(|y| y.nesil);
        if y.len() < 2 {
            return Err(yok());
        }
        let z = dizin_oku(&self.dosya, self.boyut, &y[0]).map_err(|_| yok())?;
        let yeni = Yuva { nesil: self.nesil + 1, ..y[0] };
        tam_yaz(&self.dosya, yeni.nesil % 2 * YUVA_ARASI, &yeni.yaz()).map_err(h)?;
        self.dosya.sync_data().map_err(h)?;
        self.nesil = yeni.nesil;
        self.dizin = Arc::new(z);
        Ok(())
    }
}

impl Dizin {
    pub fn asil(&self) -> u64 {
        self.dosyalar.iter().map(|d| d.boyut).sum()
    }

    /// Hangi parçalar hâlâ bir dosyada kullanılıyor.
    pub fn yasayan(&self) -> Vec<bool> {
        let mut v = vec![false; self.parcalar.len()];
        for p in self.dosyalar.iter().flat_map(|d| &d.parcalar) {
            v[*p as usize] = true;
        }
        v
    }

    /// Dosya başına pakette kapladığı yer. Tekrar eden içerik ilk geçtiği dosyaya yazılır.
    pub fn kaplanan(&self) -> Vec<u64> {
        let mut gorulen = vec![false; self.parcalar.len()];
        self.dosyalar
            .iter()
            .map(|d| {
                let mut t = 0.0f64;
                for p in &d.parcalar {
                    if !std::mem::replace(&mut gorulen[*p as usize], true) {
                        let p = &self.parcalar[*p as usize];
                        let b = &self.bloklar[p.blok as usize];
                        t += p.boy as f64 * b.boy as f64 / b.ham.max(1) as f64;
                    }
                }
                t.ceil() as u64
            })
            .collect()
    }

    /// Yalnız koşulu sağlayan parça ve blokları bırakır, numaraları yeniler.
    pub fn sadelestir(&mut self, tut: impl Fn(usize, &Parca) -> bool) {
        let mut blok_no = vec![u32::MAX; self.bloklar.len()];
        let mut parca_no = vec![u32::MAX; self.parcalar.len()];
        let (mut bloklar, mut parcalar) = (Vec::new(), Vec::new());
        for (i, p) in self.parcalar.iter().enumerate() {
            if !tut(i, p) {
                continue;
            }
            let b = &mut blok_no[p.blok as usize];
            if *b == u32::MAX {
                *b = bloklar.len() as u32;
                bloklar.push(self.bloklar[p.blok as usize]);
            }
            parca_no[i] = parcalar.len() as u32;
            parcalar.push(Parca { blok: *b, ..*p });
        }
        self.dosyalar.retain_mut(|d| {
            d.parcalar.iter_mut().all(|p| {
                *p = parca_no[*p as usize];
                *p != u32::MAX
            })
        });
        self.bloklar = bloklar;
        self.parcalar = parcalar;
    }
}

/// Paketten dışarı yazılacak yol güvenli mi: hedef klasörün dışına çıkamaz.
pub fn yol_guvenli(y: &str) -> bool {
    !y.is_empty()
        && y.split('/').all(|p| {
            !p.is_empty() && p != "." && p != ".." && !p.chars().any(|c| c < ' ' || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        })
}

/// `yol`, `sec` dosyasının kendisi mi ya da o klasörün içinde mi (boş: hepsi).
pub fn altinda(yol: &str, sec: &str) -> bool {
    sec.is_empty() || (yol.len() == sec.len() && yol == sec) || (yol.len() > sec.len() && yol.starts_with(sec) && yol.as_bytes()[sec.len()] == b'/')
}

/// Yan yana seçimleri hızlı eşleştirir: binlerce seçimde de her yol yalnız kendi üst klasörlerine bakar.
pub struct Secim(std::collections::HashSet<String>);

impl Secim {
    pub fn yeni(s: &[String]) -> Secim {
        Secim(s.iter().map(|s| s.trim_matches('/').to_string()).collect())
    }
    pub fn var(&self, yol: &str) -> bool {
        self.0.contains("") || self.0.contains(yol) || yol.match_indices('/').any(|(i, _)| self.0.contains(&yol[..i]))
    }
}

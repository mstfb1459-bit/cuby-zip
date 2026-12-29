//! C hızlı alan: D'deki paketlerin sık okunan blokları C'de, sıkıştırılmış hâlde durur.
//! Yer bitince en uzun süredir okunmayan blok gider. C'de her zaman 1 GB boş bırakılır.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU64, Ordering::Relaxed},
    Mutex,
};
use std::time::SystemTime;

pub const EN_COK: u64 = 500 << 20;
const BOS_KALSIN: u64 = 1 << 30;

type Ozet = [u8; 16];

pub struct HizliAlan {
    klasor: PathBuf,
    en_cok: AtomicU64,
    ic: Mutex<(HashMap<Ozet, (u64, SystemTime)>, u64)>,
}

fn ad(o: &Ozet) -> String {
    o.iter().map(|b| format!("{b:02x}")).collect()
}

fn coz_ad(s: &str) -> Option<Ozet> {
    let mut o = [0; 16];
    if s.len() != 32 || !s.is_ascii() {
        return None;
    }
    for (i, b) in o.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(o)
}

/// Sürücüdeki boş yer.
pub fn bos_yer(y: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let y: Vec<u16> = y.as_os_str().encode_wide().chain([0]).collect();
    let mut b = 0u64;
    let s = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(y.as_ptr(), &mut b, std::ptr::null_mut(), std::ptr::null_mut()) };
    (s != 0).then_some(b)
}

impl HizliAlan {
    pub fn ac(klasor: PathBuf, en_cok: u64) -> HizliAlan {
        let _ = fs::create_dir_all(&klasor);
        let mut h = HashMap::new();
        let mut t = 0;
        for g in fs::read_dir(&klasor).into_iter().flatten().flatten() {
            let (Some(o), Ok(m)) = (g.file_name().to_str().and_then(coz_ad), g.metadata()) else { continue };
            t += m.len();
            h.insert(o, (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
        }
        HizliAlan { klasor, en_cok: AtomicU64::new(en_cok), ic: Mutex::new((h, t)) }
    }

    pub fn dolu(&self) -> u64 {
        self.ic.lock().unwrap().1
    }

    /// Şu an izin verilen en büyük boy.
    pub fn sinir(&self) -> u64 {
        let bos = bos_yer(&self.klasor).unwrap_or(0);
        self.en_cok.load(Relaxed).min((self.dolu() + bos).saturating_sub(BOS_KALSIN))
    }

    /// Sınırı değiştirir; küçüldüyse fazlalık hemen boşaltılır.
    pub fn sinir_koy(&self, en_cok: u64) {
        self.en_cok.store(en_cok, Relaxed);
        let sinir = self.sinir();
        self.sigdir(&mut self.ic.lock().unwrap(), sinir);
    }

    /// En uzun süredir okunmayanları atarak `sinir`e iner.
    fn sigdir(&self, ic: &mut (HashMap<Ozet, (u64, SystemTime)>, u64), sinir: u64) {
        while ic.1 > sinir {
            let Some(e) = ic.0.iter().min_by_key(|e| e.1 .1).map(|e| *e.0) else { break };
            let b = ic.0.remove(&e).unwrap().0;
            ic.1 -= b;
            let _ = fs::remove_file(self.klasor.join(ad(&e)));
        }
    }

    pub fn al(&self, o: &Ozet, boy: u32) -> Option<Vec<u8>> {
        let mut ic = self.ic.lock().unwrap();
        let e = ic.0.get_mut(o)?;
        let y = self.klasor.join(ad(o));
        match fs::read(&y) {
            Ok(v) if v.len() == boy as usize && blake3::hash(&v).as_bytes()[..16] == o[..] => {
                let s = SystemTime::now();
                // Sıra bilgisi kapanıp açılınca da kalsın; dakikada birden sık yazılmaz.
                if s.duration_since(e.1).is_ok_and(|d| d.as_secs() > 60) {
                    let _ = fs::OpenOptions::new().write(true).open(&y).and_then(|d| d.set_modified(s));
                }
                e.1 = s;
                Some(v)
            }
            // Bozulmuş ya da dışarıdan silinmiş kopya: at, D'den okunsun.
            _ => {
                let b = e.0;
                ic.0.remove(o);
                ic.1 -= b;
                let _ = fs::remove_file(y);
                None
            }
        }
    }

    pub fn koy(&self, o: &Ozet, v: &[u8]) {
        let sinir = self.sinir();
        let boy = v.len() as u64;
        if boy > sinir {
            return;
        }
        let mut ic = self.ic.lock().unwrap();
        if ic.0.contains_key(o) {
            return;
        }
        self.sigdir(&mut ic, sinir - boy);
        let y = self.klasor.join(ad(o));
        if fs::write(&y, v).is_ok() {
            ic.0.insert(*o, (boy, SystemTime::now()));
            ic.1 += boy;
        } else {
            let _ = fs::remove_file(y);
        }
    }

    pub fn bosalt(&self) {
        let mut ic = self.ic.lock().unwrap();
        for o in ic.0.keys() {
            let _ = fs::remove_file(self.klasor.join(ad(o)));
        }
        *ic = (HashMap::new(), 0);
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn eskiyi_atar_bozugu_vermez() {
        let k = std::env::temp_dir().join(format!("cuby-hizli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&k);
        let h = HizliAlan::ac(k.clone(), 3000);
        // C'de 1 GB'tan az boş yer varsa alan bilerek kapalıdır.
        if h.sinir() < 3000 {
            return;
        }
        let blok = |i: u8| {
            let v = vec![i; 1000];
            let o: Ozet = blake3::hash(&v).as_bytes()[..16].try_into().unwrap();
            (o, v)
        };
        for i in 0..5 {
            let (o, v) = blok(i);
            h.koy(&o, &v);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(h.dolu(), 3000);
        assert!(h.al(&blok(0).0, 1000).is_none());
        assert_eq!(h.al(&blok(4).0, 1000).unwrap(), blok(4).1);
        fs::write(k.join(ad(&blok(4).0)), vec![9; 1000]).unwrap();
        assert!(h.al(&blok(4).0, 1000).is_none());
        assert_eq!(HizliAlan::ac(k.clone(), 3000).dolu(), h.dolu());
        h.bosalt();
        assert_eq!(h.dolu(), 0);
        let _ = fs::remove_dir_all(&k);
    }
}

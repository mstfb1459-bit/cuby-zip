//! Windows Gezgini ile bağ: `.cuby` simgesi, sağ tık menüsü ve oradan gelen isteklerin açık pencereye verilmesi.
//! Yalnız bu kullanıcının kayıtlarına yazar (HKCU), yönetici izni istemez; Ayarlar'dan kapatılınca iz bırakmaz.

use corseus_ortak::{dil::{self, iki}, win::genis};
use cuby_motor::is;
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, FlashWindowEx, GetForegroundWindow, GetWindowThreadProcessId, FLASHWINFO, FLASHW_TIMERNOFG, FLASHW_TRAY, MB_ICONASTERISK, MB_ICONHAND,
};

const TUR: &str = "Corseus.CubyZip";
const ARSIVLER: [&str; 3] = ["zip", "7z", "rar"];
/// Menü değişince artar ki eski kayıtlar tazelensin.
const SURUM: u32 = 2;

fn kok(a: &str) -> Vec<u16> {
    genis(&format!("Software\\Classes\\{a}"))
}

fn yaz(anahtar: &str, ad: &str, deger: &str) {
    let (v, a) = (genis(deger), genis(ad));
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, kok(anahtar).as_ptr(), if ad.is_empty() { null() } else { a.as_ptr() }, REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32);
    }
}

fn oku(anahtar: &str, ad: &str) -> Option<String> {
    let (mut b, mut n) = ([0u16; 1024], 2048u32);
    let k = unsafe { RegGetValueW(HKEY_CURRENT_USER, kok(anahtar).as_ptr(), genis(ad).as_ptr(), RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr().cast(), &mut n) };
    (k == 0).then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
}

fn sil(anahtar: &str) {
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, kok(anahtar).as_ptr());
    }
}

fn menu_yerleri() -> Vec<String> {
    let mut v = vec!["*\\shell\\CubyZip".to_string(), "Directory\\shell\\CubyZip".into()];
    // Uzantının kendisine bağlı menü, dosyayı başka bir program açacak olsa da durur.
    v.extend(["cuby"].iter().chain(&ARSIVLER).map(|u| format!("SystemFileAssociations\\.{u}\\shell\\CubyZip")));
    v
}

fn kaldir() {
    for y in menu_yerleri() {
        sil(&y);
    }
    if oku(".cuby", "").as_deref() == Some(TUR) {
        sil(".cuby");
    }
    sil(TUR);
}

/// Kayıtları istenen hâle getirir. Zaten öyleyse tek okumayla döner.
pub fn esitle(acik: bool) {
    // Deneme verisiyle çalışırken kullanıcının Windows'una dokunma.
    if std::env::var_os("CORSEUS_VERI").is_some() && std::env::var_os("CORSEUS_KABUK").is_none() {
        return;
    }
    // Kurulu program dururken başka yerdeki bir kopya açılırsa menü kurulu olanda kalır.
    let Some(exe) = kayitli().filter(|y| Path::new(y).is_file()).or_else(ben) else { return };
    esitle_su(acik, &exe);
}

fn esitle_su(acik: bool, exe: &str) {
    let imza = format!("{SURUM}|{}|{exe}", dil::ingilizce());
    let var = oku(TUR, "Imza");
    if if acik { var.as_ref() == Some(&imza) && saglam() } else { var.is_none() } {
        return;
    }
    kaldir();
    if acik {
        kur(exe);
        yaz(TUR, "Imza", &imza);
    }
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null());
    }
}

/// Başka bir program ya da temizlik aracı kayıtların bir kısmını silmişse yeniden yazılır.
fn saglam() -> bool {
    oku(".cuby", "").as_deref() == Some(TUR) && oku(&format!("{TUR}\\DefaultIcon"), "").is_some() && menu_yerleri().iter().all(|y| oku(y, "MUIVerb").is_some())
}

fn ben() -> Option<String> {
    Some(std::env::current_exe().ok()?.display().to_string())
}

/// Menünün şu an çalıştırdığı program.
fn kayitli() -> Option<String> {
    oku(TUR, "Imza")?.splitn(3, '|').nth(2).map(Into::into)
}

/// Kurulum programı çağırır: simge ve menü, program hiç açılmadan hazır olur.
pub fn kurulum(acik: bool) {
    if let Some(b) = ben() {
        esitle_su(acik, &b);
    }
}

/// Program kaldırılırken çağrılır. Menü başka bir kopyanınsa ona dokunmaz.
pub fn kaldirma() {
    let k = kayitli();
    if k.is_none() || k == ben() || k.is_some_and(|y| !Path::new(&y).is_file()) {
        kaldir();
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null());
        }
    }
}

fn kur(exe: &str) {
    let simge = format!("\"{exe}\",0");
    let menu = |yer: &str, satirlar: &[(&str, &str)]| {
        yaz(yer, "MUIVerb", "Cuby Zip");
        yaz(yer, "Icon", &simge);
        yaz(yer, "SubCommands", "");
        for (i, (komut, ad)) in satirlar.iter().enumerate() {
            let s = format!("{yer}\\shell\\{:02}{komut}", i + 1);
            yaz(&s, "MUIVerb", ad);
            // Çok dosya seçilince Windows her biri için bir kez çağırır; pencere onları tek işte toplar.
            yaz(&s, "MultiSelectModel", "Player");
            yaz(&format!("{s}\\command"), "", &format!("\"{exe}\" --{komut} \"%1\""));
        }
    };
    let ac = ("ac", iki("Cuby Zip ile aç", "Open with Cuby Zip"));
    let cikar = [("buraya", iki("Buraya çıkar", "Extract here")), ("klasore", iki("Kendi adındaki klasöre çıkar", "Extract to its own folder")), ("sec", iki("Klasör seçip çıkar", "Extract to a chosen folder"))];

    yaz(TUR, "", iki("Cuby Zip paketi", "Cuby Zip package"));
    yaz(&format!("{TUR}\\DefaultIcon"), "", &simge);
    yaz(&format!("{TUR}\\shell"), "", "open");
    yaz(&format!("{TUR}\\shell\\open"), "MUIVerb", ac.1);
    yaz(&format!("{TUR}\\shell\\open"), "Icon", &simge);
    yaz(&format!("{TUR}\\shell\\open\\command"), "", &format!("\"{exe}\" --ac \"%1\""));
    let mut m = cikar.to_vec();
    m.extend([
        ("dogrula", iki("Paketi doğrula", "Verify the package")),
        ("guncelle", iki("Güncelle", "Update")),
        ("zip", iki("Zip'e çevir", "Convert to zip")),
    ]);
    menu("SystemFileAssociations\\.cuby\\shell\\CubyZip", &m);
    yaz(".cuby", "", TUR);
    yaz(".cuby\\OpenWithProgids", TUR, "");

    let mut m = vec![ac];
    m.extend(cikar);
    for u in ARSIVLER {
        menu(&format!("SystemFileAssociations\\.{u}\\shell\\CubyZip"), &m);
    }
    let m = [("paketle", iki("Paketle", "Pack")), ("paketle-kucuk", iki("En küçük boyda paketle", "Pack as small as possible")), ("zip-yap", iki("Zip yap", "Make a zip"))];
    for y in ["*\\shell\\CubyZip", "Directory\\shell\\CubyZip"] {
        menu(y, &m);
    }
    // Arşivlerin kendi menüsü var; genel dosya menüsü onlarda ikinci kez çıkmasın.
    let u: Vec<String> = ["cuby"].iter().chain(&ARSIVLER).map(|u| format!("System.FileExtension:=.{u}")).collect();
    yaz("*\\shell\\CubyZip", "AppliesTo", &format!("NOT ({})", u.join(" OR ")));
}

// ---- Gezgin'den gelen istek ----

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Istek {
    pub komut: String,
    pub yol: PathBuf,
}

pub fn arsiv_mi(y: &Path) -> bool {
    y.extension().is_some_and(|u| u.eq_ignore_ascii_case("cuby") || ARSIVLER.iter().any(|t| u.eq_ignore_ascii_case(t)))
}

fn kuyruk() -> PathBuf {
    is::klasor().join("istek")
}

/// Komut satırındaki isteği kuyruğa koyar; onu açık olan (ya da birazdan açılacak) pencere yapar.
pub fn gelen() {
    let mut a = std::env::args_os().skip(1);
    let (Some(x), y) = (a.next(), a.next()) else { return };
    let (komut, yol) = match (x.to_str().and_then(|x| x.strip_prefix("--")), y) {
        (Some(k), Some(y)) => (k.to_string(), PathBuf::from(y)),
        (Some(_), None) => return,
        (None, _) if arsiv_mi(Path::new(&x)) => ("ac".into(), PathBuf::from(x)),
        _ => return,
    };
    let Ok(yol) = fs::canonicalize(&yol) else { return };
    let i = Istek { komut, yol: cuby_motor::yaz::sade_yol(&yol).into() };
    let k = kuyruk();
    let z = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |z| z.as_nanos());
    if let (Ok(()), Ok(b)) = (fs::create_dir_all(&k), serde_json::to_vec(&i)) {
        let _ = is::guvenli_yaz(&k.join(format!("{z}-{}.json", std::process::id())), &b);
    }
}

/// Bekleyen istekleri geliş sırasıyla alır. İlk alışta, çökmeden kalmış eski istekler atılır.
pub fn istekler(ilk: bool) -> Vec<Istek> {
    let Ok(d) = fs::read_dir(kuyruk()) else { return Vec::new() };
    let mut v: Vec<PathBuf> = d.flatten().map(|o| o.path()).filter(|y| y.extension().is_some_and(|u| u == "json")).collect();
    v.sort();
    v.into_iter()
        .filter_map(|y| {
            let eski = ilk && fs::metadata(&y).and_then(|m| m.modified()).ok().and_then(|z| z.elapsed().ok()).is_some_and(|z| z.as_secs() > 60);
            let b = fs::read(&y).ok();
            let _ = fs::remove_file(&y);
            b.filter(|_| !eski).and_then(|b| serde_json::from_slice(&b).ok())
        })
        .collect()
}

/// Pencereler arası zil: beklerken işlemci harcamaz.
pub struct Zil(HANDLE);
unsafe impl Send for Zil {}
impl Zil {
    pub fn yeni() -> Zil {
        Zil(unsafe { CreateEventW(null(), 0, 0, genis("Local\\Corseus.CubyZip.istek").as_ptr()) })
    }
    pub fn cal(&self) {
        unsafe {
            SetEvent(self.0);
        }
    }
    pub fn bekle(&self) {
        unsafe {
            // Zil kurulamadıysa boşa dönme.
            if WaitForSingleObject(self.0, INFINITE) != 0 {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
    }
}

/// Açık Cuby Zip penceresi. Sınıf adı da aranır ki aynı adlı Gezgin klasörü sanılmasın.
pub fn pencere() -> isize {
    unsafe { FindWindowW(genis("Window Class").as_ptr(), genis("Cuby Zip").as_ptr()) as isize }
}

/// Pencere arkadayken iş bittiyse kısa bir ses verir, görev çubuğundaki simgeyi yakar.
pub fn haber(iyi: bool) {
    let h = pencere();
    unsafe {
        if h != 0 && GetForegroundWindow() as isize != h {
            MessageBeep(if iyi { MB_ICONASTERISK } else { MB_ICONHAND });
            let f = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: h as _, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 3, dwTimeout: 0 };
            FlashWindowEx(&f);
        }
    }
}

/// İkinci kez açılan program açık pencereyi öne getirir.
pub fn one_cagir() {
    let h = pencere();
    if h != 0 {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h as _, &mut pid);
            AllowSetForegroundWindow(pid);
        }
        corseus_ortak::win::one_getir(h);
    }
}

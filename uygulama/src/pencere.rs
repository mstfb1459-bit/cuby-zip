//! Windows pencereleri: klasör seçme, Gezgin'de gösterme, ekrana sığdırma.

use corseus_ortak::win::genis;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    COINIT_DISABLE_OLE1DDE,
};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// İstenen pencere boyunu ekranın görev çubuğu dışında kalan yerine sığdırır; boyu ve yeri döner.
pub fn sigdir(boy: [f32; 2]) -> ([f32; 2], Option<[f32; 2]>) {
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXFULLSCREEN, SM_CYFULLSCREEN};
    let (g, y, o) = unsafe { (GetSystemMetrics(SM_CXFULLSCREEN), GetSystemMetrics(SM_CYFULLSCREEN), GetDpiForSystem()) };
    if g <= 0 || y <= 0 || o == 0 {
        return (boy, None);
    }
    let o = o as f32 / 96.0;
    let (g, y) = (g as f32 / o, y as f32 / o);
    let boy = [boy[0].min(g - 16.0), boy[1].min(y - 12.0)];
    (boy, Some([((g - boy[0]) / 2.0 - 8.0).max(0.0), ((y - boy[1]) / 2.0 - 6.0).max(0.0)]))
}

/// Klasörün içini Gezgin'de açar.
pub fn klasoru_ac(klasor: &Path) {
    unsafe {
        ShellExecuteW(null_mut(), genis("explore").as_ptr(), genis(&klasor.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
    }
}
/// Dosyayı Windows'ta ona bağlı programla açar.
pub fn dosyayi_ac(yol: &Path) -> bool {
    unsafe { ShellExecuteW(null_mut(), null(), genis(&yol.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL) as isize > 32 }
}
/// Klasörü üst klasöründe seçili olarak Gezgin'de gösterir.
pub fn gezginde_goster(klasor: &Path) {
    let arg = genis(&format!("/select,\"{}\"", klasor.display()));
    unsafe {
        ShellExecuteW(null_mut(), genis("open").as_ptr(), genis("explorer.exe").as_ptr(), arg.as_ptr(), null(), SW_SHOWNORMAL);
    }
}

// ---- Klasör seçme penceresi (Windows'un kendi penceresi) ----

const CLSID_FILE_OPEN_DIALOG: GUID = GUID::from_u128(0xDC1C5A9C_E88A_4DDE_A5A1_60F82A20AEF7);
const IID_IFILE_OPEN_DIALOG: GUID = GUID::from_u128(0xD57C7288_D4AD_4768_BE02_9D969532D960);
const FOS_PICKFOLDERS: u32 = 0x20;
const FOS_ALLOWMULTISELECT: u32 = 0x200;
const FOS_FORCEFILESYSTEM: u32 = 0x40;
const FOS_PATHMUSTEXIST: u32 = 0x800;
const SIGDN_FILESYSPATH: u32 = 0x8005_8000;

/// COM nesnesinin `n`. işlevi.
unsafe fn islev<T: Copy>(nesne: *mut c_void, n: usize) -> T {
    let tablo = *(nesne as *const *const usize);
    std::mem::transmute_copy(&*tablo.add(n))
}

unsafe fn birak(nesne: *mut c_void) {
    if !nesne.is_null() {
        islev::<unsafe extern "system" fn(*mut c_void) -> u32>(nesne, 2)(nesne);
    }
}

/// Windows'un klasör ya da (çoklu) dosya seçme penceresi. Vazgeçilirse boş döner.
/// Pencereyi kilitlememek için arka iş parçacığından çağrılmalı.
pub fn sec(sahip: isize, baslik: &str, klasor: bool) -> Vec<PathBuf> {
    let mut sonuc = Vec::new();
    unsafe {
        let com = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let mut d: *mut c_void = null_mut();
        if CoCreateInstance(&CLSID_FILE_OPEN_DIALOG, null_mut(), CLSCTX_INPROC_SERVER, &IID_IFILE_OPEN_DIALOG, &mut d) >= 0 && !d.is_null() {
            type Al = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
            type Ver = unsafe extern "system" fn(*mut c_void, u32) -> i32;
            type Yazi = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
            type Goster = unsafe extern "system" fn(*mut c_void, isize) -> i32;
            type Sonuclar = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
            let mut s = 0u32;
            islev::<Al>(d, 10)(d, &mut s);
            islev::<Ver>(d, 9)(d, s | if klasor { FOS_PICKFOLDERS } else { FOS_ALLOWMULTISELECT } | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
            let b = genis(baslik);
            islev::<Yazi>(d, 17)(d, b.as_ptr());
            if islev::<Goster>(d, 3)(d, sahip) >= 0 {
                let mut dizi: *mut c_void = null_mut();
                if islev::<Sonuclar>(d, 27)(d, &mut dizi) >= 0 && !dizi.is_null() {
                    let mut n = 0u32;
                    islev::<Al>(dizi, 7)(dizi, &mut n);
                    for i in 0..n {
                        let mut oge: *mut c_void = null_mut();
                        type Oge = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
                        if islev::<Oge>(dizi, 8)(dizi, i, &mut oge) >= 0 && !oge.is_null() {
                            let mut ad: *mut u16 = null_mut();
                            type Ad = unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32;
                            if islev::<Ad>(oge, 5)(oge, SIGDN_FILESYSPATH, &mut ad) >= 0 && !ad.is_null() {
                                let mut u = 0;
                                while *ad.add(u) != 0 {
                                    u += 1;
                                }
                                sonuc.push(PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(ad, u))));
                                CoTaskMemFree(ad.cast());
                            }
                            birak(oge);
                        }
                    }
                    birak(dizi);
                }
            }
            birak(d);
        }
        if com >= 0 {
            CoUninitialize();
        }
    }
    sonuc
}

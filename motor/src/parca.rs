//! Dosyayı içeriğine göre parçalara bölme, türünü bulma ve program kodu süzgeci.

use crate::bicim::Kip;

pub const EN_AZ: usize = 32 << 10;
const ORTA: usize = 128 << 10;
pub const EN_COK: usize = 512 << 10;

const DISLI: [u64; 256] = {
    let mut t = [0u64; 256];
    let mut s = 0x43_55_42_59_5a_49_50u64;
    let mut i = 0;
    while i < 256 {
        s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        t[i] = z ^ (z >> 31);
        i += 1;
    }
    t
};

/// İlk parçanın bittiği yer. Kesim içeriğe bakar; dosyanın başına bir şey eklenince
/// yalnız o parça değişir, gerisi aynı kalır.
pub fn kes(v: &[u8]) -> usize {
    if v.len() <= EN_AZ {
        return v.len();
    }
    let son = v.len().min(EN_COK);
    let orta = son.min(ORTA);
    let mut h = 0u64;
    // Ortalamadan önce zor, sonra kolay kesilir; boylar birbirine yaklaşır.
    for (i, b) in v[..orta].iter().enumerate().skip(EN_AZ - 64) {
        h = (h << 1).wrapping_add(DISLI[*b as usize]);
        if i >= EN_AZ && h >> (64 - 18) == 0 {
            return i;
        }
    }
    for (i, b) in v[..son].iter().enumerate().skip(orta) {
        h = (h << 1).wrapping_add(DISLI[*b as usize]);
        if h >> (64 - 15) == 0 {
            return i;
        }
    }
    son
}

pub const HAM: u8 = 0;
const PROGRAM: u8 = 6;
pub const TUR_SAYISI: usize = 20;

/// Benzer içerikler aynı blokta buluşsun diye tür numarası.
pub fn tur(yol: &str) -> u8 {
    let ad = yol.rsplit('/').next().unwrap_or(yol);
    let Some((_, uz)) = ad.rsplit_once('.') else { return 1 };
    match uz.to_ascii_lowercase().as_str() {
        "md" | "txt" | "log" | "rst" | "srt" | "vtt" | "tex" => 2,
        "rs" | "go" | "c" | "h" | "cpp" | "hpp" | "cc" | "cs" | "java" | "kt" | "swift" | "glsl" | "wgsl" | "hlsl" => 3,
        "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "css" | "scss" | "vue" | "svelte" | "map" => 4,
        "json" | "jsonl" | "toml" | "yml" | "yaml" | "lock" | "ini" | "cfg" => 5,
        "exe" | "dll" | "sys" | "ocx" | "pyd" | "node" => PROGRAM,
        "rlib" | "o" | "obj" | "lib" | "a" | "so" => 7,
        "rmeta" => 8,
        "pdb" | "ilk" => 9,
        "html" | "htm" | "xml" | "svg" | "xhtml" | "csproj" | "vcxproj" => 10,
        "py" | "pyi" | "rb" | "php" | "lua" | "sh" | "ps1" | "bat" | "cmd" | "sql" => 11,
        "pyc" | "class" | "bin" | "dat" => 12,
        "csv" | "tsv" => 13,
        "bmp" | "ico" | "tga" | "dds" | "ppm" | "raw" | "psd" | "tif" | "tiff" => 14,
        "wav" | "aiff" | "pcm" => 15,
        "glb" | "gltf" | "obj3" | "fbx" | "blend" | "stl" | "ply" => 16,
        "db" | "sqlite" | "sqlite3" | "db-wal" => 17,
        "d" | "timestamp" | "tag" => 18,
        _ => 19,
    }
}

/// Video, fotoğraf, zip gibi zaten sıkışık içeriğe boşuna emek verilmez.
pub fn sikisik(v: &[u8], tur: u8) -> bool {
    if matches!(tur, 2..=5 | 10 | 11 | 13 | 18) || v.len() < 2048 {
        return false;
    }
    // Baştan ve ortadan birer örnek.
    let ornek = |b: &[u8]| zstd::bulk::compress(b, 1).is_ok_and(|s| s.len() * 100 > b.len() * 96);
    let n = v.len().min(16 << 10);
    let m = v.len() / 2;
    ornek(&v[..n]) && ornek(&v[m..(m + n).min(v.len())])
}

/// Kullanıcıya gösterilen beş ana tür.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Cesit {
    Yazi,
    Kod,
    Tablo,
    Resim,
    Diger,
}

pub fn cesit(yol: &str) -> Cesit {
    let uz = yol.rsplit('/').next().and_then(|a| a.rsplit_once('.')).map(|u| u.1.to_ascii_lowercase()).unwrap_or_default();
    match uz.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "ico" | "svg" | "tga" | "dds" | "psd" | "tif" | "tiff" | "mp4" | "mkv" | "webm" | "mov" | "avi" => Cesit::Resim,
        "csv" | "tsv" | "xls" | "xlsx" | "ods" | "db" | "sqlite" | "sqlite3" | "json" | "jsonl" => Cesit::Tablo,
        "md" | "txt" | "log" | "rst" | "doc" | "docx" | "odt" | "pdf" | "rtf" | "srt" | "vtt" | "epub" => Cesit::Yazi,
        "exe" | "dll" | "rlib" | "rmeta" | "o" | "obj" | "lib" | "a" | "pdb" | "pyc" | "pyd" | "bin" => Cesit::Diger,
        _ => match tur(yol) {
            3 | 4 | 5 | 10 | 11 | 18 => Cesit::Kod,
            _ => Cesit::Diger,
        },
    }
}

impl Kip {
    pub fn blok_boyu(self) -> usize {
        match self {
            Kip::Hizli => 4 << 20,
            Kip::Dengeli => 8 << 20,
            Kip::EnKucuk => 32 << 20,
        }
    }
    fn seviye(self) -> i32 {
        match self {
            Kip::Hizli => 3,
            Kip::Dengeli => 9,
            Kip::EnKucuk => 19,
        }
    }
    pub fn ad(self) -> &'static str {
        use corseus_ortak::dil::iki;
        match self {
            Kip::Hizli => iki("Hızlı", "Fast"),
            Kip::Dengeli => iki("Dengeli", "Balanced"),
            Kip::EnKucuk => iki("En küçük", "Smallest"),
        }
    }
}

/// Program dosyalarındaki göreli atlama adreslerini mutlak yapar; aynı işleve giden
/// çağrılar aynı baytlara dönüşür ve daha iyi sıkışır. `geri` ile birebir eski hâline döner.
fn suzgec(v: &mut [u8], geri: bool) {
    if v.len() < 5 {
        return;
    }
    let mut i = 0;
    while i < v.len() - 4 {
        if v[i] & 0xFE != 0xE8 {
            i += 1;
            continue;
        }
        let d = u32::from_le_bytes([v[i + 1], v[i + 2], v[i + 3], v[i + 4]]);
        // 25 bitlik işaretli aralık; aralık içinde dönerek toplandığı için tersi kesindir.
        if d.wrapping_add(1 << 24) < 1 << 25 {
            let p = i as u32 + 5;
            let y = if geri { d.wrapping_sub(p) } else { d.wrapping_add(p) };
            let y = (((y & 0x1FF_FFFF) << 7) as i32 >> 7) as u32;
            v[i + 1..i + 5].copy_from_slice(&y.to_le_bytes());
        }
        i += 5;
    }
}

/// Bloğu sıkıştırır; küçülmüyorsa olduğu gibi bırakır. (yöntem, veri)
pub fn sikistir(mut v: Vec<u8>, tur: u8, kip: Kip, dur: &dyn Fn() -> bool) -> Result<(u8, Vec<u8>), String> {
    if tur == HAM {
        return Ok((0, v));
    }
    let suz = tur == PROGRAM;
    if suz {
        suzgec(&mut v, false);
    }
    let lzma = kip == Kip::EnKucuk;
    let c = if lzma {
        lzma_sikistir(&v, dur)?
    } else {
        zstd::bulk::Compressor::new(kip.seviye()).and_then(|mut s| s.compress(&v)).map_err(|e| e.to_string())?
    };
    if c.len() + c.len() / 50 >= v.len() {
        if suz {
            suzgec(&mut v, true);
        }
        return Ok((0, v));
    }
    Ok((1 + suz as u8 + 2 * lzma as u8, c))
}

/// En küçük kipi: daha yavaş yazılır, en az yeri kaplar.
fn lzma_sikistir(v: &[u8], dur: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let is = || {
        let mut o = liblzma::stream::LzmaOptions::new_preset(7)?;
        o.dict_size((v.len() as u32).clamp(1 << 16, 32 << 20));
        let s = liblzma::stream::Stream::new_lzma_encoder(&o)?;
        let mut y = liblzma::write::XzEncoder::new_stream(Vec::with_capacity(v.len() / 3), s);
        // Büyük blok saniyeler sürer; Durdur ortasında da duyulsun.
        for p in v.chunks(256 << 10) {
            if dur() {
                return Err(std::io::Error::other("durdu"));
            }
            y.write_all(p)?;
        }
        y.finish()
    };
    is().map_err(|e: std::io::Error| e.to_string())
}

fn lzma_coz(b: &[u8], ham: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    // Bozuk dosya belleği dolduramasın: hem sözlük hem çıktı sınırlı.
    let s = liblzma::stream::Stream::new_lzma_decoder(100 << 20).ok()?;
    let mut v = Vec::with_capacity(ham);
    liblzma::read::XzDecoder::new_stream(b, s).take(ham as u64 + 1).read_to_end(&mut v).ok()?;
    Some(v)
}

pub fn coz(b: Vec<u8>, yontem: u8, ham: usize) -> Option<Vec<u8>> {
    let mut v = match yontem {
        0 => b,
        1 | 2 => zstd::bulk::decompress(&b, ham).ok()?,
        3 | 4 => lzma_coz(&b, ham)?,
        _ => return None,
    };
    if yontem == 2 || yontem == 4 {
        suzgec(&mut v, true);
    }
    (v.len() == ham).then_some(v)
}

#[cfg(test)]
mod testler {
    use super::*;

    pub fn rastgele(n: usize, mut s: u64) -> Vec<u8> {
        (0..n)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                (s >> 24) as u8
            })
            .collect()
    }

    #[test]
    fn suzgec_geri_doner() {
        for s in 1..60 {
            let mut v = rastgele(20_000 + s as usize, s);
            // Bol bol E8/E9 olsun; uç değerler de denensin.
            for i in (0..v.len() - 5).step_by(11) {
                v[i] = 0xE8 + (i % 2) as u8;
                v[i + 4] = [0, 0xFF, 1, 0xFE][i % 4];
            }
            let a = v.clone();
            suzgec(&mut v, false);
            assert_ne!(a, v);
            suzgec(&mut v, true);
            assert!(a == v);
        }
    }

    #[test]
    fn basa_ekleme_az_parca_degistirir() {
        let v = rastgele(6 << 20, 7);
        let bol = |v: &[u8]| {
            let (mut i, mut c) = (0, std::collections::HashSet::new());
            while i < v.len() {
                let n = kes(&v[i..]);
                assert!(n > 0 && n <= EN_COK);
                c.insert(*blake3::hash(&v[i..i + n]).as_bytes());
                i += n;
            }
            c
        };
        let a = bol(&v);
        let mut w = b"yeni satir\n".to_vec();
        w.extend(&v);
        let b = bol(&w);
        assert!(a.len() > 20 && a.len() < 120, "{}", a.len());
        assert!(b.difference(&a).count() <= 3);
    }

    #[test]
    fn sikistir_coz() {
        for (t, v) in [(6u8, rastgele(100_000, 3)), (3, b"fn main() {}\n".repeat(5000)), (6, vec![0xE8; 70_000]), (0, vec![1; 9]), (19, vec![])] {
            for kip in [Kip::Hizli, Kip::Dengeli, Kip::EnKucuk] {
                let (y, s) = sikistir(v.clone(), t, kip, &|| false).unwrap();
                assert!(coz(s, y, v.len()).unwrap() == v);
            }
        }
    }
}

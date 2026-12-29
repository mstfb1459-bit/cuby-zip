//! Cuby Zip motoru: pencere ile komut satırının ortak kullandığı paketleme, okuma ve kontrol.
pub mod arsiv;
pub mod bicim;
pub mod hizli;
pub mod is;
pub mod oku;
pub mod parca;
pub mod yaz;

pub use bicim::{Dizin, Dosya, Kip, Paket, Sonuc};

#[cfg(test)]
mod testler;

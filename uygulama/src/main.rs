#![windows_subsystem = "windows"]

mod cekirdek;
mod ekran;
mod gorunum;
mod kabuk;
mod logo;
mod pencere;

use corseus_ortak::{eframe, egui, ikif, ton, win};
use cuby_motor::is::AD;

fn main() {
    if std::env::args().nth(1).is_some_and(|k| cekirdek::kurulum_komutu(&k)) {
        return;
    }
    // Gezgin'den gelen istek önce kuyruğa girer; pencere açıksa onu o yapar.
    kabuk::gelen();
    let zil = kabuk::Zil::yeni();
    if !win::tek_kopya(AD) {
        zil.cal();
        kabuk::one_cagir();
        return;
    }
    ton::kur(&win::veri_klasoru(AD), gorunum::TAKIM);
    let (boy, yer) = pencere::sigdir(ekran::BOY.into());
    let mut v = egui::ViewportBuilder::default()
        .with_title("Cuby Zip")
        .with_inner_size(boy)
        .with_min_inner_size(ekran::EN_AZ)
        .with_drag_and_drop(true)
        .with_icon(egui::IconData { rgba: logo::simge(64), width: 64, height: 64 });
    if let Some(y) = yer {
        v = v.with_position(y);
    }
    let r = eframe::run_native(
        AD,
        eframe::NativeOptions { viewport: v, centered: yer.is_none(), multisampling: 4, ..Default::default() },
        Box::new(move |cc| Ok(Box::new(ekran::Ekran::yeni(cc, zil)))),
    );
    if let Err(e) = r {
        win::hata_kutusu("Cuby Zip", &ikif!("Pencere açılamadı. Ekran kartı sürücüsü OpenGL desteklemiyor olabilir.\n\n{e}", "The window could not open. Your graphics driver may not support OpenGL.\n\n{e}"));
    }
}
//! Pencere: solda arşivler, ortada açık paket, sağda ortak kayıt, altta süren iş.

use crate::cekirdek::{calisir, zip_yeri, Acik, Cekirdek, Ne};
use crate::{gorunum::*, kabuk, pencere};
use chrono::{DateTime, Local};
use corseus_ortak::{
    dil::{self, iki},
    eframe,
    egui::{
        self, pos2, vec2, Align, Align2, Color32, CursorIcon, Frame, Id, Key, Layout, Modifiers, Order, Rect, ScrollArea, Sense, Stroke, TextEdit, TextureHandle, Ui, Vec2, WidgetInfo,
        WidgetType,
    },
    ikif,
    tema::{ara, ikon, kalin, simge_yazi, yazi},
    ton, win,
};
use cuby_motor::{
    arsiv::Arsiv,
    is::{self, boy, kat, Durum},
    parca::cesit,
    Kip,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::{channel, Receiver, Sender},
    Arc,
};
use std::time::Instant;

pub const BOY: Vec2 = vec2(1360.0, 820.0);
pub const EN_AZ: Vec2 = vec2(1120.0, 680.0);
const SATIR: f32 = 36.0;

const ARA: &str = "\u{E721}";
const KLASOR: &str = "\u{F12B}";
const DAHA: &str = "\u{E712}";
const DUR: &str = "\u{E71A}";
const CIKAR: &str = "\u{E8DE}";
const GERI: &str = "\u{E7A7}";
const ZIP: &str = "\u{E7B8}";
const TIK: &str = "\u{E73E}";
const SUPURGE: &str = "\u{E75C}";
const HIZ: &str = "\u{E945}";
const AC: &str = "\u{E8A7}";
const KOPYA: &str = "\u{E8C8}";
const ASAGI: &str = "\u{E70D}";
const YUKARI: &str = "\u{E70E}";

/// Windows seçim penceresinden dönen yanıt.
enum Yanit {
    Paketle(Vec<PathBuf>),
    Kaydet(Vec<PathBuf>),
    Cikar(Vec<String>, PathBuf),
    Zip(PathBuf),
    PaketKlasoru(PathBuf),
}

enum Pencerecik {
    Ayarlar,
    Sil(Vec<String>),
    AsilSil,
    YerAc,
    Birak(Vec<PathBuf>),
    Calistir(Arc<Acik>, usize),
}

struct Oge {
    ad: String,
    yol: String,
    boyut: u64,
    pakette: u64,
    /// Klasörse içindeki dosya sayısı.
    sayi: usize,
    dosya: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Sira {
    Ad,
    Boyut,
    Pakette,
}

/// Dosya satırına sağ tıklayınca seçilen iş.
enum DosyaIsi {
    Ac(usize),
    Cikar(Vec<String>),
    Yanina(Vec<String>),
    Hizli(Vec<String>),
    Sil(Vec<String>),
    Isaretle(usize),
}

enum Sol {
    Baslik(String, usize),
    Arsiv(usize),
}

pub struct Ekran {
    c: Arc<Cekirdek>,
    sahip: isize,
    kutu: egui::TextureHandle,
    sol: (Arc<Vec<Arsiv>>, bool, Vec<Sol>),
    soru: String,
    ara_acik: bool,
    acik: Option<Arc<Acik>>,
    klasor: String,
    ogeler: Vec<Oge>,
    sira: (Sira, bool),
    isaretli: HashSet<String>,
    capa: usize,
    /// Önizlenen dosyanın paketteki yolu.
    bakilan: Option<String>,
    /// Aramadan gelindiyse paket açılınca gösterilecek dosya.
    beklenen: Option<String>,
    kaydir: bool,
    resim: Option<(usize, TextureHandle)>,
    ayar_sekme: usize,
    /// Ayarlarda ikinci tıklamayı bekleyen düğme.
    ayar_onay: u8,
    kapaniyor: bool,
    diskler: Vec<char>,
    tara_sonra: bool,
    pencerecik: Option<Pencerecik>,
    yanit: (Sender<Yanit>, Receiver<Yanit>),
    seciliyor: Arc<AtomicBool>,
}

fn saat(z: u64) -> String {
    let t: DateTime<Local> = DateTime::from_timestamp(z as i64, 0).unwrap_or_default().into();
    t.format(if t.date_naive() == Local::now().date_naive() { "%H:%M" } else { "%d.%m %H:%M" }).to_string()
}

fn sayi(n: usize) -> String {
    let s = n.to_string();
    let mut v = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            v.push(if dil::ingilizce() { ',' } else { '.' });
        }
        v.push(c);
    }
    v
}

fn baslik(ui: &mut Ui, m: &str) {
    ui.add(egui::Label::new(egui::RichText::new(m).font(etiket(21.0)).color(murekkep())));
}
fn soluk(ui: &mut Ui, m: &str) {
    ui.add(egui::Label::new(egui::RichText::new(m).font(yazi(14.0)).color(sonuk())).wrap());
}

impl Ekran {
    pub fn yeni(cc: &eframe::CreationContext<'_>, zil: kabuk::Zil) -> Ekran {
        kur(&cc.egui_ctx);
        let sahip = win::tutamac(cc);
        win::baslik(sahip);
        let kutu = cc.egui_ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([68, 68], &crate::logo::simge(68)), Default::default());
        let c = Cekirdek::yeni(cc.egui_ctx.clone(), zil);
        Ekran {
            c,
            sahip,
            kutu,
            sol: (Default::default(), false, Vec::new()),
            soru: String::new(),
            ara_acik: false,
            acik: None,
            klasor: String::new(),
            ogeler: Vec::new(),
            sira: (Sira::Ad, false),
            isaretli: HashSet::new(),
            capa: 0,
            bakilan: None,
            beklenen: None,
            kaydir: false,
            resim: None,
            ayar_sekme: 0,
            ayar_onay: 0,
            kapaniyor: false,
            diskler: crate::cekirdek::diskler(),
            tara_sonra: false,
            pencerecik: None,
            yanit: channel(),
            seciliyor: Default::default(),
        }
    }

    /// Windows'un seçim penceresini arka kolda açar; ekran donmaz.
    fn sor(&self, ctx: &egui::Context, f: impl FnOnce(isize) -> Option<Yanit> + Send + 'static) {
        if self.seciliyor.swap(true, Relaxed) {
            return;
        }
        let (s, v, h, ctx) = (self.seciliyor.clone(), self.yanit.0.clone(), self.sahip, ctx.clone());
        std::thread::spawn(move || {
            if let Some(y) = f(h) {
                let _ = v.send(y);
            }
            s.store(false, Relaxed);
            ctx.request_repaint();
        });
    }
    fn klasor_sor(&self, ctx: &egui::Context, baslik: &'static str, f: impl FnOnce(Vec<PathBuf>) -> Yanit + Send + 'static) {
        self.sor(ctx, move |h| Some(pencere::sec(h, baslik, true)).filter(|v| !v.is_empty()).map(f));
    }

    fn diz(&mut self) {
        self.ogeler.clear();
        let Some(a) = &self.acik else { return };
        let on = if self.klasor.is_empty() { String::new() } else { format!("{}/", self.klasor) };
        let mut k: HashMap<&str, Oge> = HashMap::new();
        let mut klasor = |ad, b, p, n| {
            let o = k.entry(ad).or_insert_with(|| Oge { ad: ad.into(), yol: format!("{on}{ad}"), boyut: 0, pakette: 0, sayi: 0, dosya: None });
            o.boyut += b;
            o.pakette += p;
            o.sayi += n;
        };
        for y in &a.dizin.klasorler {
            if let Some(y) = y.strip_prefix(&on).filter(|y| !y.is_empty()) {
                klasor(y.split('/').next().unwrap_or(y), 0, 0, 0);
            }
        }
        for (i, d) in a.dizin.dosyalar.iter().enumerate() {
            let Some(y) = d.yol.strip_prefix(&on) else { continue };
            let p = a.pakette.get(i).copied().unwrap_or(0);
            match y.split_once('/') {
                Some((ad, _)) => klasor(ad, d.boyut, p, 1),
                None => self.ogeler.push(Oge { ad: y.into(), yol: d.yol.clone(), boyut: d.boyut, pakette: p, sayi: 0, dosya: Some(i) }),
            }
        }
        self.ogeler.extend(k.into_values());
        self.sirala();
    }

    fn sirala(&mut self) {
        let (s, ters) = self.sira;
        self.ogeler.sort_by_cached_key(|o| {
            let b = match s {
                Sira::Ad => 0,
                Sira::Boyut => u64::MAX - o.boyut,
                Sira::Pakette => u64::MAX - o.pakette,
            };
            (o.dosya.is_some(), b, o.ad.to_lowercase())
        });
        if ters {
            let k = self.ogeler.iter().filter(|o| o.dosya.is_none()).count();
            self.ogeler[..k].reverse();
            self.ogeler[k..].reverse();
        }
    }

    fn klasore(&mut self, k: String) {
        self.klasor = k;
        self.capa = 0;
        self.diz();
    }

    fn bak(&mut self, i: usize) {
        let Some(a) = &self.acik else { return };
        self.bakilan = Some(a.dizin.dosyalar[i].yol.clone());
        self.resim = None;
        self.c.onizle(a, i);
    }

    /// Dosyanın durduğu klasöre gidip onu gösterir.
    fn goster(&mut self, yol: &str) {
        self.klasore(yol.rsplit_once('/').map_or(String::new(), |k| k.0.into()));
        self.kaydir = true;
        if let Some(i) = self.ogeler.iter().find(|o| o.yol == yol).and_then(|o| o.dosya) {
            self.bak(i);
        }
    }

    /// Çekirdekteki açık paket değiştiyse listeyi yeniler; aynı paketse yer ve seçim korunur.
    fn esitle(&mut self, yeni: Option<Arc<Acik>>) {
        let ayni = match (&self.acik, &yeni) {
            (None, None) => return,
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => return,
            (Some(a), Some(b)) => a.yol == b.yol,
            _ => false,
        };
        self.acik = yeni;
        if !ayni {
            self.klasor.clear();
            self.isaretli.clear();
            self.bakilan = None;
            self.resim = None;
        }
        self.diz();
        // İçinde durulan klasör silindiyse üstüne çık.
        while self.ogeler.is_empty() && !self.klasor.is_empty() {
            self.klasor = self.klasor.rsplit_once('/').map_or(String::new(), |k| k.0.into());
            self.diz();
        }
        if let Some(a) = self.acik.clone() {
            let var = |y: &str| a.dizin.dosyalar.iter().any(|d| cuby_motor::bicim::altinda(&d.yol, y)) || a.dizin.klasorler.iter().any(|k| k == y);
            self.isaretli.retain(|y| var(y));
            if let Some(y) = self.beklenen.take().or_else(|| self.bakilan.take()) {
                match a.dizin.dosyalar.iter().position(|d| d.yol == y) {
                    Some(_) if !ayni => self.goster(&y),
                    Some(i) => self.bak(i),
                    None => {}
                }
            }
        }
    }

    /// Düğmelerin çalışacağı seçim: işaretliler, yoksa bakılan dosya.
    fn secim(&self) -> Vec<String> {
        if self.isaretli.is_empty() {
            self.bakilan.iter().cloned().collect()
        } else {
            let mut v: Vec<_> = self.isaretli.iter().cloned().collect();
            v.sort();
            v
        }
    }

    fn birakilan(&mut self, v: Vec<PathBuf>, kip: Kip) {
        if v.is_empty() {
            return;
        }
        if v.len() == 1 && v[0].is_file() && kabuk::arsiv_mi(&v[0]) && !self.acik.as_ref().is_some_and(|a| a.cuby) {
            return self.c.ac(&cuby_motor::yaz::sade_yol(&v[0]));
        }
        if self.acik.as_ref().is_some_and(|a| a.cuby) {
            self.pencerecik = Some(Pencerecik::Birak(v));
        } else {
            self.c.paketle(v, kip);
        }
    }

    // ---- Üst çubuk ve arama ----

    fn ust(&mut self, ui: &mut Ui, k: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(k, 0.0, ust_cubuk());
        let y = k.center().y;
        p.image(self.kutu.id(), Rect::from_center_size(pos2(k.left() + 32.0, y), vec2(34.0, 34.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        p.text(pos2(k.left() + 58.0, y), Align2::LEFT_CENTER, "Cuby Zip", etiket(21.0), ton::renk(0xF4F7F8));
        let en = (k.width() - 520.0).min(760.0);
        let q = Rect::from_center_size(pos2(k.center().x, y), vec2(en, 38.0));
        let id = Id::new("arama");
        let odakli = ui.memory(|m| m.has_focus(id));
        p.rect(q, 8.0, ust_kutu(), Stroke::new(if odakli { 2.0_f32 } else { 0.0 }, ana()));
        p.text(pos2(q.left() + 21.0, y), Align2::CENTER_CENTER, ARA, simge_yazi(15.0), ust_yazi());
        let ic = Rect::from_min_max(pos2(q.left() + 40.0, q.top()), pos2(q.right() - 38.0, q.bottom()));
        let r = alan(ui, "ara", ic, |ui| {
            ui.visuals_mut().text_cursor.stroke.color = ana();
            ui.add_sized(
                ic.size(),
                TextEdit::singleline(&mut self.soru)
                    .id(id)
                    .frame(false)
                    .font(yazi(15.0))
                    .text_color(ton::renk(0xF4F7F8))
                    .vertical_align(Align::Center)
                    .hint_text(egui::RichText::new(iki("Bütün arşivlerin içinde ara", "Search inside every archive")).color(ust_yazi())),
            )
        });
        if r.changed() {
            self.c.ara(&self.soru);
            self.ara_acik = true;
        }
        if r.gained_focus() {
            self.ara_acik = true;
        }
        if !self.soru.is_empty() {
            let t = alan(ui, "ara-sil", Rect::from_center_size(pos2(q.right() - 20.0, y), vec2(28.0, 28.0)), |ui| {
                ikon_dugme(ui, ikon::KAPAT, iki("Aramayı temizle", "Clear search"), 28.0, ust_yazi())
            });
            if t.clicked() {
                self.soru.clear();
                self.c.ara("");
                self.ara_acik = false;
            }
        }
        let a = alan(ui, "ayar", Rect::from_center_size(pos2(k.right() - 34.0, y), vec2(36.0, 36.0)), |ui| {
            ikon_dugme(ui, ikon::AYAR, iki("Ayarlar", "Settings"), 36.0, ust_yazi())
        });
        if a.clicked() {
            self.pencerecik = Some(Pencerecik::Ayarlar);
        }
        if self.ara_acik && !self.soru.trim().is_empty() {
            self.arama_sonucu(ui.ctx(), q);
        }
    }

    fn arama_sonucu(&mut self, ctx: &egui::Context, q: Rect) {
        let s = self.c.ic().sonuclar.clone();
        let mut sec = None;
        let r = egui::Area::new(Id::new("sonuclar")).order(Order::Foreground).fixed_pos(q.left_bottom() + vec2(0.0, 6.0)).show(ctx, |ui| {
            Frame::none()
                .fill(kart())
                .rounding(10.0)
                .stroke(Stroke::new(2.0_f32, ana()))
                .shadow(egui::Shadow { offset: vec2(0.0, 8.0), blur: 24.0, spread: 0.0, color: Color32::from_black_alpha(70) })
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_width(q.width() - 16.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let Some(s) = &s else {
                        return soluk(ui, iki("Aranıyor", "Searching"));
                    };
                    let ms = if s.ms < 0.1 { "0.1".into() } else if s.ms < 10.0 { format!("{:.1}", s.ms) } else { format!("{:.0}", s.ms) };
                    let ms = if dil::ingilizce() { ms } else { ms.replace('.', ",") };
                    let n = s.bulunan.len();
                    soluk(ui, &if n == 0 {
                        ikif!("\"{}\" hiçbir arşivde yok.", "\"{}\" is not in any archive.", s.soru.trim())
                    } else if n >= 200 {
                        ikif!("İlk {n} sonuç, {ms} ms", "First {n} results, {ms} ms")
                    } else {
                        ikif!("{n} sonuç, {ms} ms", "{n} results, {ms} ms")
                    });
                    ui.add_space(4.0);
                    ScrollArea::vertical().max_height(400.0).min_scrolled_height((n as f32 * 44.0).min(400.0)).auto_shrink([false, true]).show_rows(ui, 44.0, n, |ui, ar| {
                        for b in &s.bulunan[ar] {
                            let a = &s.arsivler[b.arsiv];
                            let (k, r) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                            let (ad, alt) = if b.ic.is_empty() {
                                (a.ad().to_string(), a.yol.clone())
                            } else {
                                (b.ic.rsplit('/').next().unwrap_or(&b.ic).to_string(), format!("{}  ›  {}", a.ad(), b.ic))
                            };
                            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("{ad}, {}", a.ad())));
                            let p = ui.painter();
                            p.rect_filled(k, 6.0, secili().gamma_multiply(sicak(ui, &r)));
                            let c = if b.ic.is_empty() { ana() } else { cesit_rengi(cesit_no(cesit(&b.ic))) };
                            p.rect_filled(Rect::from_center_size(pos2(k.left() + 16.0, k.center().y), vec2(12.0, 12.0)), 3.0, c);
                            ad_satiri(p, pos2(k.left() + 32.0, k.top() + 14.0), &ad, kalin(14.0), murekkep(), k.width() - 130.0);
                            satir(p, pos2(k.left() + 32.0, k.top() + 32.0), &alt, yazi(12.5), sonuk(), k.width() - 130.0);
                            p.text(pos2(k.right() - 10.0, k.center().y), Align2::RIGHT_CENTER, boy(b.boyut), etiket(13.0), sonuk());
                            if r.clicked() {
                                sec = Some((a.yol.clone(), b.ic.clone()));
                            }
                        }
                    });
                });
        });
        let disari = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.response.rect.contains(p) && !q.contains(p)));
        if disari || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.ara_acik = false;
        }
        if let Some((yol, ic)) = sec {
            self.ara_acik = false;
            if self.acik.as_ref().is_some_and(|a| a.yol == yol) {
                if !ic.is_empty() {
                    self.goster(&ic);
                }
            } else {
                self.beklenen = (!ic.is_empty()).then_some(ic);
                self.c.ac(&yol);
            }
        }
    }

    // ---- Sol: arşivler ve hızlı alan ----

    fn solu_diz(&mut self, v: Arc<Vec<Arsiv>>) {
        if Arc::ptr_eq(&v, &self.sol.0) && self.sol.1 == dil::ingilizce() {
            return;
        }
        let mut l = Vec::new();
        let harf = |a: &Arsiv| a.yol.chars().next().unwrap_or('?').to_ascii_uppercase();
        let mut ekle = |ad: String, f: &dyn Fn(&Arsiv) -> bool| {
            let mut i: Vec<usize> = (0..v.len()).filter(|i| f(&v[*i])).collect();
            if !i.is_empty() {
                // Paketler: en son değişen üstte. Diğer arşivler: en büyük üstte.
                i.sort_by_key(|i| std::cmp::Reverse(if v[*i].cuby() { v[*i].degisme as i128 } else { v[*i].boyut as i128 }));
                l.push(Sol::Baslik(ad, i.len()));
                l.extend(i.into_iter().map(Sol::Arsiv));
            }
        };
        ekle(iki("Paketlerin", "Your packages").into(), &|a| a.cuby());
        let mut h: Vec<char> = v.iter().map(harf).collect();
        h.sort_unstable();
        h.dedup();
        // C en sonda durur; paketlerin ve büyük arşivlerin yeri öteki diskler.
        h.sort_by_key(|h| *h == 'C');
        for h in h {
            ekle(ikif!("{h} diski", "Drive {h}"), &|a| !a.cuby() && harf(a) == h);
        }
        self.sol = (v, dil::ingilizce(), l);
    }

    fn sol(&mut self, ui: &mut Ui, k: Rect, mesgul: bool) {
        let p = ui.painter().clone();
        p.rect_filled(k, 0.0, yan());
        p.vline(k.right(), k.y_range(), Stroke::new(1.0_f32, cizgi()));
        p.text(pos2(k.left() + 18.0, k.top() + 26.0), Align2::LEFT_CENTER, iki("Arşivler", "Archives"), etiket(17.0), murekkep());
        let yenile = alan(ui, "yenile", Rect::from_min_size(pos2(k.right() - 44.0, k.top() + 10.0), vec2(32.0, 32.0)), |ui| {
            ui.add_enabled_ui(!mesgul, |ui| ikon_dugme(ui, ikon::SIFIRLA, iki("Diskleri yeniden tara", "Scan drives again"), 32.0, sonuk())).inner
        });
        if yenile.clicked() {
            self.c.tara();
        }
        let hizli = Rect::from_min_max(pos2(k.left() + 12.0, k.bottom() - 98.0), pos2(k.right() - 12.0, k.bottom() - 12.0));
        let liste = Rect::from_min_max(pos2(k.left() + 8.0, k.top() + 46.0), pos2(k.right() - 4.0, hizli.top() - 8.0));
        let acik = self.acik.as_ref().map(|a| a.yol.clone());
        let (mut ac, mut menu) = (None, None);
        alan(ui, "arsivler", liste, |ui| {
            if self.sol.2.is_empty() {
                soluk(ui, if mesgul { iki("Arşivler aranıyor", "Looking for archives") } else { iki("Burada zip, 7z, rar ve kendi paketlerin görünür.", "Your zip, 7z, rar files and packages appear here.") });
                return;
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().auto_shrink([false; 2]).show_rows(ui, SATIR, self.sol.2.len(), |ui, ar| {
                for s in &self.sol.2[ar] {
                    let en = ui.available_width() - 6.0;
                    match s {
                        Sol::Baslik(ad, n) => {
                            let (k, _) = ui.allocate_exact_size(vec2(en, SATIR), Sense::hover());
                            let p = ui.painter();
                            p.text(pos2(k.left() + 10.0, k.bottom() - 12.0), Align2::LEFT_CENTER, ad, kalin(12.5), sonuk());
                            p.text(pos2(k.right() - 8.0, k.bottom() - 12.0), Align2::RIGHT_CENTER, sayi(*n), etiket(12.5), sonuk());
                        }
                        Sol::Arsiv(i) => {
                            let a = &self.sol.0[*i];
                            let (k, r) = ui.allocate_exact_size(vec2(en, SATIR), Sense::click());
                            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, a.ad()));
                            let sec = acik.as_ref() == Some(&a.yol);
                            let h = sicak(ui, &r).max(r.context_menu_opened() as u8 as f32);
                            let p = ui.painter();
                            p.rect_filled(k.shrink2(vec2(0.0, 1.0)), 6.0, if sec { secili() } else { yatak().gamma_multiply(h) });
                            if sec {
                                p.rect_filled(Rect::from_min_size(k.left_top() + vec2(0.0, 8.0), vec2(3.0, k.height() - 16.0)), 2.0, ana());
                            }
                            let c = if a.sorun.is_some() { sonuk() } else { murekkep() };
                            let b = p.text(pos2(k.right() - 8.0, k.center().y), Align2::RIGHT_CENTER, boy(a.boyut), etiket(12.5), sonuk());
                            let ad = if a.cuby() { a.ad().trim_end_matches(".cuby") } else { a.ad() };
                            ad_satiri(p, pos2(k.left() + 10.0, k.center().y), ad, if a.cuby() { kalin(14.0) } else { yazi(14.0) }, c, b.left() - k.left() - 20.0);
                            let r = ipucu(r, a.sorun.as_ref().map_or(a.yol.clone(), |s| format!("{}\n{s}", a.yol)));
                            if r.clicked() {
                                ac = Some(a.yol.clone());
                            }
                            r.context_menu(|ui| {
                                menu_eni(ui);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let (m, s) = (murekkep(), sonuk());
                                let mut sat = |ui: &mut Ui, sim: &str, ad: &str, is: &'static str, acik: bool| {
                                    ui.add_enabled_ui(acik, |ui| {
                                        if menu_satiri(ui, sim, ad, if acik { m } else { s }).clicked() {
                                            menu = Some((is, a.yol.clone()));
                                            ui.close_menu();
                                        }
                                    });
                                };
                                sat(ui, AC, iki("Aç", "Open"), "ac", true);
                                ui.separator();
                                sat(ui, CIKAR, iki("Buraya çıkar", "Extract here"), "buraya", !mesgul);
                                sat(ui, CIKAR, iki("Kendi klasörüne çıkar", "Extract to its own folder"), "klasore", !mesgul);
                                sat(ui, CIKAR, iki("Klasör seçip çıkar", "Extract to a chosen folder"), "sec", !mesgul);
                                ui.separator();
                                if a.cuby() {
                                    sat(ui, ikon::SIFIRLA, iki("Güncelle", "Update"), "guncelle", !mesgul);
                                    sat(ui, TIK, iki("Doğrula", "Verify"), "dogrula", !mesgul);
                                    sat(ui, ZIP, iki("Zip'e çevir", "Convert to zip"), "zip", !mesgul);
                                    ui.separator();
                                }
                                sat(ui, KLASOR, iki("Gezgin'de göster", "Show in Explorer"), "goster", true);
                                sat(ui, KOPYA, iki("Yolunu kopyala", "Copy path"), "kopya", true);
                            });
                        }
                    }
                }
            });
        });
        if let Some(y) = ac.filter(|y| acik.as_ref() != Some(y)) {
            self.c.ac(&y);
        }
        match menu {
            Some(("goster", y)) => pencere::gezginde_goster(Path::new(&y)),
            Some(("kopya", y)) => ui.ctx().copy_text(y),
            Some((is, y)) => self.c.istek(is, vec![y.into()], false),
            None => {}
        }

        p.rect(hizli, 10.0, kart(), Stroke::new(1.0_f32, cizgi()));
        let (dolu, sinir) = {
            let ic = self.c.ic();
            (ic.hizli_dolu, ic.hizli_sinir)
        };
        let x = hizli.left() + 14.0;
        p.text(pos2(x, hizli.top() + 20.0), Align2::LEFT_CENTER, iki("C hızlı alan", "C fast area"), kalin(14.0), murekkep());
        let c = Rect::from_min_size(pos2(x, hizli.top() + 40.0), vec2(hizli.width() - 28.0, 8.0));
        p.rect_filled(c, 4.0, yatak());
        let o = ui.ctx().animate_value_with_time(Id::new("hizli"), dolu as f32 / sinir.max(1) as f32, 0.3).clamp(0.0, 1.0);
        if dolu > 0 {
            p.rect_filled(Rect::from_min_size(c.min, vec2((c.width() * o).max(4.0), 8.0)), 4.0, ana());
        }
        p.text(pos2(x, hizli.top() + 66.0), Align2::LEFT_CENTER, ikif!("{} / {} dolu", "{} of {} used", boy(dolu), boy(sinir)), etiket(13.0), sonuk());
        let r = ui.interact(Rect::from_min_max(hizli.min, pos2(hizli.right(), hizli.top() + 36.0)), Id::new("hizli-bilgi"), Sense::hover());
        ipucu(r, iki("Sık okuduğun parçalar sıkıştırılmış hâlde C diskinde durur, D'yi beklemeden açılır.", "Parts you read often are kept compressed on C, so they open without waiting for D."));
        if dolu > 0 {
            let r = alan(ui, "bosalt", Rect::from_min_size(pos2(hizli.right() - 40.0, hizli.top() + 52.0), vec2(28.0, 28.0)), |ui| {
                ui.add_enabled_ui(!mesgul, |ui| ikon_dugme(ui, ikon::SIL, iki("Hızlı alanı boşalt", "Empty the fast area"), 28.0, sonuk())).inner
            });
            if r.clicked() {
                self.c.hizli_bosalt();
            }
        }
    }

    // ---- Orta: açık paket ----

    fn orta(&mut self, ui: &mut Ui, k: Rect, mesgul: bool) {
        let Some(a) = self.acik.clone() else {
            return self.bos(ui, k, mesgul);
        };
        let k = Rect::from_min_max(k.min + vec2(24.0, 16.0), k.max - vec2(24.0, 14.0));
        let p = ui.painter().clone();
        let dogru = Cekirdek::dogrulandi(&self.c.ic(), &a);
        let ad = Path::new(&a.yol).file_stem().map_or(a.yol.clone(), |a| a.to_string_lossy().into_owned());

        // Ad, sağında boyut ve kat.
        let g = kat(a.asil, a.boyut);
        let buyuk = a.asil > a.boyut;
        let sag = if buyuk {
            let r = p.text(pos2(k.right(), k.top() + 18.0), Align2::RIGHT_CENTER, if a.asil * 20 < a.boyut * 21 { iki("Zaten sıkışık", "Already compact").into() } else { ikif!("{g} küçüldü", "{g} smaller") }, etiket(27.0), murekkep());
            r.left()
        } else {
            k.right()
        };
        ad_satiri(&p, pos2(k.left(), k.top() + 18.0), &ad, etiket(27.0), murekkep(), sag - k.left() - 20.0);
        let mut alt = ikif!("{}  ·  {} dosya", "{}  ·  {} files", a.yol, sayi(a.dizin.dosyalar.len()));
        if a.cuby {
            alt += &format!("  ·  {}", a.dizin.kip.ad());
        }
        let y = k.top() + 48.0;
        let mut sagx = k.right();
        if dogru {
            let r = p.text(pos2(sagx, y), Align2::RIGHT_CENTER, iki("Doğrulandı", "Verified"), kalin(13.5), yesil());
            let r = p.text(pos2(r.left() - 5.0, y), Align2::RIGHT_CENTER, TIK, simge_yazi(12.0), yesil());
            sagx = r.left() - 14.0;
        } else if a.dizin.yarim {
            let r = p.text(pos2(sagx, y), Align2::RIGHT_CENTER, iki("Yarım kaldı, Güncelle tamamlar", "Unfinished, Update completes it"), kalin(13.5), kirmizi_yazi());
            sagx = r.left() - 14.0;
        }
        satir(&p, pos2(k.left(), y), &alt, yazi(13.5), sonuk(), sagx - k.left() - 10.0);

        let d = Rect::from_min_size(pos2(k.left(), k.top() + 66.0), vec2(k.width(), 38.0));
        self.dugmeler(ui, d, &a, mesgul);

        // Önce / Şimdi çubukları.
        let ust = d.bottom() + 16.0;
        let sol = k.left() + 58.0;
        let en = k.right() - 86.0 - sol;
        let m = a.asil.max(a.boyut).max(1) as f32;
        let id = Id::new(("cubuk", &a.yol));
        for (i, (ad, toplam)) in [(iki("Önce", "Before"), a.asil), (iki("Şimdi", "Now"), a.boyut)].into_iter().enumerate() {
            let y0 = ust + i as f32 * 34.0;
            let c = Rect::from_min_size(pos2(sol, y0), vec2(en, 26.0));
            p.text(pos2(k.left(), c.center().y), Align2::LEFT_CENTER, ad, kalin(14.0), murekkep());
            p.rect_filled(c, 5.0, yatak());
            let pay = |t: &(u64, u64)| if i == 0 { t.0 } else { t.1 };
            let ic: u64 = a.turler.iter().map(pay).sum();
            // Şimdi çubuğu paketin gerçek boyu kadardır; türler onu paylaşır.
            let tam = ui.ctx().animate_value_with_time(id.with(i), toplam as f32 / m, 0.35) * en;
            let tam = if toplam > 0 { tam.max(3.0) } else { 0.0 };
            if ic == 0 {
                p.rect_filled(Rect::from_min_size(c.min, vec2(tam, 26.0)), 5.0, ana());
            } else {
                let mut x = sol;
                for (j, t) in a.turler.iter().enumerate() {
                    let w = tam * pay(t) as f32 / ic as f32;
                    if w > 0.0 {
                        p.with_clip_rect(Rect::from_min_size(pos2(x, y0), vec2(w, 26.0))).rect_filled(Rect::from_min_size(c.min, vec2(tam, 26.0)), 5.0, cesit_rengi(j));
                    }
                    x += w;
                }
            }
            p.text(pos2(k.right(), c.center().y), Align2::RIGHT_CENTER, boy(toplam), etiket(16.0), murekkep());
        }
        let y = ust + 80.0;
        let mut x = sol;
        for (j, t) in a.turler.iter().enumerate().filter(|t| t.1 .0 > 0) {
            p.rect_filled(Rect::from_center_size(pos2(x + 5.0, y), vec2(10.0, 10.0)), 2.0, cesit_rengi(j));
            x = satir(&p, pos2(x + 15.0, y), &format!("{} {}", cesit_adi(j), boy(t.0)), yazi(13.0), sonuk(), 200.0) + 18.0;
        }

        let mut ust = y + 18.0;
        let degisen: Vec<_> = self.c.ic().degisen.iter().filter(|d| d.paket == a.yol).cloned().collect();
        if let Some(d) = degisen.first() {
            let b = Rect::from_min_size(pos2(k.left(), ust), vec2(k.width(), 44.0));
            p.rect(b, 8.0, secili(), Stroke::new(1.0_f32, ana()));
            let ad = d.ic.rsplit('/').next().unwrap_or(&d.ic);
            let m = if degisen.len() == 1 {
                ikif!("{ad} değişti. Paketteki hâli eski.", "{ad} changed. The package has the old version.")
            } else {
                ikif!("{ad} ve {} dosya daha değişti.", "{ad} and {} more files changed.", degisen.len() - 1)
            };
            satir(&p, pos2(b.left() + 14.0, b.center().y), &m, kalin(14.0), ton::okunur(murekkep(), secili(), 4.5), b.width() - 210.0);
            let r = alan(ui, "geri-yaz", Rect::from_min_max(pos2(b.right() - 190.0, b.top() + 6.0), b.max - vec2(8.0, 6.0)), |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add_enabled_ui(!mesgul, |ui| dugme(ui, ikon::KAYDET, iki("Pakete geri yaz", "Write back"), Tur::Ana, 32.0)).inner).inner
            });
            if r.clicked() {
                self.c.geri_yaz();
            }
            ust = b.bottom() + 10.0;
        }

        let kart_ust = k.bottom() - 58.0;
        let on_en = (k.width() * 0.36).clamp(240.0, 372.0);
        let l = Rect::from_min_max(pos2(k.left(), ust), pos2(k.right() - on_en - 14.0, kart_ust - 12.0));
        let o = Rect::from_min_max(pos2(k.right() - on_en, ust), pos2(k.right(), kart_ust - 12.0));
        self.liste(ui, l, &a);
        self.onizleme(ui, o, &a);
        self.paket_cubugu(ui, Rect::from_min_max(pos2(k.left(), kart_ust), k.max), mesgul);
    }

    fn dugmeler(&mut self, ui: &mut Ui, k: Rect, a: &Arc<Acik>, mesgul: bool) {
        let sec = self.secim();
        let ctx = ui.ctx().clone();
        alan(ui, "dugmeler", k, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add_enabled_ui(!mesgul, |ui| {
                    if a.cuby {
                        let r = dugme(ui, ikon::KAYDET, iki("Kaydet", "Save"), Tur::Ana, 36.0);
                        let kid = Id::new("kaydet-menu");
                        if r.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(kid));
                        }
                        egui::popup::popup_below_widget(ui, kid, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                            ui.set_min_width(230.0);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            if menu_satiri(ui, ikon::EKLE, iki("Dosya seç", "Choose files"), murekkep()).clicked() {
                                self.sor(&ctx, |h| Some(pencere::sec(h, iki("Pakete kaydedilecek dosyalar", "Files to save into the package"), false)).filter(|v| !v.is_empty()).map(Yanit::Kaydet));
                            }
                            if menu_satiri(ui, KLASOR, iki("Klasör seç", "Choose a folder"), murekkep()).clicked() {
                                self.klasor_sor(&ctx, iki("Pakete kaydedilecek klasör", "Folder to save into the package"), Yanit::Kaydet);
                            }
                        });
                        if ipucu(dugme(ui, ikon::SIFIRLA, iki("Güncelle", "Update"), Tur::Sade, 36.0), iki("Asıl klasörde değişen ve yeni gelen dosyaları pakete alır.", "Brings new and changed files from the original folder.")).clicked() {
                            self.c.guncelle();
                        }
                        ui.add_enabled_ui(!sec.is_empty(), |ui| {
                            let m = if sec.len() > 1 { ikif!("Sil ({})", "Delete ({})", sec.len()) } else { iki("Sil", "Delete").into() };
                            if dugme(ui, ikon::SIL, &m, Tur::Sade, 36.0).clicked() {
                                self.pencerecik = Some(Pencerecik::Sil(sec.clone()));
                            }
                        });
                    }
                    // Zip ve 7z'de yalnız işaretlenenler seçim sayılır; bakılan dosya sayılmaz.
                    let hepsi = sec.is_empty() || (!a.cuby && self.isaretli.is_empty());
                    let m = if hepsi { iki("Hepsini çıkar", "Extract all").into() } else { ikif!("Seçileni çıkar ({})", "Extract selected ({})", sec.len()) };
                    if dugme(ui, CIKAR, &m, if a.cuby { Tur::Sade } else { Tur::Ana }, 36.0).clicked() {
                        let y = if hepsi { Vec::new() } else { sec.clone() };
                        self.klasor_sor(&ctx, iki("Nereye çıkarayım?", "Where should the files go?"), move |mut v| Yanit::Cikar(y, v.remove(0)));
                    }
                    if !a.cuby {
                        if dugme(ui, KLASOR, iki("Gezgin'de göster", "Show in Explorer"), Tur::Sade, 36.0).clicked() {
                            pencere::gezginde_goster(Path::new(&a.yol));
                        }
                        return;
                    }
                    let r = dugme(ui, DAHA, iki("Diğer", "More"), Tur::Sade, 36.0);
                    let mid = Id::new("diger-menu");
                    if r.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(mid));
                    }
                    egui::popup::popup_below_widget(ui, mid, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                        ui.set_min_width(290.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add_enabled_ui(a.geri_var, |ui| {
                            if menu_satiri(ui, GERI, iki("Son değişikliği geri al", "Undo the last change"), if a.geri_var { murekkep() } else { sonuk() }).clicked() {
                                self.c.geri_al();
                            }
                        });
                        if menu_satiri(ui, TIK, iki("Paketi doğrula", "Verify the package"), murekkep()).clicked() {
                            self.c.dogrula();
                        }
                        if menu_satiri(ui, ZIP, iki("Zip'e çevir", "Convert to zip"), murekkep()).clicked() {
                            let ad = Path::new(&a.yol).file_stem().map_or(String::new(), |a| a.to_string_lossy().into_owned());
                            self.sor(&ctx, move |h| zip_yeri(h, &ad).map(Yanit::Zip));
                        }
                        let m = if sec.is_empty() { iki("Paketi C hızlı alana al", "Put the package in the C fast area") } else { iki("Seçileni C hızlı alana al", "Put the selection in the C fast area") };
                        if menu_satiri(ui, HIZ, m, murekkep()).clicked() {
                            self.c.hizliya_al(sec.clone());
                        }
                        if menu_satiri(ui, SUPURGE, iki("Pakette yer aç", "Free space in the package"), murekkep()).clicked() {
                            self.pencerecik = Some(Pencerecik::YerAc);
                        }
                        if menu_satiri(ui, KLASOR, iki("Gezgin'de göster", "Show in Explorer"), murekkep()).clicked() {
                            pencere::gezginde_goster(Path::new(&a.yol));
                        }
                        ui.separator();
                        if menu_satiri(ui, ikon::SIL, iki("Asıl dosyaları sil", "Delete the original files"), kirmizi_yazi()).clicked() {
                            self.pencerecik = Some(Pencerecik::AsilSil);
                        }
                    });
                });
            });
        });
    }

    fn liste(&mut self, ui: &mut Ui, k: Rect, a: &Arc<Acik>) {
        let p = ui.painter().clone();
        p.rect(k, 10.0, kart(), Stroke::new(1.0_f32, cizgi()));
        // Klasör yolu.
        let mut git = None;
        alan(ui, "yol", Rect::from_min_size(k.min + vec2(10.0, 4.0), vec2(k.width() - 20.0, 32.0)), |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let mut parca = |ui: &mut Ui, m: &str, h: String, son: bool| {
                    let g = kisalt(ui.painter(), m, if son { kalin(13.5) } else { yazi(13.5) }, if son { murekkep() } else { ana_yazi() }, 150.0);
                    let (q, r) = ui.allocate_exact_size(vec2(g.size().x + 10.0, 26.0), Sense::click());
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, m));
                    ui.painter().rect_filled(q, 5.0, yatak().gamma_multiply(sicak(ui, &r)));
                    ui.painter().galley(q.center() - g.size() / 2.0, g, murekkep());
                    if r.clicked() {
                        git = Some(h);
                    }
                };
                let v: Vec<&str> = self.klasor.split('/').filter(|s| !s.is_empty()).collect();
                parca(ui, iki("Hepsi", "All"), String::new(), v.is_empty());
                let ilk = v.len().saturating_sub(2);
                if ilk > 0 {
                    ui.label("…");
                }
                for i in ilk..v.len() {
                    let (q, _) = ui.allocate_exact_size(vec2(10.0, 26.0), Sense::hover());
                    ui.painter().text(q.center(), Align2::CENTER_CENTER, ikon::SAG, simge_yazi(9.0), sonuk());
                    parca(ui, v[i], v[..=i].join("/"), i + 1 == v.len());
                }
            });
        });
        // Sütun başlıkları.
        let bas = k.top() + 48.0;
        let (s2, s3) = (k.right() - 18.0, k.right() - 104.0);
        for (s, m, x, sag) in [
            (Sira::Ad, iki("Ad", "Name"), k.left() + 64.0, false),
            (Sira::Boyut, iki("Asıl boyut", "Original"), if a.cuby { s3 } else { s2 }, true),
            (Sira::Pakette, iki("Pakette", "In package"), s2, true),
        ] {
            if s == Sira::Pakette && !a.cuby {
                continue;
            }
            let g = p.layout_no_wrap(m.into(), kalin(12.5), sonuk());
            let q = Rect::from_min_size(pos2(if sag { x - g.size().x } else { x }, bas - 10.0), vec2(g.size().x, 20.0));
            let r = ui.interact(q.expand(4.0), Id::new(("sutun", s as u8)), Sense::click());
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, m));
            p.galley(q.min + vec2(0.0, (20.0 - g.size().y) / 2.0), g, sonuk());
            if self.sira.0 == s {
                p.text(pos2(if sag { q.left() - 9.0 } else { q.right() + 9.0 }, bas), Align2::CENTER_CENTER, if self.sira.1 != (s == Sira::Ad) { YUKARI } else { ASAGI }, simge_yazi(8.0), sonuk());
            }
            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.sira = (s, self.sira.0 == s && !self.sira.1);
                self.sirala();
            }
        }
        p.hline(k.x_range().shrink(1.0), bas + 14.0, Stroke::new(1.0_f32, cizgi()));

        let ic = Rect::from_min_max(pos2(k.left() + 6.0, bas + 16.0), k.max - vec2(4.0, 6.0));
        let (mut bak, mut isaret, mut menu) = (None, None, None);
        alan(ui, "dosyalar", ic, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.ogeler.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| soluk(ui, iki("Burada dosya yok.", "No files here.")));
                return;
            }
            let mut s = ScrollArea::vertical().id_salt((&a.yol, &self.klasor)).auto_shrink([false; 2]);
            if std::mem::take(&mut self.kaydir) {
                if let Some(i) = self.ogeler.iter().position(|o| Some(&o.yol) == self.bakilan.as_ref()) {
                    s = s.vertical_scroll_offset((i as f32 * SATIR - ic.height() / 2.0).max(0.0));
                }
            }
            s.show_rows(ui, SATIR, self.ogeler.len(), |ui, ar| {
                for i in ar {
                    let o = &self.ogeler[i];
                    let (k, r) = ui.allocate_exact_size(vec2(ui.available_width() - 4.0, SATIR), Sense::click());
                    let is = self.isaretli.contains(&o.yol);
                    r.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, is, &o.ad));
                    let sec = is || Some(&o.yol) == self.bakilan.as_ref();
                    let h = sicak(ui, &r).max(r.context_menu_opened() as u8 as f32);
                    let p = ui.painter();
                    let y = k.center().y;
                    p.rect_filled(k.shrink2(vec2(0.0, 1.0)), 6.0, if sec { secili() } else { yatak().gamma_multiply(h * 0.7) });
                    odak(ui, &r, k.shrink(3.0), 5.0);
                    // İşaret kutusu.
                    let kutu = Rect::from_center_size(pos2(k.left() + 17.0, y), vec2(16.0, 16.0));
                    let kr = ui.interact(kutu.expand(9.0), r.id.with("isaret"), Sense::click());
                    kr.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, is, ikif!("{} seç", "Select {}", o.ad)));
                    p.rect(kutu, 4.0, if is { ana() } else { kart() }, Stroke::new(1.0_f32, if is { ana() } else { ara(cizgi(), sonuk(), 0.4 + 0.6 * (kr.hovered() as u8 as f32)) }));
                    if is {
                        p.text(kutu.center(), Align2::CENTER_CENTER, ikon::BITIR, simge_yazi(11.0), ana_ustu());
                    }
                    let x = k.left() + 42.0;
                    if o.dosya.is_some() {
                        p.rect_filled(Rect::from_center_size(pos2(x, y), vec2(12.0, 12.0)), 3.0, cesit_rengi(cesit_no(cesit(&o.yol))));
                    } else {
                        p.text(pos2(x, y), Align2::CENTER_CENTER, KLASOR, simge_yazi(15.0), ana_yazi());
                    }
                    let s2 = s2 - 2.0;
                    let mut sag = s2;
                    if a.cuby {
                        p.text(pos2(s2, y), Align2::RIGHT_CENTER, boy(o.pakette), etiket(13.5), murekkep());
                        sag = s3;
                    }
                    p.text(pos2(sag, y), Align2::RIGHT_CENTER, boy(o.boyut), etiket(13.5), sonuk());
                    ad_satiri(p, pos2(k.left() + 58.0, y), &o.ad, if o.dosya.is_some() { yazi(14.0) } else { kalin(14.0) }, murekkep(), sag - 76.0 - k.left() - 58.0);
                    let r = if o.dosya.is_none() { ipucu(r, ikif!("{} dosya", "{} files", sayi(o.sayi))) } else { r };
                    let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
                    if kr.clicked() || (r.clicked() && (ctrl || shift)) {
                        isaret = Some((i, shift));
                    } else if r.clicked() {
                        bak = Some(i);
                    }
                    r.context_menu(|ui| {
                        menu_eni(ui);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        // İşaretli satıra tıklandıysa iş bütün işaretlilere yapılır.
                        let hedef = || if is { self.isaretli.iter().cloned().collect() } else { vec![o.yol.clone()] };
                        let n = if is { self.isaretli.len() } else { 1 };
                        let ek = |m: &str| if n > 1 { format!("{m} ({n})") } else { m.into() };
                        let mut sat = |ui: &mut Ui, sim: &str, ad: String, is: &dyn Fn() -> DosyaIsi, renk: Color32| {
                            if menu_satiri(ui, sim, &ad, renk).clicked() {
                                menu = Some(is());
                                ui.close_menu();
                            }
                        };
                        let m = murekkep();
                        sat(ui, AC, iki("Aç", "Open").into(), &|| DosyaIsi::Ac(i), m);
                        sat(ui, ikon::BITIR, if is { iki("İşareti kaldır", "Unmark") } else { iki("İşaretle", "Mark") }.into(), &|| DosyaIsi::Isaretle(i), m);
                        ui.separator();
                        sat(ui, CIKAR, ek(iki("Klasör seçip çıkar", "Extract to a chosen folder")), &|| DosyaIsi::Cikar(hedef()), m);
                        sat(ui, CIKAR, ek(if a.cuby { iki("Paketin yanına çıkar", "Extract next to the package") } else { iki("Arşivin yanına çıkar", "Extract next to the archive") }), &|| DosyaIsi::Yanina(hedef()), m);
                        if a.cuby {
                            sat(ui, HIZ, ek(iki("C hızlı alana al", "Put in the C fast area")), &|| DosyaIsi::Hizli(hedef()), m);
                            ui.separator();
                            sat(ui, ikon::SIL, ek(iki("Paketten sil", "Delete from package")), &|| DosyaIsi::Sil(hedef()), kirmizi_yazi());
                        }
                    });
                }
            });
        });
        if let Some((i, shift)) = isaret {
            if shift {
                let (x, y) = (self.capa.min(i), self.capa.max(i));
                self.isaretli.extend(self.ogeler[x..=y].iter().map(|o| o.yol.clone()));
            } else {
                let y = self.ogeler[i].yol.clone();
                if !self.isaretli.remove(&y) {
                    self.isaretli.insert(y);
                }
                self.capa = i;
            }
        }
        match menu {
            Some(DosyaIsi::Ac(i)) => match self.ogeler[i].dosya {
                Some(d) if calisir(&a.dizin.dosyalar[d].yol) => self.pencerecik = Some(Pencerecik::Calistir(a.clone(), d)),
                Some(d) => self.c.dosyayi_ac(a.clone(), d),
                None => bak = Some(i),
            },
            Some(DosyaIsi::Isaretle(i)) => {
                let y = self.ogeler[i].yol.clone();
                if !self.isaretli.remove(&y) {
                    self.isaretli.insert(y);
                }
                self.capa = i;
            }
            Some(DosyaIsi::Cikar(y)) => self.klasor_sor(ui.ctx(), iki("Nereye çıkarayım?", "Where should the files go?"), move |mut v| Yanit::Cikar(y, v.remove(0))),
            Some(DosyaIsi::Yanina(y)) => {
                if let Some(u) = Path::new(&a.yol).parent() {
                    self.c.cikar(y, u.into());
                }
            }
            Some(DosyaIsi::Hizli(y)) => self.c.hizliya_al(y),
            Some(DosyaIsi::Sil(y)) => self.pencerecik = Some(Pencerecik::Sil(y)),
            None => {}
        }
        if let Some(i) = bak {
            self.capa = i;
            match self.ogeler[i].dosya {
                Some(d) => self.bak(d),
                None => git = Some(self.ogeler[i].yol.clone()),
            }
        }
        if let Some(g) = git {
            self.klasore(g);
        }
    }

    fn onizleme(&mut self, ui: &mut Ui, k: Rect, a: &Arc<Acik>) {
        let p = ui.painter().clone();
        p.rect(k, 10.0, kart(), Stroke::new(1.0_f32, cizgi()));
        let o = self.c.ic().onizleme.clone();
        let (Some(yol), Some(o)) = (self.bakilan.clone(), o) else {
            alan(ui, "on-bos", Rect::from_center_size(k.center(), vec2(k.width() - 50.0, 60.0)), |ui| {
                ui.vertical_centered(|ui| soluk(ui, iki("Bir dosyaya tıkla, paket açılmadan burada görünsün.", "Click a file to see it here without unpacking.")))
            });
            return;
        };
        let Some(i) = a.dizin.dosyalar.iter().position(|d| d.yol == yol) else { return };
        let d = &a.dizin.dosyalar[i];
        let en = k.width() - 28.0;
        let x = k.left() + 14.0;
        ad_satiri(&p, pos2(x, k.top() + 22.0), yol.rsplit('/').next().unwrap_or(&yol), kalin(15.0), murekkep(), en);
        let mut alt = boy(d.boyut);
        if d.degisme > 0 {
            let z = cuby_motor::oku::zaman(d.degisme).duration_since(std::time::UNIX_EPOCH).map_or(0, |z| z.as_secs());
            alt += &format!("  ·  {}", DateTime::from_timestamp(z as i64, 0).unwrap_or_default().with_timezone(&Local).format("%d.%m.%Y %H:%M"));
        }
        satir(&p, pos2(x, k.top() + 43.0), &alt, yazi(12.5), sonuk(), en);
        let ic = Rect::from_min_max(pos2(x, k.top() + 60.0), pos2(x + en, k.bottom() - 82.0));
        p.rect_filled(ic, 6.0, yan());
        let orta = |m: &str| {
            let g = p.layout(m.into(), yazi(13.5), sonuk(), ic.width() - 30.0);
            p.with_clip_rect(ic).galley(ic.center() - g.size() / 2.0, g, sonuk());
        };
        match &o.ne {
            Ne::Okunuyor => {}
            Ne::Hata(e) => orta(e),
            Ne::Yok => orta(iki("Bu tür burada gösterilemiyor. Dosyayı aç ile kendi programında açılır.", "This type has no preview. Open file shows it in its own program.")),
            Ne::Yazi(m, kesik) => alan(ui, "yazi", ic.shrink(8.0), |ui| {
                ScrollArea::vertical().id_salt(&yol).auto_shrink([false; 2]).show(ui, |ui| {
                    let f = if cesit(&yol) == cuby_motor::parca::Cesit::Kod { egui::FontId::monospace(12.0) } else { yazi(13.5) };
                    let g = ui.painter().layout(m.clone(), f, murekkep(), ui.available_width() - 8.0);
                    let (q, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                    ui.painter().galley(q.min, g, murekkep());
                    if *kesik {
                        soluk(ui, iki("Yalnız başı gösteriliyor.", "Only the beginning is shown."));
                    }
                });
            }),
            Ne::Resim(g, asil) => {
                let no = Arc::as_ptr(&o) as usize;
                if self.resim.as_ref().map(|r| r.0) != Some(no) {
                    self.resim = Some((no, ui.ctx().load_texture("onizleme", g.clone(), egui::TextureOptions::LINEAR)));
                }
                let t = &self.resim.as_ref().unwrap().1;
                let b = t.size_vec2();
                let o = ((ic.width() - 12.0) / b.x).min((ic.height() - 28.0) / b.y).min(1.0).max(0.01);
                p.image(t.id(), Rect::from_center_size(ic.center() - vec2(0.0, 8.0), b * o), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                p.text(pos2(ic.center().x, ic.bottom() - 11.0), Align2::CENTER_CENTER, format!("{} × {}", asil[0], asil[1]), etiket(12.0), sonuk());
            }
        }
        if !matches!(o.ne, Ne::Okunuyor | Ne::Hata(_)) {
            satir(&p, pos2(x, k.bottom() - 64.0), &ikif!("Yalnız bu dosya okundu, {:.0} ms", "Only this file was read, {:.0} ms", o.ms.max(1.0)), yazi(12.5), yesil(), en);
        }
        let r = alan(ui, "dosya-ac", Rect::from_min_size(pos2(x, k.bottom() - 48.0), vec2(en, 36.0)), |ui| dugme(ui, AC, iki("Dosyayı aç", "Open file"), Tur::Sade, 36.0));
        if r.clicked() {
            if calisir(&yol) {
                self.pencerecik = Some(Pencerecik::Calistir(a.clone(), i));
            } else {
                self.c.dosyayi_ac(a.clone(), i);
            }
        }
    }

    fn kip_sec(&self, ui: &mut Ui, k: Rect) -> Kip {
        const K: [Kip; 3] = [Kip::Hizli, Kip::Dengeli, Kip::EnKucuk];
        let kip = self.c.ic().ayar.kip;
        let s = K.iter().position(|x| *x == kip).unwrap_or(1);
        match secenek(ui, k, "kip", &K.map(|k| k.ad()), s) {
            Some(i) => {
                self.c.ayarla(|a| a.kip = K[i]);
                K[i]
            }
            None => kip,
        }
    }

    fn paketle_sor(&self, ctx: &egui::Context) {
        self.klasor_sor(ctx, iki("Paketlenecek klasörleri seç", "Choose folders to pack"), Yanit::Paketle);
    }

    fn paket_cubugu(&mut self, ui: &mut Ui, k: Rect, mesgul: bool) {
        let p = ui.painter().clone();
        p.rect_filled(k, 10.0, kart());
        kesik(&p, k, ara(cizgi(), sonuk(), 0.5), 1.0);
        let orta = k.center().y;
        let r = alan(ui, "paketle", Rect::from_min_max(pos2(k.right() - 232.0, k.top() + 10.0), k.max - vec2(12.0, 10.0)), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add_enabled_ui(!mesgul, |ui| dugme(ui, KLASOR, iki("Klasör seç ve paketle", "Choose and pack"), Tur::Ana, 38.0)).inner).inner
        });
        if r.clicked() {
            self.paketle_sor(ui.ctx());
        }
        let en = 246.0;
        self.kip_sec(ui, Rect::from_min_size(pos2(r.rect.left() - en - 12.0, orta - 18.0), vec2(en, 36.0)));
        let bos = r.rect.left() - en - 40.0 - k.left();
        let m = if bos > 215.0 { iki("Yeni paket için klasörü bırak", "Drop a folder to pack it") } else { iki("Klasörü bırak", "Drop a folder") };
        satir(&p, pos2(k.left() + 16.0, orta), m, kalin(14.0), murekkep(), bos);
    }

    fn bos(&mut self, ui: &mut Ui, k: Rect, mesgul: bool) {
        let p = ui.painter().clone();
        if self.c.ic().aciliyor.is_some() {
            p.text(k.center(), Align2::CENTER_CENTER, iki("Açılıyor", "Opening"), etiket(20.0), sonuk());
            return;
        }
        let en = (k.width() - 80.0).min(720.0);
        let c = k.center();
        let ust = c.y - 230.0;
        p.text(pos2(c.x, ust), Align2::CENTER_CENTER, iki("Projelerini bir kez paketle", "Pack your projects once"), etiket(32.0), murekkep());
        p.text(pos2(c.x, ust + 38.0), Align2::CENTER_CENTER, iki("Sonra yalnız kaydet, güncelle, sil.", "After that, just save, update and delete."), yazi(17.0), sonuk());
        let q = Rect::from_min_size(pos2(c.x - en / 2.0, ust + 76.0), vec2(en, 260.0));
        let ustte = ui.input(|i| !i.raw.hovered_files.is_empty());
        let h = ui.ctx().animate_bool_with_time(Id::new("birak"), ustte, 0.15);
        p.rect_filled(q, 12.0, ara(kart(), secili(), h));
        kesik(&p, q, ara(ara(cizgi(), sonuk(), 0.6), ana_yazi(), h), 2.0);
        p.text(pos2(c.x, q.top() + 62.0), Align2::CENTER_CENTER, KLASOR, simge_yazi(42.0), ana_yazi());
        p.text(pos2(c.x, q.top() + 116.0), Align2::CENTER_CENTER, iki("Klasörü buraya bırak", "Drop a folder here"), etiket(21.0), murekkep());
        p.text(pos2(c.x, q.top() + 144.0), Align2::CENTER_CENTER, iki("Asıl dosyaların olduğu gibi kalır.", "Your original files stay as they are."), yazi(14.5), sonuk());
        let r = alan(ui, "bos-paketle", Rect::from_center_size(pos2(c.x, q.top() + 200.0), vec2(230.0, 44.0)), |ui| {
            ui.with_layout(Layout::centered_and_justified(egui::Direction::TopDown), |ui| ui.add_enabled_ui(!mesgul, |ui| dugme(ui, KLASOR, iki("Klasör seç ve paketle", "Choose and pack"), Tur::Ana, 42.0)).inner).inner
        });
        if r.clicked() {
            self.paketle_sor(ui.ctx());
        }
        let y = q.bottom() + 20.0;
        let kip = self.kip_sec(ui, Rect::from_center_size(pos2(c.x, y + 20.0), vec2(330.0, 38.0)));
        let m = match kip {
            Kip::Hizli => iki("En çabuk biten, biraz daha büyük paket.", "Fastest to finish, slightly bigger package."),
            Kip::Dengeli => iki("Hem küçük hem çabuk. Çoğu iş için bu yeter.", "Small and quick. Right for most jobs."),
            Kip::EnKucuk => iki("En az yer kaplayan. Paketlemesi daha uzun sürer.", "Takes the least space. Packing takes longer."),
        };
        p.text(pos2(c.x, y + 58.0), Align2::CENTER_CENTER, m, yazi(13.5), sonuk());
    }

    // ---- Sağ: kayıt ----

    fn sag(&mut self, ui: &mut Ui, k: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(k, 0.0, yan());
        p.vline(k.left(), k.y_range(), Stroke::new(1.0_f32, cizgi()));
        p.text(pos2(k.left() + 18.0, k.top() + 26.0), Align2::LEFT_CENTER, iki("Kayıt", "Log"), etiket(17.0), murekkep());
        let kayit = self.c.ic().kayit.clone();
        let l = Rect::from_min_max(pos2(k.left() + 14.0, k.top() + 46.0), k.max - vec2(6.0, 12.0));
        alan(ui, "kayit", l, |ui| {
            if kayit.is_empty() {
                return soluk(ui, iki("Yapılan her iş burada görünür.", "Everything done appears here."));
            }
            // Yeni iş gelince liste başa döner; yoksa en son yapılan iş ekran dışında kalır.
            let (son, no) = (kayit[0].z, Id::new("kayit_son"));
            let mut s = ScrollArea::vertical().auto_shrink([false; 2]);
            if ui.data(|d| d.get_temp(no)) != Some(son) {
                ui.data_mut(|d| d.insert_temp(no, son));
                s = s.vertical_scroll_offset(0.0);
            }
            s.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for s in kayit.iter() {
                    let en = ui.available_width() - 10.0;
                    let mut j = egui::text::LayoutJob::simple(s.ne.clone(), yazi(13.5), if s.iyi { murekkep() } else { kirmizi_yazi() }, en);
                    j.wrap.max_rows = 4;
                    j.wrap.break_anywhere = false;
                    let g = ui.painter().layout_job(j);
                    let (q, r) = ui.allocate_exact_size(vec2(en, g.size().y + 38.0), Sense::hover());
                    if ui.is_rect_visible(q) {
                        let p = ui.painter();
                        rozet(p, q.left_top() + vec2(0.0, 13.0), s.kim);
                        p.text(pos2(q.right(), q.top() + 13.0), Align2::RIGHT_CENTER, saat(s.z), etiket(12.5), sonuk());
                        let kisaldi = g.elided;
                        p.galley(q.left_top() + vec2(0.0, 27.0), g, murekkep());
                        p.hline(q.x_range(), q.bottom() - 3.0, Stroke::new(1.0_f32, cizgi().gamma_multiply(0.7)));
                        if kisaldi {
                            ipucu(r, &s.ne);
                        }
                    }
                }
            });
        });
    }

    // ---- Alt: süren iş ----

    fn alt(&mut self, ui: &mut Ui, k: Rect, d: Option<&Durum>, mesgul: bool) {
        let p = ui.painter().clone();
        p.rect_filled(k, 0.0, kart());
        p.hline(k.x_range(), k.top(), Stroke::new(1.0_f32, cizgi()));
        let y = k.center().y;
        let Some(d) = d else {
            p.text(pos2(k.left() + 20.0, y), Align2::LEFT_CENTER, if mesgul { iki("Başlıyor", "Starting") } else { iki("Şu an çalışan iş yok", "Nothing is running") }, yazi(14.0), sonuk());
            return;
        };
        let w = rozet(&p, pos2(k.left() + 20.0, y - 11.0), d.kim);
        let sol = k.left() + 32.0 + w;
        let en = ((k.width() - 180.0) * 0.45).max(200.0);
        satir(&p, pos2(sol, y - 11.0), &d.ad, kalin(14.5), murekkep(), en - w);
        let m = if d.duruyor {
            iki("Duruyor", "Stopping").to_string()
        } else if d.dosya.is_empty() {
            d.asama.clone()
        } else {
            format!("{}: {}", d.asama, d.dosya)
        };
        satir(&p, pos2(k.left() + 20.0, y + 13.0), &m, yazi(12.5), sonuk(), en + 10.0);
        let r = alan(ui, "durdur", Rect::from_min_max(pos2(k.right() - 150.0, k.top()), k.max - vec2(18.0, 0.0)), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add_enabled_ui(!d.duruyor, |ui| dugme(ui, DUR, iki("Durdur", "Stop"), Tur::Uyari, 38.0)).inner).inner
        });
        if r.clicked() {
            is::durdur();
        }
        if d.toplam > 0 {
            let o = (d.biten as f32 / d.toplam as f32).clamp(0.0, 1.0);
            let t = ui.ctx().animate_value_with_time(Id::new(("ilerleme", d.no)), o, 0.25);
            let c = Rect::from_min_max(pos2(k.left() + 20.0 + en + 30.0, y - 5.0), pos2(r.rect.left() - 76.0, y + 5.0));
            p.rect_filled(c, 5.0, yatak());
            if t > 0.0 {
                p.rect_filled(Rect::from_min_size(c.min, vec2((c.width() * t).max(6.0), 10.0)), 5.0, kisi(d.kim));
            }
            p.text(pos2(c.right() + 56.0, y), Align2::RIGHT_CENTER, ikif!("%{:.0}", "{:.0}%", (o * 100.0).floor()), etiket(17.0), murekkep());
        }
    }

    fn iletiler(&mut self, ctx: &egui::Context, alt: f32) {
        let mut kapat = None;
        let v: Vec<(Instant, String, bool)> = {
            let mut ic = self.c.ic();
            ic.mesajlar.retain(|m| m.0.elapsed().as_secs_f32() < if m.2 { 7.0 } else { 12.0 });
            ic.mesajlar.clone()
        };
        if v.is_empty() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        egui::Area::new(Id::new("iletiler")).order(Order::Tooltip).anchor(Align2::CENTER_BOTTOM, vec2(0.0, (42.0 - alt) / 2.0)).show(ctx, |ui| {
            for (z, m, iyi) in &v {
                let t = ctx.animate_bool_with_time(Id::new(("ileti", z)), true, 0.2);
                let r = Frame::none().fill(ust_cubuk().gamma_multiply(t)).rounding(9.0).inner_margin(egui::Margin::symmetric(16.0, 11.0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let c = if *iyi { ton::renk(0x5FD39A) } else { ton::renk(0xFF9B87) };
                        ui.label(egui::RichText::new(if *iyi { ikon::BITIR } else { "\u{E7BA}" }).font(simge_yazi(14.0)).color(c.gamma_multiply(t)));
                        let g = ui.painter().layout(m.clone(), yazi(14.0), ton::renk(0xF4F7F8).gamma_multiply(t), 560.0);
                        let (q, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(q.min, g, Color32::WHITE);
                    })
                });
                if r.response.interact(Sense::click()).clicked() {
                    kapat = Some(*z);
                }
            }
        });
        if let Some(z) = kapat {
            self.c.ic().mesajlar.retain(|m| m.0 != z);
        }
    }

    // ---- Küçük pencereler ----

    fn pencerecikler(&mut self, ctx: &egui::Context) {
        let Some(p) = self.pencerecik.take() else { return };
        // (kapansın mı, evet dendi mi)
        let sor = |ctx: &egui::Context, bas: String, metin: String, evet: &str, tur: Tur| {
            let ((v, e), dis) = pencerecik(ctx, "soru", 420.0, |ui| {
                baslik(ui, &bas);
                soluk(ui, &metin);
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let e = dugme(ui, "", evet, tur, 38.0).clicked();
                    (dugme(ui, "", iki("Vazgeç", "Cancel"), Tur::Sade, 38.0).clicked(), e)
                })
                .inner
            });
            (v || e || dis, e)
        };
        let tut = match &p {
            Pencerecik::Ayarlar => !self.ayarlar(ctx),
            Pencerecik::Sil(v) => {
                let ad = v[0].rsplit('/').next().unwrap_or(&v[0]);
                let b = if v.len() == 1 { ikif!("{ad} silinsin mi?", "Delete {ad}?") } else { ikif!("Seçilen {} öğe silinsin mi?", "Delete {} selected items?", v.len()) };
                let (k, e) = sor(ctx, b, iki("Yalnız paketten silinir, asıl dosyaya dokunulmaz. Diğer menüsündeki geri al ile dönebilirsin.", "Removed only from the package, the original stays. You can undo it from the More menu.").into(), iki("Paketten sil", "Delete from package"), Tur::Uyari);
                if e {
                    self.c.sil(v.clone());
                    self.isaretli.clear();
                }
                !k
            }
            Pencerecik::YerAc => {
                let (k, e) = sor(ctx, iki("Pakette yer açılsın mı?", "Free space in the package?").into(), iki("Silinen ve eski kalan parçalar paketten atılır. Sonrasında son değişiklik geri alınamaz.", "Deleted and outdated parts are dropped. The last change can no longer be undone.").into(), iki("Yer aç", "Free space"), Tur::Ana);
                if e {
                    self.c.yer_ac();
                }
                !k
            }
            Pencerecik::AsilSil => {
                let kay = self.acik.as_ref().map_or(String::new(), |a| a.dizin.kaynaklar.iter().map(|k| k.yol.clone()).collect::<Vec<_>>().join("\n"));
                let (k, e) = sor(
                    ctx,
                    iki("Asıl dosyalar kalıcı olarak silinsin mi?", "Permanently delete the original files?").into(),
                    ikif!(
                        "Önce paketin tamamı doğrulanır, sonra yalnız paketle birebir aynı olan asıllar silinir. Geri dönüşüm kutusuna gitmez; dosyaların tek kopyası bu paket olur.\n\n{kay}",
                        "The whole package is verified first, then only originals identical to the package are deleted. They skip the Recycle Bin, and this package becomes the only copy.\n\n{kay}"
                    ),
                    iki("Doğrula ve asılları sil", "Verify and delete originals"),
                    Tur::Uyari,
                );
                if e {
                    self.c.asillari_sil();
                }
                !k
            }
            Pencerecik::Calistir(a, i) => {
                let y = &a.dizin.dosyalar[*i].yol;
                let (k, e) = sor(
                    ctx,
                    iki("Bu dosya bir program", "This file is a program").into(),
                    ikif!("{} açılınca bilgisayarında çalışır. Nereden geldiğini biliyorsan aç.", "{} will run on your computer. Open it only if you know where it came from.", y.rsplit('/').next().unwrap_or(y)),
                    iki("Yine de aç", "Open anyway"),
                    Tur::Uyari,
                );
                if e {
                    self.c.dosyayi_ac(a.clone(), *i);
                }
                !k
            }
            Pencerecik::Birak(v) => {
                let paket = self.acik.as_ref().map_or(String::new(), |a| Path::new(&a.yol).file_stem().unwrap_or_default().to_string_lossy().into_owned());
                let ((s, vaz), dis) = pencerecik(ctx, "birak", 470.0, |ui| {
                    let ad = v[0].file_name().map_or_else(|| v[0].display().to_string(), |a| a.to_string_lossy().into_owned());
                    baslik(ui, &if v.len() == 1 { ad } else { ikif!("{ad} ve {} öğe daha", "{ad} and {} more", v.len() - 1) });
                    soluk(ui, &ikif!("Açık olan {paket} paketine mi kaydedeyim, yeni paket mi yapayım?", "Save into the open package {paket}, or make a new one?"));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let a = dugme(ui, ikon::KAYDET, iki("Bu pakete kaydet", "Save here"), Tur::Ana, 38.0).clicked();
                        let b = dugme(ui, ikon::EKLE, iki("Yeni paket yap", "New package"), Tur::Sade, 38.0).clicked();
                        (if a { 1 } else { 2 * b as u8 }, dugme(ui, "", iki("Vazgeç", "Cancel"), Tur::Sade, 38.0).clicked())
                    })
                    .inner
                });
                match s {
                    1 => self.c.kaydet(v.clone(), self.klasor.clone()),
                    2 => {
                        let kip = self.c.ic().ayar.kip;
                        self.c.paketle(v.clone(), kip);
                    }
                    _ => {}
                }
                !(s > 0 || vaz || dis)
            }
        };
        if tut && self.pencerecik.is_none() {
            self.pencerecik = Some(p);
        }
    }

    /// `true` dönerse kapanır.
    fn ayarlar(&mut self, ctx: &egui::Context) -> bool {
        let yer = self.c.paket_klasoru();
        let c = self.c.clone();
        let a = c.ic().ayar.clone();
        let (k, dis) = pencerecik(ctx, "ayarlar", 620.0, |ui| {
            baslik(ui, iki("Ayarlar", "Settings"));
            let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
            let adlar = [iki("Genel", "General"), iki("Paketleme", "Packing"), iki("Diskler ve hız", "Drives and speed"), iki("Görünüm", "Look")];
            if let Some(i) = secenek(ui, q, "sekme", &adlar, self.ayar_sekme) {
                self.ayar_sekme = i;
                self.ayar_onay = 0;
            }
            let bolum = |ui: &mut Ui, m: &str| {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(m).font(kalin(14.5)).color(murekkep()));
            };
            let sec = |ui: &mut Ui, en: f32, id: &str, m: &[&str], s: usize| {
                let (q, _) = ui.allocate_exact_size(vec2(en, 36.0), Sense::hover());
                secenek(ui, q, id, m, s)
            };
            let ust = ui.cursor().top();
            match self.ayar_sekme {
                0 => {
                    bolum(ui, iki("Dil", "Language"));
                    if let Some(i) = sec(ui, 240.0, "dil", &["Türkçe", "English"], dil::ingilizce() as usize) {
                        dil::sec(i == 1);
                        c.ayarla(|a| a.ingilizce = Some(i == 1));
                        c.kabugu_esitle();
                    }
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if let Some(x) = anahtar(ui, iki("Sağ tık menüsünde Cuby Zip", "Cuby Zip in the right-click menu"), iki("Dosya ve klasörlere sağ tıklayınca çıkar, paketler logomuzu taşır.", "Shows on files and folders; packages carry our logo."), !a.kabuk_kapali) {
                        c.ayarla_uygula(|a| a.kabuk_kapali = !x);
                    }
                    if let Some(x) = anahtar(ui, iki("İş bitince haber ver", "Tell me when a job is done"), iki("Uzun iş bitince kısa ses çalar, pencere arkadaysa görev çubuğunda yanıp söner.", "Plays a short sound and flashes the taskbar after long jobs."), !a.haber_kapali) {
                        c.ayarla(|a| a.haber_kapali = !x);
                    }
                    if let Some(x) = anahtar(ui, iki("Açılışta son paketi aç", "Open the last package at start"), "", a.acilista_ac) {
                        c.ayarla(|a| a.acilista_ac = x);
                    }
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        // İki adımlı: ilk tıklama sorar, ikincisi yapar.
                        for (no, m, emin) in [
                            (1, iki("Kaydı temizle", "Clear the log"), iki("Emin misin? Kaydı temizle", "Sure? Clear the log")),
                            (2, iki("Varsayılana döndür", "Reset settings"), iki("Emin misin? Döndür", "Sure? Reset")),
                        ] {
                            let sorulan = self.ayar_onay == no;
                            if dugme(ui, "", if sorulan { emin } else { m }, if sorulan { Tur::Uyari } else { Tur::Sade }, 36.0).clicked() {
                                self.ayar_onay = if sorulan { 0 } else { no };
                                match (sorulan, no) {
                                    (true, 1) => c.kaydi_temizle(),
                                    (true, _) => c.varsayilan(),
                                    _ => {}
                                }
                            }
                        }
                    });
                }
                1 => {
                    bolum(ui, iki("Varsayılan sıkıştırma", "Default compression"));
                    let kipler = [Kip::Hizli, Kip::Dengeli, Kip::EnKucuk];
                    let s = kipler.iter().position(|k| *k == a.kip).unwrap_or(1);
                    if let Some(i) = sec(ui, 400.0, "kip-ayar", &[iki("Hızlı", "Fast"), iki("Dengeli", "Balanced"), iki("En küçük", "Smallest")], s) {
                        c.ayarla(|a| a.kip = kipler[i]);
                    }
                    bolum(ui, iki("Yeni paketler nereye konsun", "Where new packages go"));
                    ui.horizontal(|ui| {
                        let (q, _) = ui.allocate_exact_size(vec2(430.0, 36.0), Sense::hover());
                        ui.painter().rect(q, 7.0, zemin(), Stroke::new(1.0_f32, cizgi()));
                        satir(ui.painter(), pos2(q.left() + 12.0, q.center().y), &yer.display().to_string(), yazi(14.0), murekkep(), q.width() - 24.0);
                        if dugme(ui, KLASOR, iki("Değiştir", "Change"), Tur::Sade, 36.0).clicked() {
                            self.klasor_sor(ctx, iki("Paketlerin duracağı klasör", "Folder for packages"), |mut v| Yanit::PaketKlasoru(v.remove(0)));
                        }
                    });
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if let Some(x) = anahtar(ui, iki("Paketledikten sonra doğrula", "Verify after packing"), iki("Paketteki her dosya yeniden okunup kontrol edilir.", "Every file in the new package is read back and checked."), a.sonra_dogrula) {
                        c.ayarla(|a| a.sonra_dogrula = x);
                    }
                    if let Some(x) = anahtar(ui, iki("Çıkarınca klasörü aç", "Open the folder after extracting"), "", !a.cikinca_acma) {
                        c.ayarla(|a| a.cikinca_acma = !x);
                    }
                }
                2 => {
                    bolum(ui, iki("Çalışma hızı", "Working speed"));
                    // Ekrandaki sıra: sakin, normal, tam hız.
                    if let Some(i) = sec(ui, 400.0, "hiz", &[iki("Sakin", "Gentle"), "Normal", iki("Tam hız", "Full speed")], [1, 0, 2][a.hiz.min(2) as usize]) {
                        c.ayarla_uygula(|a| a.hiz = [1, 0, 2][i]);
                    }
                    soluk(ui, iki("Sakin: işlemcinin yarısını kullanır. Tam hız: bilgisayar iş sürerken ağırlaşabilir.", "Gentle uses half the processor. Full speed may slow the computer during a job."));
                    bolum(ui, iki("C hızlı alan en çok", "C fast area limit"));
                    ui.horizontal(|ui| {
                        let mb = [250, 500, 1024, 2048];
                        let s = mb.iter().position(|m| m << 20 == a.hizli_sinir()).unwrap_or(1);
                        if let Some(i) = sec(ui, 400.0, "sinir", &["250 MB", "500 MB", "1 GB", "2 GB"], s) {
                            c.ayarla_uygula(|a| a.hizli_mb = Some(mb[i]));
                        }
                        let dolu = c.ic().hizli_dolu > 0;
                        ui.add_enabled_ui(dolu, |ui| {
                            if dugme(ui, SUPURGE, iki("Boşalt", "Empty"), Tur::Sade, 36.0).clicked() {
                                c.hizli_bosalt();
                            }
                        });
                    });
                    bolum(ui, iki("Arşiv aranacak diskler", "Drives to scan for archives"));
                    let secili_d = a.diskler();
                    ui.horizontal_wrapped(|ui| {
                        for h in &self.diskler {
                            let var = secili_d.contains(h);
                            let r = dugme(ui, if var { ikon::BITIR } else { "" }, &format!("{h}:"), if var { Tur::Ana } else { Tur::Sade }, 34.0);
                            if r.clicked() {
                                let mut v: Vec<char> = self.diskler.iter().copied().filter(|x| if x == h { !var } else { secili_d.contains(x) }).collect();
                                if v.is_empty() {
                                    v.push(*h);
                                    c.mesaj(iki("En az bir disk seçili kalmalı.", "At least one drive must stay selected.").into(), false);
                                }
                                c.ayarla(|a| a.diskler = Some(v));
                                self.tara_sonra = true;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    if let Some(x) = anahtar(ui, iki("Her açılışta yeniden tara", "Scan again at every start"), "", a.acilista_tara) {
                        c.ayarla(|a| a.acilista_tara = x);
                    }
                }
                _ => {
                    ui.add_space(6.0);
                    if ton::secici(ui) {
                        boya(ui.ctx());
                    }
                }
            }
            ui.add_space((372.0 - (ui.cursor().top() - ust)).max(0.0));
            ui.spacing_mut().item_spacing.y = 8.0;
            if cuby_motor::arsiv::yedi_zip().is_none() {
                soluk(ui, iki("zip, 7z ve rar okumak için 7-Zip kurulu olmalı; bu bilgisayarda bulunamadı.", "Reading zip, 7z and rar needs 7-Zip, which was not found on this computer."));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let k = dugme(ui, "", iki("Tamam", "Done"), Tur::Ana, 38.0).clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| soluk(ui, &format!("Cuby Zip {}", env!("CARGO_PKG_VERSION"))));
                k
            })
            .inner
        });
        let kapan = k || (dis && !self.seciliyor.load(Relaxed));
        if kapan {
            self.ayar_onay = 0;
            // Disk seçimi değiştiyse liste pencere kapanınca bir kez yenilenir.
            if std::mem::take(&mut self.tara_sonra) {
                self.c.tara();
            }
        }
        kapan
    }
}

impl eframe::App for Ekran {    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        zemin().to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let kucuk = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        self.c.kucuk.store(kucuk, Relaxed);
        self.kapanis(ctx);
        if kucuk {
            return;
        }
        while let Ok(y) = self.yanit.1.try_recv() {
            let kip = self.c.ic().ayar.kip;
            match y {
                Yanit::Paketle(v) => self.c.paketle(v, kip),
                Yanit::Kaydet(v) => self.c.kaydet(v, self.klasor.clone()),
                Yanit::Cikar(y, k) => self.c.cikar(y, k),
                Yanit::Zip(h) => self.c.zip(h),
                Yanit::PaketKlasoru(k) => self.c.ayarla(|a| a.paket_klasoru = Some(k)),
            }
        }
        let (acik, aciliyor, arsivler, durum, mesgul) = {
            let ic = self.c.ic();
            (ic.acik.clone(), ic.aciliyor.clone(), ic.arsivler.clone(), ic.durum.clone(), ic.mesgul || ic.durum.as_ref().is_some_and(|d| !d.arka))
        };
        // Yenisi okunana dek eski paket ekranda kalır; ekran bir an boşalmaz.
        if aciliyor.is_none() || acik.is_some() {
            self.esitle(acik);
        }
        self.solu_diz(arsivler);

        let birak: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !birak.is_empty() && self.pencerecik.is_none() {
            if mesgul {
                self.c.mesaj(iki("Önce süren iş bitsin.", "Another job is still running.").into(), false);
            } else {
                let kip = self.c.ic().ayar.kip;
                self.birakilan(birak, kip);
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            ctx.memory_mut(|m| m.request_focus(Id::new("arama")));
            self.ara_acik = true;
        }

        egui::CentralPanel::default().frame(Frame::none().fill(zemin())).show(ctx, |ui| {
            let e = ui.max_rect();
            let ust = Rect::from_min_size(e.min, vec2(e.width(), 60.0));
            let alt = Rect::from_min_max(pos2(e.left(), e.bottom() - 66.0), e.max);
            let sol_en = (e.width() * 0.195).clamp(236.0, 300.0);
            let sag_en = (e.width() * 0.215).clamp(262.0, 340.0);
            let g = |x0, x1| Rect::from_min_max(pos2(x0, ust.bottom()), pos2(x1, alt.top()));
            self.sol(ui, g(e.left(), e.left() + sol_en), mesgul);
            self.sag(ui, g(e.right() - sag_en, e.right()));
            let orta = g(e.left() + sol_en, e.right() - sag_en);
            self.orta(ui, orta, mesgul);
            if self.acik.is_some() && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                let p = ui.painter();
                p.rect_filled(orta, 0.0, secili().gamma_multiply(0.94));
                kesik(p, orta.shrink(16.0), ana_yazi(), 3.0);
                p.text(orta.center(), Align2::CENTER_CENTER, iki("Bırak, nereye gideceğini soracağım", "Drop it, then choose where it goes"), etiket(24.0), ton::okunur(murekkep(), secili(), 4.5));
            }
            self.alt(ui, alt, durum.as_ref(), mesgul);
            self.ust(ui, ust);
        });
        self.pencerecikler(ctx);
        self.iletiler(ctx, 66.0);
        // Sahibi ekrandan kalkan sağ tık menüsü görünmeden açık kalıp sonraki tıkı yutmasın.
        let id = Id::new("__egui::context_menu");
        if !MENU.swap(false, Relaxed) && egui::menu::BarState::load(ctx, id).is_some() {
            egui::menu::BarState::default().store(ctx, id);
        }
    }
}

impl Ekran {
    /// İş sürerken kapatılırsa önce iş durdurulur ve biten dosyalar pakete kaydedilir, sonra pencere kapanır.
    /// İkinci kapatma isteği beklemeden kapatır.
    fn kapanis(&mut self, ctx: &egui::Context) {
        let mesgul = {
            let ic = self.c.ic();
            ic.mesgul || ic.tariyor
        };
        if mesgul && !self.kapaniyor && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.kapaniyor = true;
            self.c.mesaj(iki("İş durduruluyor, bitenler kaydedilip kapanacak.", "Stopping the job. Finished files are saved, then it closes.").into(), true);
        }
        if self.kapaniyor {
            if mesgul {
                is::durdur();
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

/// Bu karede sağ tık menüsü çizildi mi.
static MENU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn menu_eni(ui: &mut Ui) {
    MENU.store(true, Relaxed);
    ui.set_min_width(250.0);
    ui.set_max_width(270.0);
}

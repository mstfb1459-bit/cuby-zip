//! Cuby Zip'in görünümü: aydınlık kart düzeni, mürekkep üst çubuk, sarı ana renk.
//! Senin işin sarı, komut satırının işi mavi.

use corseus_ortak::{
    egui::{
        self, pos2, text::LayoutJob, vec2, Align2, Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Galley, Id,
        Margin, Order, Painter, Pos2, Rect, Response, Rounding, Sense, Stroke, Ui, WidgetInfo, WidgetType,
    },
    tema::{ara, kalin, simge_yazi, yazi},
    ton,
};
use cuby_motor::{is::Kim, parca::Cesit};
use std::sync::Arc;

pub const TAKIM: ton::Takim =
    [0xEEF1F2, 0xF8FAFA, 0xFFFFFF, 0xE6EBED, 0xDBE1E3, 0x1D2429, 0x5B686F, 0xFFC61A, 0x7A5B00, 0x1D2429, 0xFFF3CB];

pub fn zemin() -> Color32 {
    ton::zemin()
}
pub fn yan() -> Color32 {
    ton::yan()
}
pub fn kart() -> Color32 {
    if ton::ozel() && !ton::koyu_mu() { ara(ton::zemin(), Color32::WHITE, 0.6) } else { ton::kart() }
}
pub fn murekkep() -> Color32 {
    ton::yazi()
}
pub fn sonuk() -> Color32 {
    ton::sonuk()
}
pub fn cizgi() -> Color32 {
    ton::kenar()
}
/// Dolgu olarak ana renk.
pub fn ana() -> Color32 {
    ton::bakir()
}
pub fn ana_ustu() -> Color32 {
    ton::ustunde(ana())
}
/// Yazı ve ince çizgi olarak ana renk.
pub fn ana_yazi() -> Color32 {
    ton::acik()
}
pub fn secili() -> Color32 {
    ton::koyu()
}
pub fn yatak() -> Color32 {
    ton::kart2()
}
pub fn mavi() -> Color32 {
    ton::renk(0x2F5BEA)
}
pub fn yesil() -> Color32 {
    ton::okunur(ton::renk(0x1C7D4D), kart(), 4.5)
}
pub fn kirmizi() -> Color32 {
    ton::renk(0xD4351C)
}
pub fn kirmizi_yazi() -> Color32 {
    ton::okunur(ton::renk(0xB92C16), kart(), 4.5)
}
/// Üst çubuk: her renk seçiminde koyu kalır, üstündeki açık yazı hep okunur.
pub fn ust_cubuk() -> Color32 {
    ust_tonu(0x1D2429)
}
pub fn ust_kutu() -> Color32 {
    ust_tonu(0x323C43)
}
pub fn ust_yazi() -> Color32 {
    ton::renk(0xC6D0D5)
}
fn ust_tonu(h: u32) -> Color32 {
    if !ton::ozel() {
        return ton::renk(h);
    }
    let (l, _, _) = ton::oklab(ton::renk(h));
    let (_, c, a) = ton::oklab(ton::bakir());
    ton::oklabdan(l, (c * 0.3).min(0.045), a)
}

pub fn kisi(k: Kim) -> Color32 {
    if k == Kim::Sen { ana() } else { mavi() }
}

pub const CESITLER: [Cesit; 5] = [Cesit::Yazi, Cesit::Kod, Cesit::Tablo, Cesit::Resim, Cesit::Diger];
pub fn cesit_no(c: Cesit) -> usize {
    CESITLER.iter().position(|x| *x == c).unwrap_or(4)
}
pub fn cesit_rengi(i: usize) -> Color32 {
    ton::renk([0x1D4F63, 0x3A8FA3, 0x8CC9CF, 0xC3CED2, 0x9A8FB0][i])
}
pub fn cesit_adi(i: usize) -> &'static str {
    use corseus_ortak::dil::iki;
    [iki("Yazı", "Text"), iki("Kod", "Code"), iki("Tablo", "Tables"), iki("Resim", "Media"), iki("Diğer", "Other")][i]
}

/// Başlık ve sayı yazısı (Windows'un Bahnschrift'i).
pub fn etiket(boy: f32) -> FontId {
    FontId::new(boy, FontFamily::Name("etiket".into()))
}
pub fn kur(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let yedek = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let klasor = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()) + "\\Fonts\\";
    for (aile, dosyalar) in [
        (FontFamily::Proportional, &["segoeui.ttf"][..]),
        (FontFamily::Name("kalin".into()), &["seguisb.ttf"]),
        (FontFamily::Name("etiket".into()), &["bahnschrift.ttf", "seguisb.ttf"]),
        (FontFamily::Name("simge".into()), &["segmdl2.ttf"]),
    ] {
        let mut l = yedek.clone();
        for (i, d) in dosyalar.iter().enumerate() {
            if !f.font_data.contains_key(*d) {
                let Ok(b) = std::fs::read(format!("{klasor}{d}")) else { continue };
                let mut veri = FontData::from_owned(b);
                if *d == "bahnschrift.ttf" {
                    // Bu yazı satırın üstüne yapışık durur; ortaya indir.
                    veri.tweak.y_offset_factor = 0.11;
                }
                f.font_data.insert((*d).into(), veri);
            }
            l.insert(i.min(l.len()), (*d).into());
        }
        f.families.insert(aile, l);
    }
    ctx.set_fonts(f);
    boya(ctx);
}

/// Seçili renkleri pencereye uygular.
pub fn boya(ctx: &Context) {
    ctx.set_theme(if ton::koyu_mu() { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.style_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = zemin();
        v.window_fill = kart();
        v.window_stroke = Stroke::new(1.0_f32, cizgi());
        v.menu_rounding = Rounding::same(8.0);
        v.popup_shadow = egui::Shadow { offset: vec2(0.0, 6.0), blur: 18.0, spread: 0.0, color: Color32::from_black_alpha(46) };
        v.extreme_bg_color = if ton::koyu_mu() { zemin() } else { Color32::WHITE };
        v.override_text_color = Some(murekkep());
        v.selection.bg_fill = secili();
        v.selection.stroke = Stroke::new(1.0_f32, ana_yazi());
        v.widgets.noninteractive.weak_bg_fill = zemin();
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.rounding = Rounding::same(6.0);
            w.bg_stroke = Stroke::new(1.0_f32, cizgi());
            w.expansion = 0.0;
        }
        for (w, t) in [(&mut v.widgets.inactive, 0.35), (&mut v.widgets.hovered, 0.55), (&mut v.widgets.active, 0.75)] {
            w.bg_fill = ara(kart(), murekkep(), t);
            w.fg_stroke = Stroke::new(1.0_f32, ara(kart(), murekkep(), t));
        }
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ana_yazi());
        v.text_cursor.stroke = Stroke::new(2.0_f32, ana_yazi());
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.5;
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.animation_time = 0.16;
    });
}
pub fn kisalt(p: &Painter, metin: &str, font: FontId, renk: Color32, en: f32) -> Arc<Galley> {
    let mut j = LayoutJob::simple_singleline(metin.replace(['\n', '\r'], " "), font, renk);
    j.wrap = egui::text::TextWrapping { max_width: en.max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    p.layout_job(j)
}

/// Tek satır yazı; sığmazsa sonu … olur. Yazının sağ ucunu döner.
pub fn satir(p: &Painter, sol_orta: Pos2, metin: &str, font: FontId, renk: Color32, en: f32) -> f32 {
    let g = kisalt(p, metin, font, renk, en);
    let k = sol_orta - vec2(0.0, g.size().y / 2.0);
    let s = k.x + g.size().x;
    p.galley(k, g, renk);
    s
}

/// Dosya adını ortadan kısaltır; uzantısı hep görünür.
pub fn ad_satiri(p: &Painter, sol_orta: Pos2, ad: &str, font: FontId, renk: Color32, en: f32) {
    let g = p.layout_no_wrap(ad.into(), font.clone(), renk);
    if g.size().x <= en {
        p.galley(sol_orta - vec2(0.0, g.size().y / 2.0), g, renk);
        return;
    }
    let h: Vec<char> = ad.chars().collect();
    let son: String = h[h.len().saturating_sub(9)..].iter().collect();
    let sg = p.layout_no_wrap(son, font.clone(), renk);
    let bas: String = h[..h.len().saturating_sub(9)].iter().collect();
    let x = satir(p, sol_orta, &bas, font, renk, en - sg.size().x);
    p.galley(pos2(x, sol_orta.y - sg.size().y / 2.0), sg, renk);
}

pub fn ipucu(r: Response, m: impl Into<egui::WidgetText>) -> Response {
    if r.ctx.style().interaction.tooltip_delay > 1.0e5 {
        r
    } else {
        r.on_hover_text(m)
    }
}

pub fn sicak(ui: &Ui, r: &Response) -> f32 {
    ui.ctx().animate_bool_with_time(r.id.with("s"), r.hovered() || r.has_focus(), 0.14)
}

pub fn odak(ui: &Ui, r: &Response, k: Rect, y: f32) {
    if r.has_focus() {
        ui.painter().rect_stroke(k.expand(2.0), y + 2.0, Stroke::new(2.0_f32, ana_yazi().gamma_multiply(0.55)));
    }
}


#[derive(Clone, Copy, PartialEq)]
pub enum Tur {
    Ana,
    Sade,
    Uyari,
}

pub fn dugme(ui: &mut Ui, simge: &str, metin: &str, tur: Tur, boy: f32) -> Response {
    let font = kalin(14.0);
    let g = ui.painter().layout_no_wrap(metin.into(), font.clone(), Color32::WHITE);
    let ik = if simge.is_empty() { 0.0 } else { 21.0 };
    let (k, r) = ui.allocate_exact_size(vec2(g.size().x + ik + 28.0, boy), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), metin));
    let h = sicak(ui, &r);
    let bas = r.is_pointer_button_down_on() as u8 as f32;
    let dolu = |c: Color32| (ara(c, ton::ustunde(c), 0.12 * h), ton::ustunde(c), Color32::TRANSPARENT);
    let (zemin, yazi, cizgi) = match tur {
        Tur::Ana => dolu(ana()),
        Tur::Uyari => dolu(kirmizi()),
        Tur::Sade => (ara(kart(), yatak(), h), murekkep(), ara(cizgi(), ana_yazi(), h * 0.6)),
    };
    let k2 = k.translate(vec2(0.0, bas));
    let p = ui.painter();
    p.rect(k2, 8.0, zemin, Stroke::new(1.0_f32, cizgi));
    let x = k2.center().x - (g.size().x + ik) / 2.0;
    if ik > 0.0 {
        p.text(pos2(x + 7.0, k2.center().y), Align2::CENTER_CENTER, simge, simge_yazi(14.0), yazi);
    }
    p.text(pos2(x + ik, k2.center().y), Align2::LEFT_CENTER, metin, font, yazi);
    odak(ui, &r, k2, 8.0);
    r
}

pub fn ikon_dugme(ui: &mut Ui, simge: &str, ad: &str, boy: f32, renk: Color32) -> Response {
    let (k, r) = ui.allocate_exact_size(vec2(boy, boy), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), ad));
    let h = sicak(ui, &r);
    ui.painter().rect_filled(k, 7.0, renk.gamma_multiply(0.14 * h));
    ui.painter().text(k.center(), Align2::CENTER_CENTER, simge, simge_yazi(boy * 0.46), renk);
    odak(ui, &r, k, 7.0);
    ipucu(r, ad)
}

/// Açılan küçük menünün satırı.
pub fn menu_satiri(ui: &mut Ui, simge: &str, metin: &str, renk: Color32) -> Response {
    let (k, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), metin));
    let h = sicak(ui, &r);
    let p = ui.painter();
    p.rect_filled(k, 6.0, yatak().gamma_multiply(h));
    p.text(pos2(k.left() + 18.0, k.center().y), Align2::CENTER_CENTER, simge, simge_yazi(14.0), renk);
    satir(p, pos2(k.left() + 36.0, k.center().y), metin, yazi(14.0), renk, k.width() - 42.0);
    // Klavye ve erişilebilirlik tıklaması da menüyü kapatsın.
    if r.clicked() {
        ui.memory_mut(|m| m.close_popup());
    }
    r
}

/// Yan yana seçenekler; seçilen değişirse numarasını döner.
pub fn secenek(ui: &mut Ui, k: Rect, ad: &str, metinler: &[&str], secili: usize) -> Option<usize> {
    let p = ui.painter().clone();
    p.rect_filled(k, 8.0, yatak());
    let en = (k.width() - 6.0) / metinler.len() as f32;
    let t = ui.ctx().animate_value_with_time(ui.id().with((ad, "yer")), secili as f32, 0.16);
    p.rect_filled(Rect::from_min_size(pos2(k.left() + 3.0 + en * t, k.top() + 3.0), vec2(en, k.height() - 6.0)), 6.0, ana());
    let mut c = None;
    for (i, m) in metinler.iter().enumerate() {
        let q = Rect::from_min_size(pos2(k.left() + 3.0 + en * i as f32, k.top() + 3.0), vec2(en, k.height() - 6.0));
        let r = ui.interact(q, ui.id().with((ad, i)), Sense::click());
        r.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, i == secili, *m));
        let h = sicak(ui, &r);
        let yakin = (1.0 - (t - i as f32).abs()).clamp(0.0, 1.0);
        p.text(q.center(), Align2::CENTER_CENTER, *m, kalin(13.5), ara(ara(sonuk(), murekkep(), h), ana_ustu(), yakin));
        odak(ui, &r, q.shrink(3.0), 5.0);
        if r.clicked() {
            c = Some(i);
        }
    }
    c
}

/// Açma kapama satırı: solda ad ve kısa açıklama, sağda anahtar. Değişince yeni hâlini döner.
pub fn anahtar(ui: &mut Ui, metin: &str, alt: &str, acik: bool) -> Option<bool> {
    let (k, r) = ui.allocate_exact_size(vec2(ui.available_width(), if alt.is_empty() { 36.0 } else { 50.0 }), Sense::click());
    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, acik, metin));
    let h = sicak(ui, &r);
    let t = ui.ctx().animate_bool_with_time(r.id.with("t"), acik, 0.14);
    let p = ui.painter();
    p.rect_filled(k, 7.0, yatak().gamma_multiply(h * 0.6));
    let (x, en) = (k.left() + 8.0, k.width() - 76.0);
    if alt.is_empty() {
        satir(p, pos2(x, k.center().y), metin, yazi(14.0), murekkep(), en);
    } else {
        satir(p, pos2(x, k.top() + 16.0), metin, yazi(14.0), murekkep(), en);
        satir(p, pos2(x, k.top() + 35.0), alt, yazi(12.5), sonuk(), en);
    }
    let q = Rect::from_center_size(pos2(k.right() - 29.0, k.center().y), vec2(42.0, 22.0));
    p.rect_filled(q, 11.0, ara(ara(kart(), murekkep(), 0.32), ana(), t));
    p.circle_filled(pos2(q.left() + 11.0 + 20.0 * t, q.center().y), 8.0, ara(kart(), ana_ustu(), t));
    odak(ui, &r, k, 7.0);
    r.clicked().then_some(!acik)
}

/// Kesik çizgili bırakma çerçevesi.
pub fn kesik(p: &Painter, k: Rect, renk: Color32, kalin: f32) {
    let k = k.shrink(1.0);
    let v = [k.left_top(), k.right_top(), k.right_bottom(), k.left_bottom(), k.left_top()];
    p.extend(egui::Shape::dashed_line(&v, Stroke::new(kalin, renk), 9.0, 6.0));
}

/// Kimin yaptığını gösteren küçük etiket. Genişliğini döner.
pub fn rozet(p: &Painter, sol_orta: Pos2, k: Kim) -> f32 {
    let c = kisi(k);
    let g = p.layout_no_wrap(k.ad().into(), kalin(12.0), ton::ustunde(c));
    let q = Rect::from_min_size(sol_orta - vec2(0.0, 10.0), vec2(g.size().x + 14.0, 20.0));
    p.rect_filled(q, 5.0, c);
    p.galley(q.center() - g.size() / 2.0, g, Color32::WHITE);
    q.width()
}

/// Çizimi verilen dikdörtgende yapan çocuk alan.
pub fn alan<R>(ui: &mut Ui, ad: &str, k: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    let mut u = ui.new_child(egui::UiBuilder::new().id_salt(ad).max_rect(k));
    u.set_clip_rect(k.expand(3.0).intersect(ui.clip_rect()));
    f(&mut u)
}
/// Ortada küçük pencere. Dışarı tıklamak ve Esc vazgeçer; `ic` true dönerse kapanır.
pub fn pencerecik<R>(ctx: &Context, id: &str, en: f32, ic: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let e = ctx.screen_rect();
    let ort = egui::Area::new(Id::new((id, "ortu"))).order(Order::Middle).fixed_pos(e.min).show(ctx, |ui| {
        let r = ui.allocate_rect(e, Sense::click());
        ui.painter().rect_filled(e, 0.0, if ton::koyu_mu() { Color32::from_black_alpha(150) } else { Color32::from_rgba_unmultiplied(20, 27, 32, 120) });
        r.clicked()
    });
    let r = egui::Area::new(Id::new(id)).order(Order::Foreground).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
        egui::Frame::none()
            .fill(kart())
            .rounding(10.0)
            .inner_margin(Margin::same(24.0))
            .shadow(egui::Shadow { offset: vec2(0.0, 10.0), blur: 34.0, spread: 0.0, color: Color32::from_black_alpha(80) })
            .show(ui, |ui| {
                ui.set_width(en);
                ic(ui)
            })
            .inner
    });
    (r.inner, ort.inner || ctx.input(|i| i.key_pressed(egui::Key::Escape)))
}


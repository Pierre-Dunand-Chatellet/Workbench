use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, Ui, Vec2};

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub const BG: Color32 = c(0xEE, 0xF0, 0xF3);
pub const CARD: Color32 = c(0xFF, 0xFF, 0xFF);
pub const LINE: Color32 = c(0xCF, 0xD3, 0xDA);
pub const SOFT: Color32 = c(0xE4, 0xE7, 0xEC);
pub const SOFT_LINE: Color32 = c(0xD6, 0xDA, 0xE1);
pub const ACCENT: Color32 = c(0x2D, 0x6C, 0xDF);
pub const ACCENT_DARK: Color32 = c(0x1F, 0x4F, 0xB0);
pub const ACCENT_PALE: Color32 = c(0xDD, 0xE8, 0xFB);
pub const TXT: Color32 = c(0x15, 0x17, 0x1C);
pub const TXT2: Color32 = c(0x3A, 0x3F, 0x48);
pub const MUTED: Color32 = c(0x5A, 0x5F, 0x6A);
pub const VERT: Color32 = c(0x2F, 0x6B, 0x45);
pub const VERT_PALE: Color32 = c(0xD5, 0xE6, 0xDA);
pub const PECHE: Color32 = c(0xEF, 0xDC, 0xCB);
pub const PECHE_LINE: Color32 = c(0xE2, 0xC9, 0xB1);
pub const BRUN: Color32 = c(0x8A, 0x5A, 0x2E);
pub const ROUGE_PALE: Color32 = c(0xF1, 0xD9, 0xD4);
pub const ROUGE: Color32 = c(0x9C, 0x2F, 0x2F);
pub const ROUGE_TXT: Color32 = c(0x7E, 0x25, 0x25);
pub const AMBRE_PALE: Color32 = c(0xF0, 0xE2, 0xB8);
pub const AMBRE: Color32 = c(0x7A, 0x5A, 0x0E);
pub const ARDOISE_PALE: Color32 = c(0xDC, 0xDD, 0xE3);
pub const ARDOISE: Color32 = c(0x45, 0x4B, 0x66);
pub const TIRET: Color32 = c(0xA9, 0xAE, 0xB8);
pub const DAMIER: Color32 = c(0xE1, 0xE4, 0xE9);
pub const BLANC: Color32 = Color32::WHITE;

pub const REGLAGES: f32 = 290.0;

pub fn polices(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let mut ajouter = |nom: &str, octets: Vec<u8>| {
        f.font_data.insert(nom.into(), std::sync::Arc::new(egui::FontData::from_owned(octets)));
    };
    ajouter("texte", include_bytes!("../assets/fonts/SchibstedGrotesk-Regular.ttf").to_vec());
    ajouter("texte-gras", include_bytes!("../assets/fonts/SchibstedGrotesk-Bold.ttf").to_vec());
    ajouter("titre", include_bytes!("../assets/fonts/SchibstedGrotesk-ExtraBold.ttf").to_vec());
    ajouter("mono", include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf").to_vec());
    let mut secours = Vec::new();
    for (nom, fichier) in [("segoe", "segoeui.ttf"), ("segoe-gras", "segoeuib.ttf"), ("symboles", "seguisym.ttf")] {
        if let Ok(octets) = std::fs::read(format!(r"C:\Windows\Fonts\{fichier}")) {
            ajouter(nom, octets);
            secours.push(nom.to_string());
        }
    }
    let avec = |premieres: &[&str], gras: bool| -> Vec<String> {
        let ordre = if gras { ["segoe-gras", "segoe", "symboles"] } else { ["segoe", "segoe-gras", "symboles"] };
        premieres.iter().map(|s| s.to_string()).chain(ordre.iter().filter(|s| secours.iter().any(|x| x == *s)).map(|s| s.to_string())).collect()
    };
    f.families.insert(FontFamily::Proportional, avec(&["texte"], false));
    f.families.insert(FontFamily::Monospace, avec(&["mono"], false));
    f.families.insert(FontFamily::Name("gras".into()), avec(&["texte-gras"], true));
    f.families.insert(FontFamily::Name("titre".into()), avec(&["titre", "texte-gras"], true));
    ctx.set_fonts(f);
}

pub fn theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = 12.into();
    v.extreme_bg_color = CARD;
    v.override_text_color = Some(TXT);
    v.selection.bg_fill = ACCENT_PALE;
    v.selection.stroke = Stroke::new(1.0, ACCENT_DARK);
    v.hyperlink_color = ACCENT;
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = 6.into();
        w.fg_stroke.color = TXT;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, SOFT_LINE);
    v.widgets.inactive.bg_fill = SOFT_LINE;
    v.widgets.inactive.weak_bg_fill = SOFT;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.hovered.bg_fill = TIRET;
    v.widgets.hovered.weak_bg_fill = SOFT_LINE;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.bg_fill = ACCENT;
    v.widgets.active.weak_bg_fill = SOFT_LINE;
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_DARK);
    v.widgets.open.weak_bg_fill = SOFT_LINE;
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.slider_width = 200.0;
        s.spacing.scroll.bar_width = 10.0;
        s.spacing.scroll.floating = false;
        s.spacing.scroll.foreground_color = false;
        s.interaction.selectable_labels = false;
        for (style, font) in s.text_styles.iter_mut() {
            font.size = match style {
                egui::TextStyle::Small => 11.5,
                egui::TextStyle::Heading => 20.0,
                _ => 13.5,
            };
        }
    });
}

pub fn t(s: impl Into<String>, taille: f32, couleur: Color32) -> RichText {
    RichText::new(s).size(taille).color(couleur)
}
pub fn gras(s: impl Into<String>, taille: f32, couleur: Color32) -> RichText {
    RichText::new(s).font(police_gras(taille)).color(couleur)
}
pub fn mono(s: impl Into<String>, taille: f32, couleur: Color32) -> RichText {
    RichText::new(s).font(FontId::monospace(taille)).color(couleur)
}
pub fn titre(s: &str, taille: f32) -> RichText {
    RichText::new(s).font(FontId::new(taille, FontFamily::Name("titre".into()))).color(TXT)
}
pub fn police_gras(taille: f32) -> FontId {
    FontId::new(taille, FontFamily::Name("gras".into()))
}

pub fn carte<R>(ui: &mut Ui, fond: Color32, bordure: Color32, contenu: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(fond)
        .stroke(Stroke::new(1.0, bordure))
        .corner_radius(12)
        .inner_margin(14.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contenu(ui)
        })
        .inner
}

#[derive(Clone, Copy, PartialEq)]
pub enum Bouton {
    Primaire,
    Normal,
    Peche,
}

pub fn bouton(ui: &mut Ui, texte: &str, genre: Bouton, petit: bool, large: bool) -> Response {
    let actif = ui.is_enabled();
    let (fond, encre, filet) = match genre {
        _ if !actif => (SOFT_LINE, MUTED, Stroke::NONE),
        Bouton::Primaire => (ACCENT, BLANC, Stroke::NONE),
        Bouton::Normal => (SOFT, TXT, Stroke::new(1.0, LINE)),
        Bouton::Peche => (PECHE, BRUN, Stroke::new(1.0, PECHE_LINE)),
    };
    let r = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = if petit { vec2(12.0, 7.0) } else { vec2(18.0, 11.0) };
            let mut b = egui::Button::new(gras(texte, if petit { 13.5 } else { 15.0 }, encre)).fill(fond).stroke(filet).corner_radius(8);
            if large {
                b = b.min_size(vec2(ui.available_width(), 0.0));
            }
            ui.add(b)
        })
        .inner;
    if actif && r.hovered() {
        ui.painter().rect_filled(r.rect, 8, if genre == Bouton::Primaire { Color32::from_black_alpha(40) } else { Color32::from_black_alpha(14) });
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn curseur(ui: &mut Ui, valeur: &mut f32, bornes: std::ops::RangeInclusive<f32>, pas: f64) -> Response {
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.selection.bg_fill = ACCENT;
        v.slider_trailing_fill = true;
        v.widgets.inactive.bg_fill = SOFT_LINE;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.fg_stroke = Stroke::new(2.0, ACCENT);
        }
        ui.spacing_mut().slider_width = ui.available_width();
        ui.add(egui::Slider::new(valeur, bornes).show_value(false).step_by(pas))
    })
    .inner
}

pub fn icone(ui: &mut Ui, glyphe: &str, fond: Color32, encre: Color32, cote: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(cote), Sense::hover());
    icone_dans(ui, rect, glyphe, fond, encre);
    r
}
pub fn icone_dans(ui: &Ui, rect: Rect, glyphe: &str, fond: Color32, encre: Color32) {
    ui.painter().rect_filled(rect, rect.width() * 0.24, fond);
    picto(ui.painter(), rect.shrink(rect.width() * 0.2), glyphe, encre);
}

pub fn picto(p: &egui::Painter, r: Rect, glyphe: &str, encre: Color32) {
    let k = r.width() / 36.0;
    let at = |x: f32, y: f32| pos2(r.left() + x * k, r.top() + y * k);
    let s = Stroke::new((2.6 * k).max(1.4), encre);
    let ligne = |pts: &[(f32, f32)]| p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), s));
    let cadre = |x: f32, y: f32, w: f32, h: f32| p.rect_stroke(Rect::from_min_max(at(x, y), at(x + w, y + h)), 2.0 * k, s, StrokeKind::Middle);
    match glyphe {
        "⇄" => {
            ligne(&[(6.0, 12.0), (28.0, 12.0)]);
            ligne(&[(22.0, 6.0), (28.0, 12.0), (22.0, 18.0)]);
            ligne(&[(30.0, 24.0), (8.0, 24.0)]);
            ligne(&[(14.0, 18.0), (8.0, 24.0), (14.0, 30.0)]);
        }
        "✂" => {
            p.circle_stroke(at(11.0, 11.0), 5.5 * k, s);
            p.circle_stroke(at(11.0, 25.0), 5.5 * k, s);
            ligne(&[(15.5, 14.0), (31.0, 28.0)]);
            ligne(&[(15.5, 22.0), (31.0, 8.0)]);
        }
        "⤡" => {
            ligne(&[(6.0, 30.0), (6.0, 6.0), (30.0, 6.0)]);
            ligne(&[(14.0, 22.0), (30.0, 6.0)]);
            ligne(&[(22.0, 6.0), (30.0, 6.0), (30.0, 14.0)]);
        }
        "◫" => {
            ligne(&[(8.0, 6.0), (8.0, 30.0)]);
            ligne(&[(28.0, 6.0), (28.0, 30.0)]);
            ligne(&[(8.0, 18.0), (28.0, 18.0)]);
        }
        "▤" => {
            cadre(6.0, 8.0, 24.0, 22.0);
            ligne(&[(6.0, 14.0), (30.0, 14.0)]);
            ligne(&[(15.0, 20.0), (21.0, 20.0)]);
        }
        "⛨" => {
            ligne(&[(18.0, 4.0), (30.0, 9.0), (30.0, 18.0), (26.0, 26.0), (18.0, 32.0), (10.0, 26.0), (6.0, 18.0), (6.0, 9.0), (18.0, 4.0)]);
        }
        "▦" => {
            cadre(6.0, 6.0, 9.0, 9.0);
            cadre(21.0, 6.0, 9.0, 9.0);
            cadre(6.0, 21.0, 9.0, 9.0);
            cadre(21.0, 21.0, 9.0, 9.0);
        }
        "✱" => {
            cadre(8.0, 16.0, 20.0, 14.0);
            ligne(&[(12.0, 16.0), (12.0, 11.0), (14.0, 7.0), (18.0, 5.0), (22.0, 7.0), (24.0, 11.0), (24.0, 16.0)]);
        }
        "#" => {
            ligne(&[(14.0, 6.0), (11.0, 30.0)]);
            ligne(&[(25.0, 6.0), (22.0, 30.0)]);
            ligne(&[(6.0, 13.0), (30.0, 13.0)]);
            ligne(&[(5.0, 23.0), (29.0, 23.0)]);
        }
        autre => {
            p.text(r.center(), Align2::CENTER_CENTER, autre, FontId::proportional(r.width() * 0.6), encre);
        }
    }
}

pub fn pointilles(ui: &Ui, r: Rect, trait_: Stroke, plein: f32, vide: f32) {
    let coins = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    ui.painter().extend(Shape::dashed_line(&coins, trait_, plein, vide));
}

pub fn zone_depot(ui: &mut Ui, titre_: &str, sous: &str, puces: &[(&str, Color32, Color32, Color32)]) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 176.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 16, if r.hovered() { CARD } else { Color32::from_white_alpha(140) });
    pointilles(ui, rect.shrink(2.0), Stroke::new(2.0, if r.hovered() { ACCENT } else { TIRET }), 7.0, 5.0);
    let cx = rect.center().x;
    let haut = rect.top();
    p.circle_filled(pos2(cx, haut + 44.0), 22.0, ACCENT_PALE);
    let fleche = Stroke::new(2.6, ACCENT);
    p.line_segment([pos2(cx, haut + 54.0), pos2(cx, haut + 35.0)], fleche);
    p.line_segment([pos2(cx - 8.0, haut + 43.0), pos2(cx, haut + 34.0)], fleche);
    p.line_segment([pos2(cx + 8.0, haut + 43.0), pos2(cx, haut + 34.0)], fleche);
    p.text(pos2(cx, haut + 88.0), Align2::CENTER_CENTER, titre_, police_gras(19.0), TXT);
    p.text(pos2(cx, haut + 112.0), Align2::CENTER_CENTER, sous, FontId::proportional(13.0), MUTED);
    let police = FontId::monospace(10.5);
    let textes: Vec<_> = puces.iter().map(|(txt, encre, ..)| p.layout_no_wrap(txt.to_string(), police.clone(), *encre)).collect();
    let largeurs: Vec<f32> = textes.iter().map(|g| g.size().x + 22.0).collect();
    let mut x = cx - (largeurs.iter().sum::<f32>() + 8.0 * (puces.len().max(1) - 1) as f32) / 2.0;
    for ((g, larg), (_, encre, fond, bord)) in textes.into_iter().zip(&largeurs).zip(puces) {
        let puce = Rect::from_min_size(pos2(x, haut + 134.0), vec2(*larg, 24.0));
        p.rect(puce, 6, *fond, Stroke::new(1.0, *bord), StrokeKind::Inside);
        p.galley(puce.center() - g.size() / 2.0, g, *encre);
        x += larg + 8.0;
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn arc(centre: Pos2, rayon: f32, depart: f32, etendue: f32) -> Vec<Pos2> {
    let n = ((etendue.abs() * 24.0) as usize).max(2);
    (0..=n).map(|i| depart + etendue * i as f32 / n as f32).map(|a| centre + vec2(a.cos(), a.sin()) * rayon).collect()
}

pub fn anneau(ui: &mut Ui, frac: f32, temps: f64) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(66.0), Sense::hover());
    let (p, centre, rayon) = (ui.painter(), rect.center(), 27.0);
    p.circle_stroke(centre, rayon, Stroke::new(5.0, SOFT_LINE));
    if frac > 0.0 {
        p.add(Shape::line(arc(centre, rayon, -FRAC_PI_2, TAU * frac.min(1.0)), Stroke::new(5.0, ACCENT)));
    }
    let angle = (temps as f32 * 3.2) % TAU;
    p.add(Shape::line(arc(centre, rayon, angle, 0.45), Stroke::new(5.0, if frac > 0.0 { ACCENT_PALE } else { ACCENT })));
    p.text(centre, Align2::CENTER_CENTER, format!("{} %", (frac * 100.0) as u32), police_gras(13.0), TXT);
}

pub fn jauge(ui: &mut Ui, frac: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, SOFT_LINE);
    if frac > 0.0 {
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2((rect.width() * frac.min(1.0)).max(4.0), 6.0)), 0, ACCENT);
    }
}

pub fn texture_damier(ctx: &egui::Context) -> TextureHandle {
    let im = egui::ColorImage::new([2, 2], vec![BLANC, DAMIER, DAMIER, BLANC]);
    let options = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Nearest, wrap_mode: egui::TextureWrapMode::Repeat, mipmap_mode: None };
    ctx.load_texture("damier", im, options)
}

pub fn image_sur_damier(ui: &Ui, damier: &TextureHandle, tex: &TextureHandle, rect: Rect) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(rect.width() / 22.0, rect.height() / 22.0));
    ui.painter().image(damier.id(), rect, uv, BLANC);
    ui.painter().image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), BLANC);
}

pub fn caler(taille: Vec2, boite: Vec2) -> Vec2 {
    let k = (boite.x / taille.x).min(boite.y / taille.y).min(1.0);
    vec2((taille.x * k).max(1.0), (taille.y * k).max(1.0))
}

pub fn etiquette(ui: &Ui, pos: Pos2, ancre: Align2, texte: &str, encre: Color32) {
    let g = ui.painter().layout_no_wrap(texte.to_string(), FontId::monospace(11.5), encre);
    let r = ancre.anchor_size(pos, g.size() + vec2(14.0, 8.0));
    ui.painter().rect_filled(r, 0, BLANC);
    ui.painter().galley(r.min + vec2(7.0, 4.0), g, encre);
}

pub fn cadre_chemin(ui: &mut Ui, texte: &str, encre: Color32) {
    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, SOFT_LINE)).inner_margin(vec2(8.0, 6.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(mono(texte, 11.5, encre)).wrap_mode(egui::TextWrapMode::Wrap));
    });
}

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, Ui, Vec2};

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub const BG: Color32 = c(0xF2, 0xF5, 0xF4);
pub const CARD: Color32 = c(0xFF, 0xFF, 0xFF);
pub const LINE: Color32 = c(0xC4, 0xCC, 0xCA);
pub const SOFT: Color32 = c(0xE6, 0xEB, 0xEA);
pub const SOFT_LINE: Color32 = c(0xD5, 0xDC, 0xDA);
pub const ACCENT: Color32 = c(0xD8, 0x32, 0x1C);
pub const ACCENT_DARK: Color32 = c(0xB3, 0x27, 0x14);
pub const ACCENT_PALE: Color32 = c(0xFA, 0xDF, 0xD9);
pub const TXT: Color32 = c(0x1B, 0x1E, 0x20);
pub const TXT2: Color32 = c(0x36, 0x3D, 0x40);
pub const MUTED: Color32 = c(0x4B, 0x53, 0x56);
pub const VERT: Color32 = c(0x1F, 0x62, 0x3D);
pub const VERT_PALE: Color32 = c(0xD3, 0xE8, 0xDA);
pub const ROUGE_PALE: Color32 = c(0xFA, 0xDF, 0xD9);
pub const ROUGE: Color32 = c(0xA3, 0x22, 0x10);
pub const AMBRE_PALE: Color32 = c(0xF3, 0xE4, 0xB6);
pub const AMBRE: Color32 = c(0x6E, 0x4F, 0x08);
pub const TIRET: Color32 = c(0x93, 0x9D, 0x9B);
pub const DAMIER: Color32 = c(0xDE, 0xE4, 0xE2);
pub const BLANC: Color32 = Color32::WHITE;

pub const NUIT: Color32 = c(0x1B, 0x1E, 0x20);
pub const NUIT2: Color32 = c(0x30, 0x35, 0x38);
pub const NUIT3: Color32 = c(0x43, 0x4A, 0x4E);
pub const CRAIE: Color32 = c(0xEC, 0xEE, 0xEE);
pub const CRAIE2: Color32 = c(0xB4, 0xBA, 0xBC);
pub const ROUGE_NUIT: Color32 = c(0xFF, 0x9C, 0x8B);

pub const REGLAGES: f32 = 290.0;

pub fn polices(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let mut ajouter = |nom: &str, octets: Vec<u8>| {
        f.font_data.insert(nom.into(), std::sync::Arc::new(egui::FontData::from_owned(octets)));
    };
    ajouter("texte", include_bytes!("../assets/fonts/SchibstedGrotesk-Regular.ttf").to_vec());
    ajouter("texte-gras", include_bytes!("../assets/fonts/SchibstedGrotesk-Bold.ttf").to_vec());
    ajouter("titre", include_bytes!("../assets/fonts/SchibstedGrotesk-ExtraBold.ttf").to_vec());
    ajouter("arial", std::fs::read(r"C:\Windows\Fonts\arial.ttf").unwrap_or_else(|_| include_bytes!("../assets/fonts/SchibstedGrotesk-Regular.ttf").to_vec()));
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
    f.families.insert(FontFamily::Name("helvetica".into()), avec(&["arial"], false));
    ctx.set_fonts(f);
}

pub fn theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = 12.into();
    v.extreme_bg_color = BG;
    v.text_edit_bg_color = Some(CARD);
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
        s.spacing.scroll.fade.strength = 0.0;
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

pub fn sombre(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.dark_mode = true;
    v.override_text_color = Some(CRAIE);
    v.extreme_bg_color = NUIT;
    v.text_edit_bg_color = Some(NUIT2);
    v.selection.bg_fill = ACCENT_DARK;
    v.selection.stroke = Stroke::new(1.5, CRAIE);
    v.weak_text_color = Some(CRAIE2);
    v.window_fill = NUIT;
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.fg_stroke.color = CRAIE;
        w.bg_fill = NUIT3;
        w.weak_bg_fill = NUIT2;
        w.bg_stroke = Stroke::new(1.0, c(0x7A, 0x83, 0x87));
    }
    v.widgets.hovered.weak_bg_fill = NUIT3;
    v.widgets.active.weak_bg_fill = NUIT3;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, NUIT3);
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
    Sombre,
    Choisi,
}

pub fn bouton(ui: &mut Ui, texte: &str, genre: Bouton, petit: bool, large: bool) -> Response {
    let actif = ui.is_enabled();
    let nuit = ui.visuals().dark_mode;
    let (fond, encre, filet) = match genre {
        _ if !actif => (if nuit { NUIT2 } else { SOFT_LINE }, if nuit { c(0x9A, 0xA2, 0xA5) } else { MUTED }, Stroke::NONE),
        Bouton::Primaire => (ACCENT, BLANC, Stroke::NONE),
        Bouton::Normal => (CARD, TXT, Stroke::new(1.0, LINE)),
        Bouton::Sombre => (NUIT2, CRAIE, Stroke::NONE),
        Bouton::Choisi => (BG, TXT, Stroke::NONE),
    };
    if ui.layout().main_wrap {
        let large = ui.painter().layout_no_wrap(texte.into(), police_gras(if petit { 13.5 } else { 15.0 }), encre).size().x + if petit { 26.0 } else { 36.0 };
        if large > ui.available_size_before_wrap().x {
            ui.end_row();
        }
    }
    let r = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = if petit { vec2(13.0, 8.0) } else { vec2(18.0, 11.0) };
            let mut b = egui::Button::new(gras(texte, if petit { 13.5 } else { 15.0 }, encre)).fill(fond).stroke(filet).corner_radius(8).wrap_mode(egui::TextWrapMode::Extend);
            if large {
                b = b.min_size(vec2(ui.available_width(), 0.0));
            }
            ui.add(b)
        })
        .inner;
    if actif && r.hovered() {
        ui.painter().rect_filled(r.rect, 8, if genre == Bouton::Sombre { Color32::from_white_alpha(18) } else { Color32::from_black_alpha(if genre == Bouton::Primaire { 30 } else { 12 }) });
    }
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(2.0), 10, Stroke::new(2.0, if nuit { CRAIE } else { TXT }), StrokeKind::Outside);
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn choix<T: PartialEq + Copy>(ui: &mut Ui, valeur: &mut T, options: &[(T, &str)]) {
    ui.spacing_mut().item_spacing.x = 4.0;
    for (v, texte) in options {
        if bouton(ui, texte, if *valeur == *v { Bouton::Choisi } else { Bouton::Sombre }, true, false).clicked() {
            *valeur = *v;
        }
    }
    ui.spacing_mut().item_spacing.x = 8.0;
    ui.add_space(8.0);
}

pub fn curseur(ui: &mut Ui, valeur: &mut f32, bornes: std::ops::RangeInclusive<f32>, pas: f64) -> Response {
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.selection.bg_fill = ACCENT;
        v.slider_trailing_fill = true;
        v.widgets.inactive.bg_fill = if v.dark_mode { NUIT3 } else { LINE };
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.fg_stroke = Stroke::new(2.0, ACCENT);
            w.bg_stroke = Stroke::new(1.0, ACCENT);
        }
        ui.spacing_mut().slider_width = ui.available_width();
        ui.add(egui::Slider::new(valeur, bornes).show_value(false).step_by(pas))
    })
    .inner
}

pub fn trace(chemin: &str) -> Vec<Vec<Pos2>> {
    let mut jetons: Vec<(char, Vec<f32>)> = Vec::new();
    let mut nombre = String::new();
    let finir = |nombre: &mut String, jetons: &mut Vec<(char, Vec<f32>)>| {
        if let (Ok(v), Some(j)) = (nombre.parse(), jetons.last_mut()) {
            j.1.push(v);
        }
        nombre.clear();
    };
    for c in chemin.chars() {
        let coupe = c.is_ascii_alphabetic() || c == ' ' || c == ',' || c == '-' || (c == '.' && nombre.contains('.'));
        if coupe {
            finir(&mut nombre, &mut jetons);
        }
        if c.is_ascii_alphabetic() {
            jetons.push((c, vec![]));
        } else if c != ' ' && c != ',' {
            nombre.push(c);
        }
    }
    finir(&mut nombre, &mut jetons);
    let mut lignes: Vec<Vec<Pos2>> = Vec::new();
    let (mut ici, mut poignee) = (pos2(0.0, 0.0), pos2(0.0, 0.0));
    for (commande, n) in jetons {
        let relatif = commande.is_ascii_lowercase();
        let pas = match commande.to_ascii_lowercase() {
            'h' | 'v' => 1,
            's' => 4,
            'c' => 6,
            'z' => {
                if let Some(l) = lignes.last_mut() {
                    l.push(l[0]);
                    ici = l[0];
                }
                continue;
            }
            _ => 2,
        };
        for (k, v) in n.chunks_exact(pas).enumerate() {
            let base = if relatif { ici.to_vec2() } else { Vec2::ZERO };
            let p = |i: usize| pos2(v[i], v[i + 1]) + base;
            match commande.to_ascii_lowercase() {
                'm' if k == 0 => {
                    ici = p(0);
                    lignes.push(vec![ici]);
                    continue;
                }
                'h' => ici.x = v[0] + base.x,
                'v' => ici.y = v[0] + base.y,
                'c' | 's' => {
                    let (a, b, z) = if pas == 6 { (p(0), p(2), p(4)) } else { (ici + (ici - poignee), p(0), p(2)) };
                    let d = ici;
                    if let Some(l) = lignes.last_mut() {
                        l.extend((1..=12).map(|i| i as f32 / 12.0).map(|t| {
                            let u = 1.0 - t;
                            (d.to_vec2() * u * u * u + a.to_vec2() * 3.0 * u * u * t + b.to_vec2() * 3.0 * u * t * t + z.to_vec2() * t * t * t).to_pos2()
                        }));
                    }
                    (ici, poignee) = (z, b);
                    continue;
                }
                _ => ici = p(0),
            }
            poignee = ici;
            if let Some(l) = lignes.last_mut() {
                l.push(ici);
            }
        }
    }
    lignes
}

pub fn picto(p: &egui::Painter, r: Rect, chemin: &str, encre: Color32) {
    let k = r.width() / 24.0;
    for l in trace(chemin) {
        p.add(Shape::line(l.into_iter().map(|q| r.min + q.to_vec2() * k).collect(), Stroke::new((1.7 * k).max(1.2), encre)));
    }
}
pub fn icone(ui: &mut Ui, chemin: &str, encre: Color32, cote: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(cote), Sense::hover());
    picto(ui.painter(), rect, chemin, encre);
    r
}

pub fn crayon(p: &egui::Painter, page: Rect, avance: f32) {
    let trait_ = trace("M22 14C90 2 190 4 226 16c10 60 8 190 2 262-60 14-160 14-216 4C2 200 6 70 14 8");
    let cadre = Rect::from_min_max(page.min - vec2(13.0, 12.0), page.max + vec2(13.0, 14.0));
    let points: Vec<Pos2> = trait_[0].iter().map(|q| pos2(cadre.left() + q.x / 238.0 * cadre.width(), cadre.top() + q.y / 296.0 * cadre.height())).collect();
    let n = ((points.len() as f32 * avance).ceil() as usize).clamp(2, points.len());
    p.add(Shape::line(points[..n].to_vec(), Stroke::new(4.5, ACCENT)));
    p.circle_filled(points[0], 2.2, ACCENT);
    p.circle_filled(points[n - 1], 2.2, ACCENT);
}

pub fn poser_page(p: &egui::Painter, tex: Option<&TextureHandle>, r: Rect, tour: i32) {
    p.add(egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(30) }.as_shape(r, 0));
    p.rect_filled(r, 0, BLANC);
    let Some(tex) = tex else { return };
    let uv = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
    let quart = (tour.rem_euclid(360) / 90) as usize;
    let mut m = egui::Mesh::with_texture(tex.id());
    for (i, coin) in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].into_iter().enumerate() {
        m.vertices.push(egui::epaint::Vertex { pos: coin, uv: uv[(i + 4 - quart) % 4], color: BLANC });
    }
    m.indices = vec![0, 1, 2, 0, 2, 3];
    p.add(Shape::mesh(m));
}

pub fn pointilles(ui: &Ui, r: Rect, trait_: Stroke, plein: f32, vide: f32) {
    let coins = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    ui.painter().extend(Shape::dashed_line(&coins, trait_, plein, vide));
}

pub fn zone_depot(ui: &mut Ui, titre_: &str, sous: &str, action: &str) -> bool {
    let haut = (ui.available_height() * 0.5 - 120.0).clamp(10.0, 190.0);
    ui.add_space(haut);
    ui.label(titre(titre_, 34.0));
    ui.add_space(4.0);
    ui.scope(|ui| {
        ui.set_max_width(540.0);
        ui.label(t(sous, 16.0, MUTED));
    });
    ui.add_space(12.0);
    bouton(ui, action, Bouton::Primaire, false, false).clicked()
}

pub fn coin_de_table(p: &egui::Painter, coin: Pos2) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(coin, NUIT);
    for q in arc(coin + vec2(-14.0, 14.0), 14.0, -std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2) {
        m.colored_vertex(q, NUIT);
    }
    (2..m.vertices.len() as u32).for_each(|i| m.add_triangle(0, i - 1, i));
    p.add(Shape::mesh(m));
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
    ui.painter().rect_filled(rect, 0, if ui.visuals().dark_mode { NUIT3 } else { SOFT_LINE });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chemins_svg() {
        assert_eq!(trace("M4 5h6l3 7-3 7H4z"), [vec![pos2(4.0, 5.0), pos2(10.0, 5.0), pos2(13.0, 12.0), pos2(10.0, 19.0), pos2(4.0, 19.0), pos2(4.0, 5.0)]]);
        let t = trace("M0 0c0 1 .5.5 1 1s1 1 2 0 M3-2v4");
        assert_eq!((t.len(), t[0].len(), t[0][24]), (2, 25, pos2(3.0, 1.0)));
        assert_eq!(t[1], [pos2(3.0, -2.0), pos2(3.0, 2.0)]);
    }
}

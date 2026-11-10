//! Palette, polices et briques de dessin communes à tous les panneaux.
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, Ui, Vec2};

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
// Palette : même famille que le portfolio (papier / encre / aubergine), version claire. Les
// contrastes texte sont mesurés (encre 14:1 sur le papier, texte discret 5,4:1, blanc sur
// l'aubergine 8,7:1).
pub const BG: Color32 = c(0xE7, 0xE2, 0xD7);
pub const CARD: Color32 = c(0xF3, 0xEF, 0xE6);
pub const LINE: Color32 = c(0xC4, 0xBD, 0xAC);
pub const SOFT: Color32 = c(0xEC, 0xE7, 0xDC);
pub const SOFT_LINE: Color32 = c(0xD3, 0xCC, 0xBB);
pub const ACCENT: Color32 = c(0x6B, 0x2A, 0x8F);
pub const ACCENT_DARK: Color32 = c(0x54, 0x1F, 0x72);
pub const ACCENT_PALE: Color32 = c(0xE6, 0xD6, 0xEF);
pub const TXT: Color32 = c(0x16, 0x13, 0x0F);
pub const TXT2: Color32 = c(0x4A, 0x44, 0x38);
pub const MUTED: Color32 = c(0x5F, 0x58, 0x49);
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
pub const BLEU_PALE: Color32 = c(0xD9, 0xE1, 0xEE);
pub const BLEU: Color32 = c(0x35, 0x50, 0x8C);
pub const SARCELLE_PALE: Color32 = c(0xD2, 0xE7, 0xE4);
pub const SARCELLE: Color32 = c(0x1E, 0x6A, 0x63);
pub const PRUNE_PALE: Color32 = c(0xEB, 0xD5, 0xE0);
pub const PRUNE: Color32 = c(0x8A, 0x2F, 0x5C);
pub const ARDOISE_PALE: Color32 = c(0xDC, 0xDD, 0xE3);
pub const ARDOISE: Color32 = c(0x45, 0x4B, 0x66);
pub const TIRET: Color32 = c(0xB3, 0xAB, 0x98);
pub const DAMIER: Color32 = c(0xDD, 0xD7, 0xC9);
pub const BLANC: Color32 = Color32::WHITE;

/// Largeur de la colonne de réglages à droite.
pub const REGLAGES: f32 = 290.0;

/// Syne, Geist et JetBrains Mono sont DANS le .exe : rien à installer ni à livrer à côté.
/// Ce sont des polices réduites aux caractères courants ; ce qui leur manque (flèches,
/// symboles des tuiles) vient de Segoe UI, présente sur tout Windows.
pub fn polices(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let mut ajouter = |nom: &str, octets: Vec<u8>| {
        f.font_data.insert(nom.into(), std::sync::Arc::new(egui::FontData::from_owned(octets)));
    };
    ajouter("geist", include_bytes!("../assets/fonts/Geist-Regular.ttf").to_vec());
    ajouter("geist-gras", include_bytes!("../assets/fonts/Geist-Bold.ttf").to_vec());
    ajouter("syne", include_bytes!("../assets/fonts/Syne-ExtraBold.ttf").to_vec());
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
    f.families.insert(FontFamily::Proportional, avec(&["geist"], false));
    f.families.insert(FontFamily::Monospace, avec(&["mono"], false));
    f.families.insert(FontFamily::Name("gras".into()), avec(&["geist-gras"], true));
    f.families.insert(FontFamily::Name("titre".into()), avec(&["syne", "geist-gras"], true));
    ctx.set_fonts(f);
}

pub fn theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = 0.into();
    v.extreme_bg_color = CARD; // fond des champs de saisie
    v.override_text_color = Some(TXT);
    v.selection.bg_fill = ACCENT_PALE;
    v.selection.stroke = Stroke::new(1.0, ACCENT_DARK);
    v.hyperlink_color = ACCENT;
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = 0.into();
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
        s.spacing.scroll.foreground_color = false; // poignée de la couleur des filets, pas de l'encre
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
/// Grands titres : Syne ExtraBold comme sur le portfolio, en capitales, et jamais sur des
/// chiffres (son « 1 » ressemble à un « I »).
pub fn titre(s: &str, taille: f32) -> RichText {
    RichText::new(s.to_uppercase()).font(FontId::new(taille, FontFamily::Name("titre".into()))).color(TXT)
}
pub fn police_gras(taille: f32) -> FontId {
    FontId::new(taille, FontFamily::Name("gras".into()))
}

/// Carte : aplat + filet, sans arrondi (le dessin de l'appli est fait de rectangles nets).
pub fn carte<R>(ui: &mut Ui, fond: Color32, bordure: Color32, contenu: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(fond)
        .stroke(Stroke::new(1.0, bordure))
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
    /// bouton pêche de la carte « médias du zip »
    Peche,
}

/// Bouton en capitales JetBrains Mono. `large` : il prend toute la largeur disponible.
pub fn bouton(ui: &mut Ui, texte: &str, genre: Bouton, petit: bool, large: bool) -> Response {
    let actif = ui.is_enabled();
    let (fond, encre, filet) = match genre {
        _ if !actif => (SOFT_LINE, MUTED, Stroke::NONE), // gris sur l'accent serait illisible
        Bouton::Primaire => (ACCENT, BLANC, Stroke::NONE),
        Bouton::Normal => (SOFT, TXT, Stroke::new(1.0, LINE)),
        Bouton::Peche => (PECHE, BRUN, Stroke::new(1.0, PECHE_LINE)),
    };
    let r = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = if petit { vec2(12.0, 7.0) } else { vec2(18.0, 11.0) };
            let mut b = egui::Button::new(mono(texte.to_uppercase(), if petit { 11.5 } else { 12.5 }, encre)).fill(fond).stroke(filet).corner_radius(0);
            if large {
                b = b.min_size(vec2(ui.available_width(), 0.0));
            }
            ui.add(b)
        })
        .inner;
    if actif && r.hovered() {
        // l'aplat choisi ne réagit pas tout seul au survol : un voile dit que le bouton répond
        ui.painter().rect_filled(r.rect, 0, if genre == Bouton::Primaire { Color32::from_black_alpha(40) } else { Color32::from_black_alpha(14) });
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Curseur aux couleurs de l'appli (piste claire, partie parcourue et poignée aubergine).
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

/// Pastille carrée arrondie avec un symbole, celle des tuiles de l'accueil.
pub fn icone(ui: &mut Ui, glyphe: &str, fond: Color32, encre: Color32, cote: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(cote), Sense::hover());
    icone_dans(ui, rect, glyphe, fond, encre);
    r
}
pub fn icone_dans(ui: &Ui, rect: Rect, glyphe: &str, fond: Color32, encre: Color32) {
    ui.painter().rect_filled(rect, 4.0, fond);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyphe, FontId::proportional(rect.width() * 0.46), encre);
}

/// Rectangle en pointillés.
pub fn pointilles(ui: &Ui, r: Rect, trait_: Stroke, plein: f32, vide: f32) {
    let coins = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    ui.painter().extend(Shape::dashed_line(&coins, trait_, plein, vide));
}

/// Zone de dépôt : cadre pointillé, flèche, titre, sous-titre et puces de formats.
/// Rend true si on a cliqué dessus (pour ouvrir la boîte « Choisir des fichiers »).
pub fn zone_depot(ui: &mut Ui, titre_: &str, sous: &str, puces: &[(&str, Color32, Color32, Color32)]) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 176.0), Sense::click());
    let p = ui.painter();
    if r.hovered() {
        p.rect_filled(rect, 0, SOFT);
    }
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
    // largeur de chaque puce d'après son texte : « ZIP » n'a pas besoin de 116 px
    let police = FontId::monospace(10.5);
    let textes: Vec<_> = puces.iter().map(|(txt, encre, ..)| p.layout_no_wrap(txt.to_string(), police.clone(), *encre)).collect();
    let largeurs: Vec<f32> = textes.iter().map(|g| g.size().x + 22.0).collect();
    let mut x = cx - (largeurs.iter().sum::<f32>() + 8.0 * (puces.len().max(1) - 1) as f32) / 2.0;
    for ((g, larg), (_, encre, fond, bord)) in textes.into_iter().zip(&largeurs).zip(puces) {
        let puce = Rect::from_min_size(pos2(x, haut + 134.0), vec2(*larg, 24.0));
        p.rect(puce, 0, *fond, Stroke::new(1.0, *bord), StrokeKind::Inside);
        p.galley(puce.center() - g.size() / 2.0, g, *encre);
        x += larg + 8.0;
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn arc(centre: Pos2, rayon: f32, depart: f32, etendue: f32) -> Vec<Pos2> {
    let n = ((etendue.abs() * 24.0) as usize).max(2);
    (0..=n).map(|i| depart + etendue * i as f32 / n as f32).map(|a| centre + vec2(a.cos(), a.sin()) * rayon).collect()
}

/// Anneau de progression. Un seul appel ffmpeg peut durer trente secondes sans donner de
/// chiffre : le petit arc qui tourne dit que ça travaille, sinon l'anneau figé à 30 % donne
/// l'impression que l'appli est plantée.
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

/// Texture de damier 2 × 2 répétée : montre la transparence derrière une image.
pub fn texture_damier(ctx: &egui::Context) -> TextureHandle {
    let im = egui::ColorImage::new([2, 2], vec![BLANC, DAMIER, DAMIER, BLANC]);
    let options = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Nearest, wrap_mode: egui::TextureWrapMode::Repeat, mipmap_mode: None };
    ctx.load_texture("damier", im, options)
}

/// Peint une image dans `rect`, sur damier (cases de 11 px).
pub fn image_sur_damier(ui: &Ui, damier: &TextureHandle, tex: &TextureHandle, rect: Rect) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(rect.width() / 22.0, rect.height() / 22.0));
    ui.painter().image(damier.id(), rect, uv, BLANC);
    ui.painter().image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), BLANC);
}

/// La plus grande taille qui tient dans `boite` sans déformer ni agrandir.
pub fn caler(taille: Vec2, boite: Vec2) -> Vec2 {
    let k = (boite.x / taille.x).min(boite.y / taille.y).min(1.0);
    vec2((taille.x * k).max(1.0), (taille.y * k).max(1.0))
}

/// Étiquette sur fond blanc posée sur un aperçu (« avant », « après », « taille d'origine »).
pub fn etiquette(ui: &Ui, pos: Pos2, ancre: Align2, texte: &str, encre: Color32) {
    let g = ui.painter().layout_no_wrap(texte.to_string(), FontId::monospace(11.5), encre);
    let r = ancre.anchor_size(pos, g.size() + vec2(14.0, 8.0));
    ui.painter().rect_filled(r, 0, BLANC);
    ui.painter().galley(r.min + vec2(7.0, 4.0), g, encre);
}

/// Chemin affiché dans un cadre (dossier de destination, dossier à analyser), sur plusieurs
/// lignes s'il est long.
pub fn cadre_chemin(ui: &mut Ui, texte: &str, encre: Color32) {
    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, SOFT_LINE)).inner_margin(vec2(8.0, 6.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(mono(texte, 11.5, encre)).wrap_mode(egui::TextWrapMode::Wrap));
    });
}

//! Les panneaux : l'accueil et un panneau par outil. Chacun se redessine entièrement à chaque
//! image ; son état (curseurs, champs, sélection) vit dans `Etats`.
use crate::convert::{self, Genre, Info, Qualite, MAX_COTE};
use crate::dessin::*;
use crate::fond::{self, Fond};
use crate::moteur::{self, libre, nom, pluriel, poids, tige};
use crate::outils::{self, Recette};
use crate::securite::{self, Defender, Gravite};
use crate::{accepte, archives, App, Modele, Outil, Produit, Tache, OUTILS};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontId, Layout, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Puces de la zone de dépôt : (texte, encre, fond, bordure).
type Puce = (&'static str, Color32, Color32, Color32);
const PUCE_ZIP: Puce = ("ZIP", BRUN, PECHE, PECHE_LINE);
const PUCES: [Puce; 4] = [("JPG · PNG · HEIC", MUTED, SOFT, SOFT_LINE), ("MP4 · MOV", MUTED, SOFT, SOFT_LINE), ("MP3 · WAV", MUTED, SOFT, SOFT_LINE), PUCE_ZIP];
const PUCES_COUPER: [Puce; 2] = [("MP4 · MOV · MKV", MUTED, SOFT, SOFT_LINE), ("MP3 · WAV · FLAC", MUTED, SOFT, SOFT_LINE)];

/// Pastille de chaque type de média (image, vidéo, son).
pub fn teinte(g: Genre) -> Color32 {
    match g {
        Genre::Image => ACCENT_PALE,
        Genre::Video => VERT_PALE,
        Genre::Son => AMBRE_PALE,
    }
}

// ------------------------------------------------------------------ états des panneaux
#[derive(Default)]
pub struct Etats {
    pub taille: EtatTaille,
    pub fond: EtatFond,
    pub couper: EtatCouper,
    pub zip: EtatZip,
    pub scan: EtatScan,
    pub qr: EtatQr,
    pub mdp: EtatMdp,
    pub emp: EtatEmp,
}

#[derive(Default)]
pub struct EtatTaille {
    /// le fichier pour lequel les champs ci-dessous valent : s'il change, on repart de 100 %
    pour: Option<PathBuf>,
    pct: f32,
    l: String,
    h: String,
    ratio: bool,
}
pub struct EtatFond {
    fond: Fond,
    adoucir: f32,
}
impl Default for EtatFond {
    fn default() -> Self {
        EtatFond { fond: Fond::Transparent, adoucir: 0.0 }
    }
}
#[derive(Default)]
pub struct EtatCouper {
    pour: Option<PathBuf>,
    debut: f32,
    fin: f32,
    precis: bool,
    /// positions des deux aperçus : mises à jour au relâchement du curseur, pas pendant qu'il glisse
    vu: (f32, f32),
}
#[derive(Default)]
pub struct EtatZip {
    ouvert: Option<PathBuf>,
    lignes: Vec<LigneZip>,
    resume: String,
    medias: usize,
    dest: PathBuf,
    selection: HashSet<usize>,
    a_archiver: Vec<PathBuf>,
    cree: PathBuf,
}
struct LigneZip {
    texte: String,
    niveau: usize,
    taille: String,
    date: String,
    /// nom du membre dans le zip ; un dossier (« photos/ ») emporte tout son contenu
    membre: String,
    attenue: bool,
    dossier: bool,
}
#[derive(Default)]
pub struct EtatScan {
    pub dossier: Option<PathBuf>,
    pub resultat: Option<securite::Resultat>,
    pub choisi: Option<usize>,
}
pub struct EtatQr {
    wifi: bool,
    texte: String,
    reseau: String,
    mdp: String,
    ouvert: bool,
    couleur: usize,
    taille: u32,
    /// (ce qui a servi à le fabriquer, le code ou pourquoi il n'y en a pas)
    code: Option<(String, Result<(TextureHandle, outils::Qr), String>)>,
}
impl Default for EtatQr {
    fn default() -> Self {
        EtatQr { wifi: false, texte: String::new(), reseau: String::new(), mdp: String::new(), ouvert: false, couleur: 0, taille: 600, code: None }
    }
}
const COULEURS_QR: [(&str, [u8; 3]); 3] = [("Noir", [0, 0, 0]), ("Aubergine", [0x6B, 0x2A, 0x8F]), ("Bleu encre", [0x35, 0x50, 0x8C])];

pub struct EtatMdp {
    recette: Recette,
    pub mot: String,
    erreur: Option<String>,
}
impl Default for EtatMdp {
    fn default() -> Self {
        EtatMdp { recette: Recette { longueur: 20, minuscules: true, majuscules: true, chiffres: true, symboles: true, sans_ambigus: false }, mot: String::new(), erreur: None }
    }
}
#[derive(Default)]
pub struct EtatEmp {
    fichier: Option<PathBuf>,
    pub resultat: Option<(PathBuf, outils::Empreintes)>,
    attendue: String,
}

// ------------------------------------------------------------------ petites briques
fn entete(ui: &mut Ui, titre_: &str, sous: &str) {
    ui.label(titre(titre_, 26.0));
    ui.add_space(2.0);
    ui.label(t(sous, 14.5, MUTED));
    ui.add_space(14.0);
}

/// Une colonne de largeur fixe dans une rangée `horizontal_top`.
fn colonne(ui: &mut Ui, largeur: f32, contenu: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(largeur, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(largeur);
        contenu(ui);
    });
}
/// Largeur de la colonne de gauche, une fois la colonne de réglages servie.
fn gauche(ui: &Ui) -> f32 {
    (ui.available_width() - REGLAGES - 20.0).max(240.0)
}

fn note(ui: &mut Ui, texte: &str) {
    ui.label(t(texte, 11.5, MUTED));
}

/// Un nombre de pixels lu dans un champ de saisie. Tolère « 1 234 », « 1234,0 » ; None si
/// ce n'est pas un nombre.
fn lire_px(texte: &str) -> Option<u32> {
    let brut: String = texte.chars().filter(|c| !c.is_whitespace()).collect::<String>().replace(',', ".");
    brut.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v.round().max(1.0) as u32).min(MAX_COTE))
}

/// « 1:05,3 » : au dixième, pour régler un point de coupe.
fn minutage_fin(s: f32) -> String {
    let d = (s.max(0.0) * 10.0).round() as u64;
    format!("{}:{:02},{}", d / 600, d / 10 % 60, d % 10)
}

/// Bouton à bascule (qualité, type de QR code) : plein quand il est choisi.
fn bascule(ui: &mut Ui, texte: &str, choisi: bool) -> bool {
    let b = egui::Button::new(t(texte, 13.0, if choisi { BLANC } else { TXT2 })).fill(if choisi { ACCENT } else { SOFT }).stroke(Stroke::new(1.0, if choisi { ACCENT } else { SOFT_LINE })).corner_radius(0);
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(14.0, 6.0);
        ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    })
    .inner
}

/// Bandeau d'en-tête d'un tableau : (titre, largeur ; None = la colonne qui s'étire).
fn tete_tableau(ui: &mut Ui, colonnes: &[(&str, Option<f32>)]) -> Vec<Rect> {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, SOFT);
    let cellules = cellules(rect, colonnes);
    for ((titre_, _), c) in colonnes.iter().zip(&cellules) {
        ui.painter().text(c.left_center(), Align2::LEFT_CENTER, titre_, police_gras(11.5), MUTED);
    }
    cellules
}
/// Découpe une ligne en cellules ; marge de 12 px à gauche et à droite, 10 px entre colonnes.
fn cellules(ligne: Rect, colonnes: &[(&str, Option<f32>)]) -> Vec<Rect> {
    let fixes: f32 = colonnes.iter().filter_map(|c| c.1).sum::<f32>() + 10.0 * (colonnes.len() - 1) as f32;
    let reste = (ligne.width() - 24.0 - fixes).max(40.0);
    let mut x = ligne.left() + 12.0;
    colonnes
        .iter()
        .map(|(_, l)| {
            let largeur = l.unwrap_or(reste);
            let c = Rect::from_min_size(pos2(x, ligne.top()), vec2(largeur, ligne.height()));
            x += largeur + 10.0;
            c
        })
        .collect()
}
/// Texte d'une cellule, coupé net au bord de sa colonne.
fn cellule(ui: &Ui, c: Rect, texte: &str, police: FontId, encre: Color32, a_droite: bool) {
    let p = ui.painter().with_clip_rect(c);
    if a_droite {
        p.text(c.right_center(), Align2::RIGHT_CENTER, texte, police, encre);
    } else {
        p.text(c.left_center(), Align2::LEFT_CENTER, texte, police, encre);
    }
}

/// Arborescence dossiers / fichiers d'un zip, dans l'ordre de l'archive.
fn lignes_zip(contenu: &[archives::Entree]) -> Vec<LigneZip> {
    struct Noeud {
        ligne: Option<LigneZip>,
        enfants: Vec<usize>,
    }
    let mut noeuds = vec![Noeud { ligne: None, enfants: vec![] }];
    let mut dossiers: HashMap<String, usize> = HashMap::from([(String::new(), 0)]);
    fn ajouter(noeuds: &mut Vec<Noeud>, parent: usize, ligne: LigneZip) -> usize {
        noeuds.push(Noeud { ligne: Some(ligne), enfants: vec![] });
        let i = noeuds.len() - 1;
        noeuds[parent].enfants.push(i);
        i
    }
    let mut dossier = |noeuds: &mut Vec<Noeud>, morceaux: &[&str]| -> usize {
        let (mut cle, mut parent) = (String::new(), 0);
        for m in morceaux {
            cle = format!("{cle}{m}/");
            parent = match dossiers.get(&cle) {
                Some(i) => *i,
                None => {
                    let ligne = LigneZip { texte: format!("{m}/"), niveau: 0, taille: String::new(), date: String::new(), membre: cle.clone(), attenue: false, dossier: true };
                    let i = ajouter(noeuds, parent, ligne);
                    dossiers.insert(cle.clone(), i);
                    i
                }
            };
        }
        parent
    };
    for e in contenu {
        let propre = e.nom.replace('\\', "/");
        let morceaux: Vec<&str> = propre.split('/').filter(|m| !m.is_empty()).collect();
        let Some(dernier) = morceaux.last() else { continue };
        let date = e.date.map(|d| format!("{:02}/{:02}/{} {:02}:{:02}", d.2, d.1, d.0, d.3, d.4)).unwrap_or_default();
        let fichier = |texte: String, attenue: bool| LigneZip { texte, niveau: 0, taille: poids(e.taille), date: date.clone(), membre: e.nom.clone(), attenue, dossier: false };
        if let Some(r) = &e.refus {
            // à la racine, nom complet : pas de faux dossier « ../ »
            ajouter(&mut noeuds, 0, fichier(format!("{}  · refusé : {r}", e.nom), true));
        } else if e.dossier {
            dossier(&mut noeuds, &morceaux);
        } else {
            let parent = dossier(&mut noeuds, &morceaux[..morceaux.len() - 1]);
            let texte = if e.chiffre { format!("{dernier}  · chiffré, ignoré") } else { dernier.to_string() };
            ajouter(&mut noeuds, parent, fichier(texte, e.chiffre));
        }
    }
    fn aplatir(noeuds: &mut [Noeud], i: usize, niveau: usize, sortie: &mut Vec<LigneZip>) {
        if let Some(mut l) = noeuds[i].ligne.take() {
            l.niveau = niveau;
            sortie.push(l);
        }
        for enfant in noeuds[i].enfants.clone() {
            aplatir(noeuds, enfant, if i == 0 { 0 } else { niveau + 1 }, sortie);
        }
    }
    let mut sortie = Vec::new();
    aplatir(&mut noeuds, 0, 0, &mut sortie);
    sortie
}

impl App {
    pub fn panneau(&mut self, ui: &mut Ui) {
        match self.outil {
            Outil::Accueil => self.p_accueil(ui),
            Outil::Convertir => self.p_convertir(ui),
            Outil::Fond => self.p_fond(ui),
            Outil::Taille => self.p_taille(ui),
            Outil::Couper => self.p_couper(ui),
            Outil::Archives => self.p_archives(ui),
            Outil::Securite => self.p_securite(ui),
            Outil::Qr => self.p_qr(ui),
            Outil::Mdp => self.p_mdp(ui),
            Outil::Empreintes => self.p_empreintes(ui),
        }
    }

    /// Bandeau « N fichiers en attente » + boutons Ajouter / Tout effacer.
    fn barre_fichiers(&mut self, ui: &mut Ui, mot: &str, n: usize, precision: &str) {
        let (mut ajouter, mut vider) = (false, false);
        ui.horizontal(|ui| {
            ui.label(gras(format!("{n} {mot}{} en attente", pluriel(n)), 14.5, TXT2));
            if n > 1 && !precision.is_empty() {
                ui.label(t(format!("· {precision}"), 12.0, MUTED));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                vider = bouton(ui, "Tout effacer", Bouton::Normal, true, false).clicked();
                ajouter = bouton(ui, "Ajouter", Bouton::Normal, true, false).clicked();
            });
        });
        ui.add_space(8.0);
        if ajouter {
            let choisis = self.choisir_medias();
            self.ajouter(choisis, None);
        }
        if vider {
            self.vider();
        }
    }

    /// Zone de dépôt des outils média ; un clic ouvre la boîte « Choisir des fichiers ».
    fn depot_medias(&mut self, ui: &mut Ui, puces: &[Puce]) {
        if zone_depot(ui, "Glissez vos fichiers ici", "ou cliquez pour les choisir sur votre ordinateur", puces) {
            let choisis = self.choisir_medias();
            self.ajouter(choisis, None);
        }
    }

    /// Aperçu d'un fichier dans une carte, avec sa légende.
    fn carte_apercu(&mut self, ui: &mut Ui, chemin: &Path, legende: &str, hauteur: f32) {
        let tex = self.apercu(chemin, 900, None);
        let rate = self.apercu_rate(chemin, 900);
        let damier = self.damier.clone();
        carte(ui, SOFT, SOFT_LINE, |ui| {
            ui.vertical_centered(|ui| match tex {
                Some(tex) => {
                    let (rect, _) = ui.allocate_exact_size(caler(tex.size_vec2(), vec2(ui.available_width(), hauteur)), Sense::hover());
                    image_sur_damier(ui, &damier, &tex, rect);
                    if !legende.is_empty() {
                        ui.label(t(legende, 12.0, MUTED));
                    }
                }
                None => {
                    ui.add_space(hauteur / 2.0 - 10.0);
                    ui.label(t(if rate { "Pas d'aperçu pour ce fichier" } else { "Aperçu en préparation…" }, 13.0, MUTED));
                    ui.add_space(hauteur / 2.0 - 10.0);
                }
            });
        });
    }

    // ---------------- panneau : accueil
    fn p_accueil(&mut self, ui: &mut Ui) {
        entete(ui, "Que voulez-vous faire ?", "Déposez un fichier ou un dossier : seuls les outils qui s'y appliquent restent allumés. Ou choisissez directement un outil.");
        let n = self.depot.len();
        if let Some(premier) = self.depot.first() {
            let suite = if n > 1 { format!("  +{}", n - 1) } else { String::new() };
            let texte = format!("Déposé : {}{suite}", nom(&premier.chemin));
            let mut effacer = false;
            carte(ui, SOFT, SOFT_LINE, |ui| {
                ui.horizontal(|ui| {
                    ui.label(gras(texte, 14.5, TXT));
                    ui.label(t("· cliquez sur un outil allumé", 13.0, MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| effacer = bouton(ui, "Effacer", Bouton::Normal, true, false).clicked());
                });
            });
            if effacer {
                self.depot.clear();
            }
        } else if zone_depot(ui, "Glissez un fichier ou un dossier ici", "ou cliquez pour choisir des fichiers", &PUCES) {
            let choisis = self.choisir_medias();
            if !choisis.is_empty() {
                self.deposer_accueil(choisis);
            }
        }
        ui.add_space(14.0);

        let n = self.depot.len();
        let largeur = ((ui.available_width() - 24.0) / 3.0).floor();
        let mut clic = None;
        for rangee in OUTILS.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for o in rangee {
                    let compte = self.depot.iter().filter(|d| accepte(o.cle, d)).count();
                    let eteint = n > 0 && compte == 0;
                    // dépôt mélangé : dire sur combien d'éléments l'outil agira
                    let sous = if eteint {
                        o.refus.to_string()
                    } else if n > 0 && compte < n {
                        format!("{compte}/{n} éléments")
                    } else {
                        o.sous.to_string()
                    };
                    let (rect, r) = ui.allocate_exact_size(vec2(largeur, 112.0), Sense::click());
                    let survol = r.hovered() && !eteint;
                    let fond = if eteint || survol { SOFT } else { CARD };
                    ui.painter().rect(rect, 0, fond, Stroke::new(1.0, if survol { ACCENT } else if eteint { SOFT_LINE } else { LINE }), StrokeKind::Inside);
                    let coin = rect.min + vec2(14.0, 14.0);
                    icone_dans(ui, Rect::from_min_size(coin, vec2(36.0, 36.0)), o.glyphe, if eteint { SOFT_LINE } else { o.teinte }, if eteint { TIRET } else { o.encre });
                    let p = ui.painter().with_clip_rect(rect.shrink(8.0));
                    p.text(coin + vec2(2.0, 56.0), Align2::LEFT_CENTER, o.titre, police_gras(16.0), if eteint { MUTED } else { TXT });
                    p.text(coin + vec2(2.0, 78.0), Align2::LEFT_CENTER, sous, FontId::proportional(12.0), MUTED);
                    // une tuile grisée répond quand même : ouvrir_outil dit pourquoi
                    if r.on_hover_cursor(if eteint { egui::CursorIcon::Default } else { egui::CursorIcon::PointingHand }).clicked() {
                        clic = Some(o.cle);
                    }
                }
            });
            ui.add_space(6.0);
        }
        if let Some(cle) = clic {
            self.ouvrir_outil(cle);
        }
        ui.add_space(10.0);
        // ne promettre que ce que l'appli fait : pas d'annulation après coup, l'original jamais touché
        note(ui, "Vos fichiers d'origine ne sont jamais modifiés : chaque outil écrit une nouvelle copie à côté.");
    }

    // ---------------- panneau : convertir
    fn p_convertir(&mut self, ui: &mut Ui) {
        entete(ui, "Convertir un fichier", "Déposez une image, une vidéo ou un son. On s'occupe du reste.");
        if self.fichiers.is_empty() {
            return self.depot_medias(ui, &PUCES);
        }
        self.barre_fichiers(ui, "fichier", self.fichiers.len(), "");
        let mut retirer = None;
        for (i, f) in self.fichiers.iter_mut().enumerate() {
            egui::Frame::new().fill(SOFT).stroke(Stroke::new(1.0, SOFT_LINE)).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (pastille, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                    ui.painter().rect_filled(pastille, 0, teinte(f.genre));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(gras(nom(&f.chemin), 14.5, TXT));
                        ui.label(t(poids(f.taille), 12.0, MUTED));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(t("✕", 13.0, MUTED)).frame(false)).on_hover_text("Retirer de la liste").clicked() {
                            retirer = Some(f.chemin.clone());
                        }
                        ui.add_space(6.0);
                        match f.cibles.get(f.cible).copied() {
                            None if f.info.is_none() => {
                                ui.label(t("lecture…", 12.0, MUTED));
                            }
                            None => {
                                ui.label(t("aucun format possible", 12.0, MUTED));
                            }
                            Some(choisie) => {
                                egui::ComboBox::from_id_salt(("cible", i)).width(86.0).selected_text(choisie).show_ui(ui, |ui| {
                                    for (k, c) in f.cibles.iter().enumerate() {
                                        ui.selectable_value(&mut f.cible, k, *c);
                                    }
                                });
                                ui.label(t("Transformer en", 12.0, MUTED));
                            }
                        }
                    });
                });
            });
            ui.add_space(1.0);
        }
        if let Some(p) = retirer {
            self.retirer(&p);
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(gras("Qualité", 14.5, TXT2));
            ui.add_space(6.0);
            for (texte, q) in [("Rapide", Qualite::Rapide), ("Normale", Qualite::Normale), ("Haute", Qualite::Haute)] {
                if bascule(ui, texte, self.qualite == q) {
                    self.qualite = q;
                }
            }
        });
        ui.add_space(14.0);
        let pret = self.travail.is_none() && self.fichiers.iter().any(|f| f.cibles.get(f.cible).is_some());
        if ui.add_enabled_ui(pret, |ui| bouton(ui, "Convertir maintenant  →", Bouton::Primaire, false, false)).inner.clicked() {
            let q = self.qualite;
            let mut taches: Vec<Tache> = Vec::new();
            let mut sources = Vec::new();
            for f in &self.fichiers {
                let (Some(cible), Some(info)) = (f.cibles.get(f.cible).copied(), f.info.clone()) else { continue };
                let (src, g, dossier) = (f.chemin.clone(), f.genre, self.dossier_sortie(&f.chemin));
                sources.push(src.clone());
                // la destination est choisie AU MOMENT d'écrire : « a.png » et « a.jpg » convertis
                // ensemble en webp donnent « a.webp » et « a (1).webp », pas un seul fichier écrasé
                taches.push((nom(&src), Box::new(move |cb| convert::convertir(&src, &libre(&dossier.join(format!("{}.{cible}", tige(&src)))), g, &info, q, cb).map(Produit::Fichier))));
            }
            self.lancer(taches, "On convertit vos fichiers...", sources);
        }
        self.progression(ui);
    }

    // ---------------- panneau : redimensionner
    fn p_taille(&mut self, ui: &mut Ui) {
        entete(ui, "Redimensionner", "Déplacez le curseur pour agrandir ou réduire. Les proportions restent justes.");
        if self.fichiers.is_empty() {
            return self.depot_medias(ui, &PUCES);
        }
        let lot: Vec<usize> = (0..self.fichiers.len()).filter(|i| self.fichiers[*i].genre != Genre::Son).collect();
        self.barre_fichiers(ui, "fichier", lot.len(), "aperçu du premier, l'action s'applique à tous");
        let Some(base) = lot.first().and_then(|i| self.fichiers.get(*i)) else {
            return note(ui, "Un son n'a pas de taille à changer : cet outil prend les images et les vidéos.");
        };
        let (chemin, lu) = (base.chemin.clone(), base.info.is_some());
        let (Some(w0), Some(h0)) = base.info.as_ref().map_or((None, None), |i| (i.l, i.h)) else {
            return note(ui, if lu { "Ce fichier n'a pas d'image à redimensionner." } else { "Lecture du fichier…" });
        };
        if self.e.taille.pour.as_ref() != Some(&chemin) {
            self.e.taille = EtatTaille { pour: Some(chemin.clone()), pct: 100.0, l: w0.to_string(), h: h0.to_string(), ratio: true };
        }
        // au-delà de 65 500 px de côté, aucun JPEG ne peut être écrit : on ne le propose pas
        let pct_max = (MAX_COTE as f32 * 100.0 / w0.max(h0) as f32).clamp(110.0, 400.0).floor();
        let (w, h) = (lire_px(&self.e.taille.l).unwrap_or(w0), lire_px(&self.e.taille.h).unwrap_or(h0));
        let change = (w, h) != (w0, h0);
        let tex = self.apercu(&chemin, 900, None);
        let largeur_gauche = gauche(ui);
        let mut appliquer = false;
        ui.horizontal_top(|ui| {
            colonne(ui, largeur_gauche, |ui| self.apercu_taille(ui, tex.as_ref(), (w, h), (w0, h0)));
            ui.add_space(12.0);
            colonne(ui, REGLAGES, |ui| {
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(gras("Taille", 14.5, TXT));
                        let pct = w as f32 * 100.0 / w0 as f32;
                        let texte = if change { format!("{} %", pct.round()) } else { "taille d'origine".into() };
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(gras(texte, 15.0, ACCENT)));
                    });
                    if curseur(ui, &mut self.e.taille.pct, 10.0..=pct_max, 1.0).changed() {
                        // le curseur fait autorité : il écrase ce qui a été tapé
                        let pct = self.e.taille.pct;
                        self.e.taille.l = ((w0 as f32 * pct / 100.0).round().max(1.0) as u32).to_string();
                        self.e.taille.h = ((h0 as f32 * pct / 100.0).round().max(1.0) as u32).to_string();
                    }
                    ui.horizontal(|ui| {
                        note(ui, "plus petit");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| note(ui, &if pct_max < 400.0 { format!("plus grand ({pct_max} %)") } else { "plus grand".into() }));
                    });
                });
                ui.add_space(4.0);
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    let mut saisie = None;
                    ui.horizontal(|ui| {
                        for (texte, est_largeur) in [("Largeur", true), ("Hauteur", false)] {
                            ui.vertical(|ui| {
                                note(ui, texte);
                                let champ = if est_largeur { &mut self.e.taille.l } else { &mut self.e.taille.h };
                                let r = ui.add(egui::TextEdit::singleline(champ).desired_width(74.0).font(FontId::monospace(14.0)).align(Align2::CENTER_CENTER));
                                if r.lost_focus() {
                                    saisie = Some(est_largeur); // Entrée ou sortie du champ : taper une taille doit compter
                                }
                            });
                        }
                    });
                    if ui.checkbox(&mut self.e.taille.ratio, t("Garder les proportions", 13.0, TXT2)).changed() {
                        saisie = Some(true);
                    }
                    if let Some(est_largeur) = saisie {
                        self.taille_saisie(est_largeur, w0, h0, pct_max);
                    }
                });
                if lot.len() > 1 {
                    // en lot, ce sont les % qui s'appliquent, pas les pixels tapés
                    note(ui, &format!("Les {} fichiers sont redimensionnés au même pourcentage, pas à la même taille en pixels.", lot.len()));
                }
                ui.add_space(4.0);
                if bouton(ui, "Taille d'origine", Bouton::Normal, true, true).clicked() {
                    self.e.taille.pour = None;
                }
                ui.add_space(2.0);
                appliquer = ui.add_enabled_ui(self.travail.is_none(), |ui| bouton(ui, "Appliquer la nouvelle taille", Bouton::Primaire, false, true)).inner.clicked();
                self.progression(ui);
            });
        });
        if appliquer {
            let pct = w as f32 / w0 as f32;
            let (seul, pct_h) = (lot.len() == 1, h as f32 / h0 as f32);
            let mut taches: Vec<Tache> = Vec::new();
            let mut sources = Vec::new();
            for f in lot.iter().map(|i| &self.fichiers[*i]) {
                let Some(Info { l: Some(fl), h: Some(fh), duree, .. }) = f.info.clone() else { continue };
                let (lw, lh) = if seul { (w, h) } else { (((fl as f32 * pct).round() as u32).max(1), ((fh as f32 * pct_h).round() as u32).max(1)) };
                let (src, g, dossier) = (f.chemin.clone(), f.genre, self.dossier_sortie(&f.chemin));
                sources.push(src.clone());
                taches.push((
                    nom(&src),
                    Box::new(move |cb| {
                        let dst = libre(&dossier.join(format!("{} {lw}px.{}", tige(&src), convert::ext_sortie(&src))));
                        convert::redimensionner(&src, &dst, g, lw, lh, duree, cb).map(Produit::Fichier)
                    }),
                ));
            }
            if taches.is_empty() {
                self.toast("Aucun fichier redimensionnable.");
            }
            self.lancer(taches, "On redimensionne vos fichiers...", sources);
        }
    }

    /// Valide ce qui est tapé dans Largeur / Hauteur : nombre correct, proportions recalculées,
    /// curseur remis d'accord. Sans ça, taper une taille ne ferait rien du tout.
    fn taille_saisie(&mut self, est_largeur: bool, w0: u32, h0: u32, pct_max: f32) {
        let e = &mut self.e.taille;
        let avant = (e.l.clone(), e.h.clone());
        let Some(v) = lire_px(if est_largeur { &e.l } else { &e.h }) else {
            // pas un nombre : on revient à ce que dit le curseur
            e.l = ((w0 as f32 * e.pct / 100.0).round().max(1.0) as u32).to_string();
            e.h = ((h0 as f32 * e.pct / 100.0).round().max(1.0) as u32).to_string();
            return self.toast("Largeur et hauteur : un nombre de pixels.");
        };
        let proportion = |v: u32, de: u32, vers: u32| ((vers as f64 * v as f64 / de as f64).round() as u32).clamp(1, MAX_COTE);
        let (w, h) = match (e.ratio, est_largeur) {
            (true, true) => (v, proportion(v, w0, h0)),
            (true, false) => (proportion(v, h0, w0), v),
            // l'autre champ peut contenir n'importe quoi (l'utilisateur y tape aussi)
            (false, true) => (v, lire_px(&e.h).unwrap_or(h0)),
            (false, false) => (lire_px(&e.l).unwrap_or(w0), v),
        };
        (e.l, e.h) = (w.to_string(), h.to_string());
        e.pct = (w as f32 * 100.0 / w0 as f32).round().clamp(10.0, pct_max);
        if (e.l.clone(), e.h.clone()) != avant {
            self.toast(format!("Taille réglée : {w} × {h} px")); // pas de message quand on quitte un champ sans rien changer
        }
    }

    /// Aperçu honnête : la photo ENTIÈRE, jamais recadrée, et le cadre pointillé de sa taille
    /// d'origine ancré au même coin. C'est le rapport entre les deux qui montre le changement.
    fn apercu_taille(&self, ui: &mut Ui, tex: Option<&TextureHandle>, (w, h): (u32, u32), (w0, h0): (u32, u32)) {
        let (cadre, _) = ui.allocate_exact_size(vec2(ui.available_width(), 340.0), Sense::hover());
        ui.painter().rect(cadre, 0, SOFT, Stroke::new(1.0, SOFT_LINE), StrokeKind::Inside);
        let (w, h, w0, h0) = (w as f32, h as f32, w0 as f32, h0 as f32);
        let boite = vec2(cadre.width() - 24.0, 280.0);
        // une seule échelle pour les deux rectangles, choisie pour que le plus grand remplisse le
        // cadre : la photo reste lisible, et c'est le pointillé qui rétrécit quand on agrandit
        let ech = (boite.x / w.max(w0)).min(boite.y / h.max(h0));
        let (vue, origine) = (vec2(w, h) * ech, vec2(w0, h0) * ech);
        // les deux tailles partagent leur coin haut-gauche : on compare deux rectangles
        let coin = pos2(cadre.center().x - vue.x.max(origine.x) / 2.0, cadre.top() + 10.0 + (boite.y - vue.y.max(origine.y)) / 2.0);
        let image = Rect::from_min_size(coin, vue.max(vec2(1.0, 1.0)));
        match tex {
            Some(tex) => image_sur_damier(ui, &self.damier, tex, image),
            None => {
                ui.painter().rect_filled(image, 0, SOFT_LINE);
            }
        }
        let change = (w, h) != (w0, h0);
        if change {
            // cadre pointillé = la taille d'origine, avec son étiquette : sans elle personne ne
            // devine ce que c'est
            let r = Rect::from_min_size(coin, origine);
            pointilles(ui, r, Stroke::new(3.0, BLANC), 6.0, 4.0);
            pointilles(ui, r, Stroke::new(1.0, ACCENT), 6.0, 4.0);
            // sous le cadre s'il reste de la place (agrandissement), sinon dans son bas
            let dessous = origine.y + 26.0 < vue.y;
            etiquette(ui, r.left_bottom() + vec2(3.0, if dessous { 3.0 } else { -3.0 }), if dessous { Align2::LEFT_TOP } else { Align2::LEFT_BOTTOM }, "taille d'origine", ACCENT);
        }
        let mut legende = format!("{w} × {h} px");
        if change {
            legende += &format!("   ·   pointillés : taille d'origine, {w0} × {h0}");
        }
        ui.painter().text(pos2(cadre.center().x, cadre.top() + 318.0), Align2::CENTER_CENTER, legende, FontId::monospace(12.5), MUTED);
    }

    // ---------------- panneau : enlever le fond
    /// Charge le modèle dès l'ouverture du panneau s'il est déjà sur le disque : le premier clic
    /// n'attend pas. S'il faut le télécharger (176 Mo), on attend qu'on le demande.
    fn prechauffer(&mut self) {
        if fond::modele_charge() {
            self.modele = Modele::Pret;
        } else if self.modele == Modele::Inconnu && fond::modele_pret() {
            self.modele = Modele::Chargement;
            let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(crate::Msg::Modele(fond::precharger(&|_| {}).map_err(|e| e.to_string())));
                ctx.request_repaint();
            });
        }
    }

    fn p_fond(&mut self, ui: &mut Ui) {
        entete(ui, "Enlever le fond", "Le sujet est gardé, le fond disparaît. Vous comparez avant et après une fois l'image prête.");
        if self.fichiers.is_empty() {
            return self.depot_medias(ui, &PUCES[..1]);
        }
        let lot: Vec<PathBuf> = self.fichiers.iter().filter(|f| f.genre == Genre::Image).map(|f| f.chemin.clone()).collect();
        self.barre_fichiers(ui, "image", lot.len(), "aperçu de la première, l'action s'applique à toutes");
        let Some(premiere) = lot.first().cloned() else {
            // dire lequel des deux cas on est dans : « que sur des images » laissait croire qu'un
            // GIF n'en était pas une, alors que c'est son animation qui pose problème
            let gif = self.fichiers.iter().any(|f| moteur::ext(&f.chemin) == "gif");
            return note(ui, if gif { "Une image animée (GIF) ne peut pas passer ici : il n'en resterait que la première image. Utilisez Convertir ou Redimensionner." } else { "Cet outil ne fonctionne que sur des images." });
        };
        self.prechauffer();
        let largeur_gauche = gauche(ui);
        let mut detourer = false;
        ui.horizontal_top(|ui| {
            colonne(ui, largeur_gauche, |ui| self.carte_apercu(ui, &premiere, "photo d'origine", 330.0));
            ui.add_space(12.0);
            colonne(ui, REGLAGES, |ui| {
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras("Le fond du résultat", 13.5, TXT));
                    for (texte, f) in [("Transparent", Fond::Transparent), ("Blanc", Fond::Blanc), ("Crème", Fond::Creme)] {
                        ui.radio_value(&mut self.e.fond.fond, f, t(texte, 13.0, TXT2));
                    }
                    note(ui, "Transparent, blanc, ou une couleur douce.");
                });
                ui.add_space(4.0);
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras("Retouche des bords", 13.5, TXT));
                    curseur(ui, &mut self.e.fond.adoucir, 0.0..=10.0, 1.0);
                    note(ui, "Adoucit le contour du sujet.");
                });
                ui.add_space(4.0);
                if !fond::modele_pret() {
                    carte(ui, ACCENT_PALE, ACCENT_PALE, |ui| {
                        ui.label(t(format!("Premier détourage : téléchargement automatique du modèle ({} Mo). Une seule fois, puis c'est instantané.", fond::TAILLE_MODELE), 12.0, ACCENT_DARK));
                    });
                    ui.add_space(4.0);
                }
                // le bouton reste cliquable pendant le chargement : un clic anticipé attend le modèle
                // dans la tâche de fond, au lieu de laisser devant un bouton gris qui ne répond pas
                detourer = ui.add_enabled_ui(self.travail.is_none(), |ui| bouton(ui, "Enlever le fond", Bouton::Primaire, false, true)).inner.clicked();
                if self.travail.is_none() && self.bilan.is_none() {
                    match &self.modele {
                        Modele::Chargement => note(ui, "Préparation du détourage…"),
                        Modele::Pret => {
                            ui.label(t("Prêt à détourer : quelques secondes par image, rien n'est envoyé sur internet.", 11.5, VERT));
                        }
                        Modele::Echec(e) => {
                            ui.label(t(e, 11.5, ROUGE));
                        }
                        Modele::Inconnu => {}
                    }
                }
                self.progression(ui);
            });
        });
        if detourer {
            let (fond_, adoucir) = (self.e.fond.fond, self.e.fond.adoucir as u32);
            let mut taches: Vec<Tache> = Vec::new();
            if !fond::modele_charge() {
                let titre_ = if fond::modele_pret() { "préparation du modèle" } else { "téléchargement du modèle, une seule fois" };
                taches.push((titre_.into(), Box::new(|cb| fond::precharger(cb).map(|_| Produit::Rien))));
            }
            for src in &lot {
                let (src, dossier) = (src.clone(), self.dossier_sortie(src));
                taches.push((nom(&src), Box::new(move |cb| fond::detourer(&src, &libre(&dossier.join(format!("{} sans fond.png", tige(&src)))), fond_, adoucir, cb).map(Produit::Fichier))));
            }
            self.lancer(taches, "On détoure vos images...", lot);
        }
    }

    // ---------------- panneau : couper
    fn p_couper(&mut self, ui: &mut Ui) {
        entete(ui, "Couper", "Gardez seulement un passage d'une vidéo ou d'un son. L'original n'est pas touché.");
        if self.fichiers.is_empty() {
            return self.depot_medias(ui, &PUCES_COUPER);
        }
        let lot: Vec<usize> = (0..self.fichiers.len()).filter(|i| self.fichiers[*i].genre != Genre::Image && moteur::ext(&self.fichiers[*i].chemin) != "gif").collect();
        self.barre_fichiers(ui, "fichier", lot.len(), "seul le premier est coupé");
        let Some(base) = lot.first().and_then(|i| self.fichiers.get(*i)) else {
            return note(ui, "Une image n'a pas de durée : cet outil prend les vidéos et les sons.");
        };
        let (chemin, g, lu) = (base.chemin.clone(), base.genre, base.info.is_some());
        let Some(duree) = base.info.as_ref().and_then(|i| i.duree).map(|d| d as f32).filter(|d| *d > 0.2) else {
            return note(ui, if lu { "Durée illisible ou trop courte : ce fichier ne peut pas être coupé." } else { "Lecture du fichier…" });
        };
        if self.e.couper.pour.as_ref() != Some(&chemin) {
            self.e.couper = EtatCouper { pour: Some(chemin.clone()), debut: 0.0, fin: duree, precis: false, vu: (0.0, duree) };
        }
        let largeur_gauche = gauche(ui);
        let mut couper = false;
        ui.horizontal_top(|ui| {
            colonne(ui, largeur_gauche, |ui| {
                if g == Genre::Video {
                    let (a, b) = self.e.couper.vu;
                    // la toute dernière image n'existe pas à « durée » pile : on recule d'un souffle
                    let images = [("début", a, self.apercu(&chemin, 600, Some(a as f64))), ("fin", b, self.apercu(&chemin, 600, Some((b - 0.15).max(0.0) as f64)))];
                    let damier = self.damier.clone();
                    ui.columns(2, |colonnes| {
                        for (col, (quoi, pos, tex)) in colonnes.iter_mut().zip(images) {
                            carte(col, SOFT, SOFT_LINE, |ui| {
                                ui.vertical_centered(|ui| {
                                    match tex {
                                        Some(tex) => {
                                            let (rect, _) = ui.allocate_exact_size(caler(tex.size_vec2(), vec2(ui.available_width(), 220.0)), Sense::hover());
                                            image_sur_damier(ui, &damier, &tex, rect);
                                        }
                                        None => {
                                            ui.add_space(100.0);
                                            note(ui, "Aperçu en préparation…");
                                            ui.add_space(100.0);
                                        }
                                    }
                                    ui.label(mono(format!("{quoi} · {}", minutage_fin(pos)), 12.0, MUTED));
                                });
                            });
                        }
                    });
                } else {
                    carte(ui, SOFT, SOFT_LINE, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(30.0);
                            ui.label(t("Pas d'aperçu pour un son : réglez le début et la fin à l'oreille, puis coupez.", 13.0, MUTED));
                            ui.add_space(30.0);
                        });
                    });
                }
                // frise : ce qui est gardé, sur la durée entière
                ui.add_space(8.0);
                let (frise, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
                ui.painter().rect_filled(frise, 0, SOFT_LINE);
                let x = |s: f32| frise.left() + frise.width() * (s / duree).clamp(0.0, 1.0);
                ui.painter().rect_filled(Rect::from_min_max(pos2(x(self.e.couper.debut), frise.top()), pos2(x(self.e.couper.fin), frise.bottom())), 0, ACCENT);
                ui.horizontal(|ui| {
                    ui.label(mono("0:00", 11.5, MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(mono(minutage_fin(duree), 11.5, MUTED)));
                });
            });
            ui.add_space(12.0);
            colonne(ui, REGLAGES, |ui| {
                let e = &mut self.e.couper;
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras("Passage à garder", 13.5, TXT));
                    let ligne = |ui: &mut Ui, texte: &str, valeur: &mut f32, bornes: std::ops::RangeInclusive<f32>| {
                        ui.horizontal(|ui| {
                            ui.label(t(texte, 13.0, TXT2));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(mono(minutage_fin(*valeur), 13.0, ACCENT)));
                        });
                        let r = curseur(ui, valeur, bornes, 0.1);
                        // l'aperçu suit quand on relâche : une image ffmpeg par cran de curseur ferait ramer
                        r.drag_stopped() || (r.changed() && !r.dragged())
                    };
                    // le début reste avant la fin, d'au moins un dixième de seconde
                    if ligne(ui, "Début", &mut e.debut, 0.0..=(e.fin - 0.1).max(0.0)) {
                        e.vu.0 = e.debut;
                    }
                    if ligne(ui, "Fin", &mut e.fin, (e.debut + 0.1).min(duree)..=duree) {
                        e.vu.1 = e.fin;
                    }
                    ui.label(t(format!("Durée gardée : {}", minutage_fin(e.fin - e.debut)), 12.5, TXT2));
                });
                ui.add_space(4.0);
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras("Coupe", 13.5, TXT));
                    ui.radio_value(&mut e.precis, false, t("Rapide", 13.0, TXT2));
                    note(ui, "Sans réencoder : instantané et sans perte, mais le début tombe sur l'image clé précédente (parfois quelques secondes plus tôt).");
                    ui.radio_value(&mut e.precis, true, t("Précise", 13.0, TXT2));
                    note(ui, "Réencode le passage : coupe exacte, plus lent.");
                });
                ui.add_space(4.0);
                couper = ui.add_enabled_ui(self.travail.is_none(), |ui| bouton(ui, "Couper", Bouton::Primaire, false, true)).inner.clicked();
                self.progression(ui);
            });
        });
        if couper {
            let (debut, fin, precis) = (self.e.couper.debut as f64, self.e.couper.fin as f64, self.e.couper.precis);
            let (src, dossier) = (chemin.clone(), self.dossier_sortie(&chemin));
            let tache: Tache = (nom(&src), Box::new(move |cb| convert::couper(&src, &libre(&dossier.join(format!("{} extrait.{}", tige(&src), moteur::ext(&src)))), g, debut, fin, precis, cb).map(Produit::Fichier)));
            self.lancer(vec![tache], "On coupe le passage...", vec![chemin]);
        }
    }

    // ---------------- panneau : archives
    pub fn ouvrir_archive(&mut self, z: PathBuf) {
        if self.occupe() {
            return;
        }
        let contenu = match archives::lister(&z) {
            Ok(c) => c,
            Err(e) => return self.toast(e.to_string()),
        };
        let fichiers: Vec<&archives::Entree> = contenu.iter().filter(|e| !e.dossier).collect();
        let medias = fichiers.iter().filter(|e| convert::est_media(&e.nom) && !e.chiffre && e.refus.is_none()).count();
        let n = fichiers.len();
        self.e.zip = EtatZip {
            resume: format!("{n} élément{} · {} · {medias} média{}", pluriel(n), poids(fichiers.iter().map(|e| e.taille).sum()), pluriel(medias)),
            lignes: lignes_zip(&contenu),
            medias,
            dest: z.with_file_name(tige(&z)),
            ouvert: Some(z),
            ..Default::default()
        };
        self.aller(Outil::Archives);
    }

    /// Uniquement des zips : on ouvre le premier pour l'extraire. Sinon on archive le tout (un
    /// zip parmi d'autres fichiers est archivé avec eux).
    pub fn recevoir_archives(&mut self, chemins: Vec<PathBuf>) {
        let Some(premier) = chemins.first().cloned() else { return };
        if self.occupe() {
            return;
        }
        if chemins.iter().all(|p| moteur::ext(p) == "zip" && p.is_file()) {
            return self.ouvrir_archive(premier);
        }
        let nom_zip = match chemins.len() {
            1 if premier.is_file() => tige(&premier),
            1 => nom(&premier),
            _ => "Archive".into(),
        };
        self.e.zip = EtatZip { cree: premier.with_file_name(format!("{nom_zip}.zip")), a_archiver: chemins, ..Default::default() };
        self.aller(Outil::Archives);
    }

    fn choisir_zip(&mut self) {
        if let Some(z) = rfd::FileDialog::new().set_title("Choisir une archive zip").add_filter("Archives zip", &["zip"]).add_filter("Tous les fichiers", &["*"]).pick_file() {
            self.ouvrir_archive(z);
        }
    }

    fn p_archives(&mut self, ui: &mut Ui) {
        entete(ui, "Archives", "Ouvrez un .zip pour l'extraire, ou rassemblez des fichiers et dossiers dans un nouveau zip.");
        if self.e.zip.ouvert.is_none() && !self.e.zip.a_archiver.is_empty() {
            return self.p_creer_zip(ui);
        }
        let Some(z) = self.e.zip.ouvert.clone() else {
            if zone_depot(ui, "Glissez un .zip à extraire, ou des fichiers à archiver", "ou cliquez pour choisir un zip", &[PUCE_ZIP]) {
                self.choisir_zip();
            }
            ui.add_space(10.0);
            let mut choisis = None;
            ui.horizontal(|ui| {
                if bouton(ui, "Archiver des fichiers...", Bouton::Normal, true, false).clicked() {
                    choisis = rfd::FileDialog::new().set_title("Quels fichiers archiver ?").pick_files();
                }
                if bouton(ui, "Archiver un dossier...", Bouton::Normal, true, false).clicked() {
                    choisis = rfd::FileDialog::new().set_title("Quel dossier archiver ?").pick_folder().map(|d| vec![d]);
                }
            });
            if let Some(c) = choisis {
                self.recevoir_archives(c);
            }
            return;
        };
        let largeur_gauche = gauche(ui);
        let (mut autre, mut extraire, mut envoyer) = (false, None, false);
        ui.horizontal_top(|ui| {
            colonne(ui, largeur_gauche, |ui| {
                let e = &mut self.e.zip;
                carte(ui, CARD, SOFT_LINE, |ui| {
                    ui.horizontal(|ui| {
                        icone(ui, "▤", PECHE, BRUN, 46.0);
                        ui.vertical(|ui| {
                            ui.label(gras(nom(&z), 16.0, TXT));
                            ui.label(mono(&e.resume, 11.5, MUTED));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| autre = bouton(ui, "Ouvrir un autre zip", Bouton::Normal, true, false).clicked());
                    });
                });
                ui.add_space(8.0);
                egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let colonnes = [("Nom", None), ("Taille", Some(90.0)), ("Date", Some(130.0))];
                    tete_tableau(ui, &colonnes);
                    let hauteur = 28.0;
                    egui::ScrollArea::vertical().id_salt("zip").max_height(12.0 * hauteur).min_scrolled_height(12.0 * hauteur).auto_shrink([false, true]).show_rows(ui, hauteur, e.lignes.len(), |ui, rangees| {
                        for i in rangees {
                            let l = &e.lignes[i];
                            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), hauteur), Sense::click());
                            let choisie = e.selection.contains(&i);
                            if choisie || r.hovered() {
                                ui.painter().rect_filled(rect, 0, if choisie { ACCENT_PALE } else { SOFT });
                            }
                            let c = cellules(rect, &colonnes);
                            let retrait = Rect::from_min_max(c[0].min + vec2(l.niveau as f32 * 18.0, 0.0), c[0].max);
                            let encre = if l.attenue { MUTED } else { TXT };
                            cellule(ui, retrait, &l.texte, if l.dossier { police_gras(13.0) } else { FontId::proportional(13.0) }, encre, false);
                            cellule(ui, c[1], &l.taille, FontId::monospace(11.5), MUTED, true);
                            cellule(ui, c[2], &l.date, FontId::monospace(11.5), MUTED, true);
                            // un clic choisit la ligne, un autre la relâche : pas besoin de Ctrl pour en prendre plusieurs
                            if r.clicked() && !l.attenue && !e.selection.remove(&i) {
                                e.selection.insert(i);
                            }
                        }
                    });
                });
                ui.add_space(4.0);
                let n = e.selection.len();
                note(ui, &if n == 0 { "Cliquez sur des lignes pour n'extraire qu'elles ; un dossier emporte tout son contenu.".to_string() } else { format!("{n} ligne{0} choisie{0}", pluriel(n)) });
            });
            ui.add_space(12.0);
            colonne(ui, REGLAGES, |ui| {
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras("Extraire vers", 14.5, TXT));
                    cadre_chemin(ui, &self.e.zip.dest.display().to_string(), TXT2);
                    if bouton(ui, "Changer de dossier", Bouton::Normal, true, true).clicked() {
                        let depart = self.e.zip.dest.parent().map(Path::to_path_buf).unwrap_or_default();
                        if let Some(d) = rfd::FileDialog::new().set_title("Où extraire l'archive ?").set_directory(depart).pick_folder() {
                            self.e.zip.dest = d;
                        }
                    }
                    note(ui, "Rien n'est jamais écrasé : un fichier déjà présent reçoit un numéro.");
                });
                ui.add_space(4.0);
                ui.add_enabled_ui(self.travail.is_none(), |ui| {
                    if bouton(ui, "Tout extraire", Bouton::Primaire, false, true).clicked() {
                        extraire = Some(false);
                    }
                    ui.add_space(2.0);
                    if bouton(ui, "Extraire la sélection", Bouton::Normal, false, true).clicked() {
                        extraire = Some(true);
                    }
                });
                self.progression(ui);
                ui.add_space(4.0);
                let m = self.e.zip.medias;
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras(if m > 0 { format!("{m} média{} dans ce zip", pluriel(m)) } else { "Aucun média dans ce zip".into() }, 14.5, TXT));
                    note(ui, if m > 0 { "Images, vidéos et sons extraits puis ouverts dans Convertir. Les résultats iront à côté du zip." } else { "Pas d'image, de vidéo ni de son à envoyer vers un outil." });
                    ui.add_space(2.0);
                    envoyer = ui.add_enabled_ui(m > 0 && self.travail.is_none(), |ui| bouton(ui, "Envoyer vers Convertir  →", Bouton::Peche, true, true)).inner.clicked();
                });
                ui.add_space(4.0);
                note(ui, &format!("Chemins piégés (..\\, lecteurs) et fichiers chiffrés ignorés · {} Go et 10 000 éléments au plus.", archives::MAX_TOTAL >> 30));
            });
        });
        if autre {
            self.choisir_zip();
        }
        if envoyer {
            self.ouvrir_zip_medias(z.clone(), Outil::Convertir);
        }
        if let Some(selection) = extraire {
            let membres: Option<Vec<String>> = selection.then(|| self.e.zip.selection.iter().map(|i| self.e.zip.lignes[*i].membre.clone()).collect());
            if membres.as_ref().is_some_and(Vec::is_empty) {
                return self.toast("Cliquez d'abord sur des lignes de la liste.");
            }
            let (src, dest) = (z.clone(), self.e.zip.dest.clone());
            let tache: Tache = (nom(&z), Box::new(move |cb| archives::extraire(&src, &dest, membres.as_deref(), cb).map(Produit::Extraction)));
            self.lancer(vec![tache], "On extrait l'archive...", vec![z]);
        }
    }

    fn p_creer_zip(&mut self, ui: &mut Ui) {
        let largeur_gauche = gauche(ui);
        let (mut ajouter, mut creer, mut abandonner) = (false, false, false);
        ui.horizontal_top(|ui| {
            colonne(ui, largeur_gauche, |ui| {
                let lot = &self.e.zip.a_archiver;
                carte(ui, CARD, SOFT_LINE, |ui| {
                    ui.horizontal(|ui| {
                        icone(ui, "▤", PECHE, BRUN, 46.0);
                        ui.vertical(|ui| {
                            ui.label(gras("Nouvelle archive", 16.0, TXT));
                            ui.label(mono(format!("{} élément{} à mettre dans le zip", lot.len(), pluriel(lot.len())), 11.5, MUTED));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            abandonner = bouton(ui, "Tout effacer", Bouton::Normal, true, false).clicked();
                            ajouter = bouton(ui, "Ajouter", Bouton::Normal, true, false).clicked();
                        });
                    });
                });
                ui.add_space(8.0);
                egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let colonnes = [("Nom", None), ("Taille", Some(110.0))];
                    tete_tableau(ui, &colonnes);
                    egui::ScrollArea::vertical().id_salt("creer").max_height(336.0).min_scrolled_height(336.0).auto_shrink([false, true]).show_rows(ui, 28.0, lot.len(), |ui, rangees| {
                        for c in &lot[rangees] {
                            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
                            let cel = cellules(rect, &colonnes);
                            // pas de taille pour un dossier : le parcourir ici figerait la fenêtre
                            let dossier = c.is_dir();
                            cellule(ui, cel[0], &format!("{}{}", nom(c), if dossier { "\\" } else { "" }), if dossier { police_gras(13.0) } else { FontId::proportional(13.0) }, TXT, false);
                            cellule(ui, cel[1], &if dossier { "dossier".into() } else { poids(c.metadata().map_or(0, |m| m.len())) }, FontId::monospace(11.5), MUTED, true);
                        }
                    });
                });
            });
            ui.add_space(12.0);
            colonne(ui, REGLAGES, |ui| {
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras("Enregistrer sous", 14.5, TXT));
                    cadre_chemin(ui, &self.e.zip.cree.display().to_string(), TXT2);
                    if bouton(ui, "Changer", Bouton::Normal, true, true).clicked() {
                        let e = &mut self.e.zip;
                        let depart = e.cree.parent().map(Path::to_path_buf).unwrap_or_default();
                        // nom déjà pris : compresser() numérote, il n'écrase jamais
                        if let Some(c) = rfd::FileDialog::new().set_title("Enregistrer le zip sous").set_directory(depart).set_file_name(nom(&e.cree)).add_filter("Archives zip", &["zip"]).save_file() {
                            e.cree = c;
                        }
                    }
                    note(ui, "Rien n'est jamais écrasé : un zip déjà présent reçoit un numéro.");
                });
                ui.add_space(4.0);
                creer = ui.add_enabled_ui(self.travail.is_none(), |ui| bouton(ui, "Créer le zip", Bouton::Primaire, false, true)).inner.clicked();
                self.progression(ui);
            });
        });
        if abandonner && !self.occupe() {
            self.e.zip = EtatZip::default();
        }
        if ajouter {
            let plus = rfd::FileDialog::new().set_title("Ajouter des fichiers").pick_files().unwrap_or_default();
            let e = &mut self.e.zip;
            e.a_archiver.extend(plus.into_iter().filter(|p| !e.a_archiver.contains(p)).collect::<Vec<_>>());
        }
        if creer {
            let (lot, dest) = (self.e.zip.a_archiver.clone(), self.e.zip.cree.clone());
            let source = lot[0].clone();
            let tache: Tache = (nom(&dest), Box::new(move |cb| archives::compresser(&lot, &dest, cb).map(Produit::Zip)));
            self.lancer(vec![tache], "On crée l'archive...", vec![source]);
        }
    }

    // ---------------- panneau : analyse de sécurité
    pub fn choisir_dossier_scan(&mut self, d: PathBuf) {
        if self.occupe() {
            return;
        }
        self.e.scan = EtatScan { dossier: Some(d), resultat: None, choisi: None };
        self.aller(Outil::Securite);
    }

    fn p_securite(&mut self, ui: &mut Ui) {
        entete(ui, "Analyse de sécurité", "Choisissez un dossier : Windows Defender l'analyse, puis quelques signaux simples sont vérifiés.");
        let largeur_gauche = gauche(ui);
        let (mut choisir, mut analyser) = (false, false);
        ui.horizontal_top(|ui| {
            colonne(ui, largeur_gauche, |ui| match &self.e.scan.resultat {
                None => {
                    carte(ui, SOFT, SOFT_LINE, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0);
                            icone(ui, "⛨", ROUGE_PALE, ROUGE, 56.0);
                            ui.add_space(4.0);
                            ui.label(gras("Aucune analyse pour l'instant", 17.0, TXT));
                            ui.label(t("Choisissez un dossier à droite, ou glissez-le sur la fenêtre, puis lancez l'analyse.", 13.0, MUTED));
                            ui.add_space(24.0);
                        });
                    });
                }
                Some(_) => self.resume_scan(ui),
            });
            ui.add_space(12.0);
            colonne(ui, REGLAGES, |ui| {
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras("Dossier à analyser", 14.5, TXT));
                    match &self.e.scan.dossier {
                        Some(d) => cadre_chemin(ui, &d.display().to_string(), TXT2),
                        None => cadre_chemin(ui, "aucun dossier choisi", MUTED),
                    }
                    choisir = bouton(ui, "Choisir un dossier", Bouton::Normal, true, true).clicked();
                    note(ui, "ou glissez un dossier sur la fenêtre.");
                });
                ui.add_space(4.0);
                analyser = ui.add_enabled_ui(self.travail.is_none(), |ui| bouton(ui, "⛨  Lancer l'analyse", Bouton::Primaire, false, true)).inner.clicked();
                self.progression(ui);
                ui.add_space(4.0);
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras("Niveaux", 14.5, TXT));
                    for (g, texte) in [(Gravite::Menace, "trouvée par Defender"), (Gravite::Suspect, "nom ou contenu trompeur"), (Gravite::AVerifier, "programme, script, macros")] {
                        let (fond_, encre) = couleurs_gravite(g);
                        ui.horizontal(|ui| {
                            egui::Frame::new().fill(fond_).inner_margin(egui::Margin::symmetric(7, 1)).show(ui, |ui| ui.label(gras(g.nom(), 12.0, encre)));
                            ui.label(t(texte, 12.0, TXT2));
                        });
                    }
                });
                ui.add_space(4.0);
                carte(ui, ROUGE_PALE, ROUGE_PALE, |ui| {
                    ui.label(t("Les signaux locaux sont des indices, pas un verdict : ils ne remplacent pas un antivirus. Rien n'est supprimé ni déplacé.", 12.0, ROUGE_TXT));
                });
            });
        });
        if choisir {
            if let Some(d) = rfd::FileDialog::new().set_title("Quel dossier analyser ?").pick_folder() {
                self.choisir_dossier_scan(d);
            }
        }
        if analyser {
            match self.e.scan.dossier.clone() {
                None => self.toast("Choisissez d'abord un dossier à analyser."),
                Some(d) if !d.is_dir() => self.toast(format!("« {} » n'existe plus.", d.display())),
                Some(d) => {
                    let src = d.clone();
                    let tache: Tache = (nom(&d), Box::new(move |cb| securite::analyser(&src, securite::trouver_mpcmdrun().as_deref(), cb).map(Produit::Scan)));
                    self.lancer(vec![tache], "On analyse le dossier...", vec![d]);
                }
            }
        }
    }

    fn resume_scan(&mut self, ui: &mut Ui) {
        let Some(r) = &self.e.scan.resultat else { return };
        let suspect = r.signaux.iter().any(|s| s.gravite == Gravite::Suspect);
        let (fond_, encre, glyphe) = match r.defender {
            Defender::Menaces => (ROUGE_PALE, ROUGE, "!"),
            Defender::Indisponible => (AMBRE_PALE, AMBRE, "?"),
            Defender::Rien if suspect => (AMBRE_PALE, AMBRE, "!"),
            Defender::Rien => (VERT_PALE, VERT, "✓"),
        };
        carte(ui, CARD, SOFT_LINE, |ui| {
            ui.horizontal(|ui| {
                let (rond, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                ui.painter().circle_filled(rond.center(), 20.0, fond_);
                ui.painter().text(rond.center(), Align2::CENTER_CENTER, glyphe, police_gras(18.0), encre);
                ui.vertical(|ui| {
                    ui.label(gras(r.message_defender(), 16.0, TXT));
                    ui.label(mono(r.resume(), 11.5, MUTED));
                    if r.defender == Defender::Indisponible && !r.detail.is_empty() {
                        note(ui, &format!("({})", r.detail.chars().take(90).collect::<String>()));
                    }
                });
            });
        });
        ui.add_space(8.0);
        if r.signaux.is_empty() {
            carte(ui, VERT_PALE, VERT_PALE, |ui| {
                ui.label(t("Aucun signal local : rien de suspect dans ce dossier.", 13.0, VERT));
            });
            return;
        }
        let mut choisi = self.e.scan.choisi;
        let mut ouvrir = false;
        egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            let colonnes = [("Gravité", Some(96.0)), ("Fichier", Some(230.0)), ("Raison", None)];
            tete_tableau(ui, &colonnes);
            egui::ScrollArea::vertical().id_salt("scan").max_height(336.0).min_scrolled_height(336.0).auto_shrink([false, true]).show_rows(ui, 28.0, r.signaux.len(), |ui, rangees| {
                for i in rangees {
                    let s = &r.signaux[i];
                    let (rect, rep) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                    if choisi == Some(i) || rep.hovered() {
                        ui.painter().rect_filled(rect, 0, if choisi == Some(i) { ACCENT_PALE } else { SOFT });
                    }
                    let c = cellules(rect, &colonnes);
                    // « À vérifier » reste en noir : c'est le niveau le plus courant, il ne doit pas crier
                    let encre = if s.gravite == Gravite::AVerifier { TXT } else { couleurs_gravite(s.gravite).1 };
                    let relatif = s.chemin.strip_prefix(&r.dossier).unwrap_or(&s.chemin).display().to_string();
                    cellule(ui, c[0], &format!("● {}", s.gravite.nom()), police_gras(12.5), encre, false);
                    cellule(ui, c[1], &relatif, FontId::proportional(13.0), TXT, false);
                    cellule(ui, c[2], &s.raison, FontId::proportional(13.0), TXT2, false);
                    if rep.clicked() {
                        choisi = Some(i);
                    }
                    ouvrir |= rep.double_clicked();
                }
            });
        });
        ui.add_space(6.0);
        // la raison est souvent plus longue que sa colonne : la ligne choisie est lue en entier ici
        match choisi.and_then(|i| r.signaux.get(i)) {
            Some(s) => ui.label(t(format!("{} · {}\n{}", s.gravite.nom(), s.chemin.display(), s.raison), 12.0, TXT2)),
            None => ui.label(t("Cliquez sur une ligne pour lire le détail.", 12.0, TXT2)),
        };
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ouvrir |= bouton(ui, "Ouvrir l'emplacement", Bouton::Normal, true, false).clicked();
            ui.label(t("Rien n'est supprimé ni déplacé : vous décidez.", 12.0, MUTED));
        });
        let cible = choisi.and_then(|i| r.signaux.get(i)).map(|s| s.chemin.clone());
        self.e.scan.choisi = choisi;
        if ouvrir {
            match cible {
                None => self.toast("Cliquez d'abord sur une ligne de la liste."),
                Some(c) if c.is_file() => moteur::montrer_dans_explorateur(&c),
                Some(c) => moteur::ouvrir_dossier(if c.is_dir() { &c } else { c.parent().unwrap_or(&c) }),
            }
        }
    }

    // ---------------- panneau : QR code
    fn p_qr(&mut self, ui: &mut Ui) {
        entete(ui, "QR code", "Un lien, un texte ou les réglages de votre Wi-Fi, à scanner avec un téléphone. Tout se fait sur cet ordinateur.");
        let e = &mut self.e.qr;
        let contenu = match e.wifi {
            true if e.reseau.trim().is_empty() => String::new(),
            true => outils::wifi(e.reseau.trim(), &e.mdp, e.ouvert),
            false => e.texte.trim().to_string(),
        };
        let sombre = COULEURS_QR[e.couleur].1;
        let cle = format!("{contenu}\n{}", e.couleur);
        if e.code.as_ref().map(|c| &c.0) != Some(&cle) {
            // une case = un pixel, agrandi sans lissage à l'affichage : net à toutes les tailles
            let code = outils::qr(&contenu).map(|q| {
                let im = q.image(1, sombre, [255, 255, 255]);
                let pixels = egui::ColorImage::from_rgb([im.width() as usize, im.height() as usize], im.as_raw());
                (self.ctx.load_texture("qr", pixels, egui::TextureOptions::NEAREST), q)
            });
            e.code = Some((cle, code));
        }
        let largeur_gauche = gauche(ui);
        let mut action = None;
        ui.horizontal_top(|ui| {
            colonne(ui, largeur_gauche, |ui| {
                let e = &self.e.qr;
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.vertical_centered(|ui| match e.code.as_ref().map(|c| &c.1) {
                        Some(Ok((tex, q))) => {
                            ui.add_space(8.0);
                            let (rect, _) = ui.allocate_exact_size(vec2(320.0, 320.0), Sense::hover());
                            ui.painter().image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), BLANC);
                            ui.painter().rect_stroke(rect, 0, Stroke::new(1.0, SOFT_LINE), StrokeKind::Outside);
                            ui.add_space(6.0);
                            let n = contenu.chars().count();
                            ui.label(mono(format!("{n} caractère{} · {1} × {1} cases", pluriel(n), q.cote), 12.0, MUTED));
                        }
                        autre => {
                            ui.add_space(140.0);
                            let message = match autre {
                                Some(Err(m)) if !contenu.is_empty() => m.as_str(),
                                _ if e.wifi => "Écrivez le nom du réseau Wi-Fi : le QR code apparaît ici.",
                                _ => "Écrivez un lien ou un texte : le QR code apparaît ici.",
                            };
                            ui.label(t(message, 13.5, MUTED));
                            ui.add_space(140.0);
                        }
                    });
                });
            });
            ui.add_space(12.0);
            colonne(ui, REGLAGES, |ui| {
                let e = &mut self.e.qr;
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras("Contenu", 14.5, TXT));
                    ui.horizontal(|ui| {
                        if bascule(ui, "Texte ou lien", !e.wifi) {
                            e.wifi = false;
                        }
                        if bascule(ui, "Wi-Fi", e.wifi) {
                            e.wifi = true;
                        }
                    });
                    ui.add_space(2.0);
                    if e.wifi {
                        note(ui, "Nom du réseau");
                        ui.add(egui::TextEdit::singleline(&mut e.reseau).desired_width(f32::INFINITY));
                        ui.add_enabled_ui(!e.ouvert, |ui| {
                            note(ui, "Mot de passe");
                            ui.add(egui::TextEdit::singleline(&mut e.mdp).desired_width(f32::INFINITY).font(FontId::monospace(13.0)));
                        });
                        ui.checkbox(&mut e.ouvert, t("Réseau sans mot de passe", 13.0, TXT2));
                        note(ui, "Le téléphone qui scanne se connecte sans rien taper. Le mot de passe est lisible dans le code : ne l'affichez pas n'importe où.");
                    } else {
                        ui.add(egui::TextEdit::multiline(&mut e.texte).desired_width(f32::INFINITY).desired_rows(4).hint_text("https://…"));
                    }
                });
                ui.add_space(4.0);
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.label(gras("Apparence", 14.5, TXT));
                    ui.horizontal_wrapped(|ui| {
                        for (i, (texte, _)) in COULEURS_QR.iter().enumerate() {
                            ui.radio_value(&mut e.couleur, i, t(*texte, 13.0, TXT2));
                        }
                    });
                    note(ui, "Taille de l'image");
                    ui.horizontal_wrapped(|ui| {
                        for px in [300, 600, 1200] {
                            ui.radio_value(&mut e.taille, px, mono(format!("{px} px"), 12.0, TXT2));
                        }
                    });
                    note(ui, "Fond blanc, toujours : un code clair sur fond sombre se lit mal.");
                });
                ui.add_space(4.0);
                ui.add_enabled_ui(matches!(e.code, Some((_, Ok(_)))), |ui| {
                    if bouton(ui, "Enregistrer en PNG", Bouton::Primaire, false, true).clicked() {
                        action = Some("png");
                    }
                    ui.add_space(2.0);
                    if bouton(ui, "Enregistrer en SVG", Bouton::Normal, true, true).on_hover_text("Vectoriel : net à n'importe quelle taille d'impression").clicked() {
                        action = Some("svg");
                    }
                    ui.add_space(2.0);
                    if bouton(ui, "Copier l'image", Bouton::Normal, true, true).clicked() {
                        action = Some("copier");
                    }
                });
                self.progression(ui);
            });
        });
        let Some(action) = action else { return };
        let e = &self.e.qr;
        let Some((_, Ok((_, q)))) = &e.code else { return };
        let image = q.image(e.taille, sombre, [255, 255, 255]);
        if action == "copier" {
            self.ctx.copy_image(egui::ColorImage::from_rgb([image.width() as usize, image.height() as usize], image.as_raw()));
            return self.toast(format!("Image copiée ({0} × {0} px)", image.width()));
        }
        let Some(cible) = rfd::FileDialog::new().set_title("Enregistrer le QR code").set_file_name(format!("qrcode.{action}")).add_filter(action.to_uppercase(), &[action]).save_file() else { return };
        let ecrit = if action == "svg" { std::fs::write(&cible, q.svg(sombre, [255, 255, 255])).map_err(|e| e.to_string()) } else { image.save(&cible).map_err(|e| e.to_string()) };
        match ecrit {
            Ok(()) => {
                let taille = cible.metadata().map_or(0, |m| m.len());
                self.bilan = Some(crate::Bilan { titre: "C'est prêt !".into(), detail: format!("« {} » · {}\ndans « {} »", nom(&cible), poids(taille), cible.parent().unwrap_or(&cible).display()), montrer: Some(cible), ..Default::default() });
            }
            Err(err) => self.toast(format!("Enregistrement impossible : {err}")),
        }
    }

    // ---------------- panneau : mots de passe
    pub fn tirer_mdp(&mut self) {
        let e = &mut self.e.mdp;
        match e.recette.tirer() {
            Ok(m) => (e.mot, e.erreur) = (m, None),
            Err(err) => (e.mot, e.erreur) = (String::new(), Some(err)),
        }
    }

    fn p_mdp(&mut self, ui: &mut Ui) {
        entete(ui, "Mots de passe", "Un mot de passe tiré au hasard, impossible à deviner. À ranger dans un gestionnaire de mots de passe.");
        let largeur_gauche = gauche(ui);
        let (mut copier, mut autre) = (false, false);
        let avant = self.e.mdp.recette;
        ui.horizontal_top(|ui| {
            let e = &mut self.e.mdp;
            colonne(ui, largeur_gauche, |ui| {
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    ui.add_space(18.0);
                    match &e.erreur {
                        Some(err) => ui.label(t(err, 14.5, ROUGE)),
                        None => ui.add(egui::Label::new(mono(&e.mot, 24.0, TXT)).wrap_mode(egui::TextWrapMode::Wrap)),
                    };
                    ui.add_space(14.0);
                    let bits = e.recette.entropie();
                    let force = outils::solidite(bits);
                    let encre = match force {
                        "faible" => ROUGE,
                        "moyen" => AMBRE,
                        _ => VERT,
                    };
                    ui.horizontal(|ui| {
                        ui.label(gras(format!("{force}"), 13.5, encre));
                        ui.label(mono(format!("· environ {} bits d'entropie", bits.round()), 12.0, MUTED)).on_hover_text("Chaque bit en plus double le nombre d'essais nécessaires pour le deviner.");
                    });
                    ui.add_space(6.0);
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(e.erreur.is_none(), |ui| copier = bouton(ui, "Copier", Bouton::Primaire, false, false).clicked());
                    autre = bouton(ui, "Un autre", Bouton::Normal, false, false).clicked();
                });
                ui.add_space(10.0);
                note(ui, "Tiré sur cet ordinateur par le générateur aléatoire de Windows. Rien n'est envoyé sur internet, rien n'est gardé par Workbench : une fois la fenêtre fermée, ce mot de passe n'existe plus que là où vous l'avez collé.");
            });
            ui.add_space(12.0);
            colonne(ui, REGLAGES, |ui| {
                carte(ui, SOFT, SOFT_LINE, |ui| {
                    let r = &mut e.recette;
                    ui.horizontal(|ui| {
                        ui.label(gras("Longueur", 14.5, TXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(mono(format!("{} caractères", r.longueur), 13.0, ACCENT)));
                    });
                    let mut longueur = r.longueur as f32;
                    curseur(ui, &mut longueur, 6.0..=64.0, 1.0);
                    r.longueur = longueur as usize;
                    ui.add_space(4.0);
                    ui.label(gras("Caractères", 14.5, TXT));
                    for (coche, texte) in [(&mut r.minuscules, "Minuscules  a-z"), (&mut r.majuscules, "Majuscules  A-Z"), (&mut r.chiffres, "Chiffres  0-9"), (&mut r.symboles, "Symboles  ! @ # $ % & * + - = ? _")] {
                        ui.checkbox(coche, t(texte, 13.0, TXT2));
                    }
                    ui.add_space(4.0);
                    ui.checkbox(&mut r.sans_ambigus, t("Sans les sosies  0 O o 1 l I", 13.0, TXT2)).on_hover_text("Utile si le mot de passe doit être recopié à la main.");
                });
            });
        });
        if autre || self.e.mdp.recette != avant {
            self.tirer_mdp();
        }
        if copier {
            self.ctx.copy_text(self.e.mdp.mot.clone());
            self.toast("Mot de passe copié");
        }
    }

    // ---------------- panneau : empreintes
    pub fn choisir_empreinte(&mut self, p: PathBuf) {
        if self.occupe() {
            return;
        }
        self.e.emp = EtatEmp { fichier: Some(p.clone()), resultat: None, attendue: std::mem::take(&mut self.e.emp.attendue) };
        let src = p.clone();
        let tache: Tache = (nom(&p), Box::new(move |cb| outils::empreintes(&src, cb).map(|e| Produit::Empreintes(src.clone(), e))));
        self.lancer(vec![tache], "On calcule les empreintes...", vec![p]);
    }

    fn p_empreintes(&mut self, ui: &mut Ui) {
        entete(ui, "Empreintes", "L'empreinte d'un fichier change si un seul octet change : comparez-la à celle du site pour savoir si le téléchargement est le bon.");
        let choisir = |app: &mut App| {
            if let Some(p) = rfd::FileDialog::new().set_title("De quel fichier calculer l'empreinte ?").pick_file() {
                app.choisir_empreinte(p);
            }
        };
        let Some(fichier) = self.e.emp.fichier.clone() else {
            if zone_depot(ui, "Glissez un fichier ici", "ou cliquez pour le choisir", &[("N'IMPORTE QUEL FICHIER", MUTED, SOFT, SOFT_LINE)]) {
                choisir(self);
            }
            return;
        };
        let mut autre = false;
        egui::Frame::new().fill(SOFT).stroke(Stroke::new(1.0, SOFT_LINE)).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                icone(ui, "#", ARDOISE_PALE, ARDOISE, 30.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(gras(nom(&fichier), 14.5, TXT));
                    ui.label(t(fichier.parent().unwrap_or(&fichier).display().to_string(), 12.0, MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| autre = bouton(ui, "Autre fichier", Bouton::Normal, true, false).clicked());
            });
        });
        if autre {
            choisir(self);
        }
        self.progression(ui);
        let Some((_, e)) = self.e.emp.resultat.clone().filter(|(p, _)| *p == fichier) else { return };
        ui.add_space(4.0);
        let mut copie = None;
        carte(ui, CARD, LINE, |ui| {
            ui.label(mono(format!("{} · {} octets", poids(e.taille), e.taille), 11.5, MUTED));
            for (algo, valeur) in [("SHA-256", &e.sha256), ("SHA-1", &e.sha1), ("MD5", &e.md5)] {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(64.0, 20.0), egui::Label::new(gras(algo, 13.0, TXT2)));
                    if bouton(ui, "Copier", Bouton::Normal, true, false).clicked() {
                        copie = Some((algo, valeur.clone()));
                    }
                    ui.add(egui::Label::new(mono(valeur, 12.5, TXT)).wrap_mode(egui::TextWrapMode::Wrap));
                });
            }
        });
        if let Some((algo, valeur)) = copie {
            self.ctx.copy_text(valeur);
            self.toast(format!("{algo} copiée"));
        }
        ui.add_space(10.0);
        ui.label(gras("Vérifier", 14.5, TXT));
        ui.add(egui::TextEdit::singleline(&mut self.e.emp.attendue).desired_width(f32::INFINITY).font(FontId::monospace(13.0)).hint_text("Collez ici l'empreinte donnée par le site"));
        let attendue = self.e.emp.attendue.trim();
        if !attendue.is_empty() {
            ui.add_space(4.0);
            match e.compare(attendue) {
                Some(algo) => carte(ui, VERT_PALE, VERT_PALE, |ui| ui.label(gras(format!("✓  Identique ({algo}) : ce fichier est bien celui annoncé."), 13.5, VERT))),
                None => carte(ui, ROUGE_PALE, ROUGE_PALE, |ui| ui.label(gras("✕  Différente : ce n'est pas le fichier annoncé, ou il a été abîmé pendant le téléchargement.", 13.5, ROUGE_TXT))),
            };
        }
        ui.add_space(8.0);
        note(ui, "SHA-256 est l'empreinte à préférer. MD5 et SHA-1 sont là parce que des sites les publient encore : elles détectent un fichier abîmé, pas une falsification volontaire.");
    }
}

/// (fond, encre) de l'étiquette d'une gravité.
fn couleurs_gravite(g: Gravite) -> (Color32, Color32) {
    match g {
        Gravite::Menace => (ROUGE_PALE, ROUGE),
        Gravite::Suspect => (AMBRE_PALE, AMBRE),
        Gravite::AVerifier => (SOFT_LINE, TXT2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_et_minutage() {
        assert_eq!(lire_px("1 234"), Some(1234));
        assert_eq!(lire_px("1234,6"), Some(1235));
        assert_eq!(lire_px("0"), Some(1));
        assert_eq!(lire_px("999999"), Some(MAX_COTE));
        assert_eq!(lire_px("abc"), None);
        assert_eq!(lire_px(""), None);
        assert_eq!(minutage_fin(65.34), "1:05,3");
        assert_eq!(minutage_fin(0.0), "0:00,0");
    }

    #[test]
    fn arborescence_du_zip() {
        let e = |nom: &str, dossier: bool, chiffre: bool| archives::Entree { nom: nom.into(), taille: 10, date: Some((2026, 11, 10, 9, 5, 0)), dossier, chiffre, refus: archives::raison_refus(nom) };
        // « b/c/d.txt » sans entrée pour ses dossiers : ils sont créés au passage
        let l = lignes_zip(&[e("a.txt", false, false), e("b/", true, false), e("b/c/d.txt", false, false), e("../x", false, false), e("b/secret.txt", false, true)]);
        let vu: Vec<(String, usize, bool)> = l.iter().map(|l| (l.texte.clone(), l.niveau, l.attenue)).collect();
        assert_eq!(
            vu,
            [
                ("a.txt".to_string(), 0, false),
                ("b/".into(), 0, false),
                ("c/".into(), 1, false),
                ("d.txt".into(), 2, false),
                ("secret.txt  · chiffré, ignoré".into(), 1, true),
                ("../x  · refusé : remonte hors du dossier (« .. »)".into(), 0, true),
            ]
        );
        assert_eq!((l[1].membre.as_str(), l[2].membre.as_str(), l[3].membre.as_str()), ("b/", "b/c/", "b/c/d.txt"));
        assert_eq!(l[0].date, "10/11/2026 09:05");
    }
}

use crate::bureau::{self, OnlyOffice};
use crate::calque::Rvb;
use crate::catalogue::{accepte, Outil, P};
use crate::cote::lien_onlyoffice;
use crate::dessin::*;
use crate::moteur::{self, ext, libre, nom, pluriel, poids, tige, Erreur, Res, Tmp};
use crate::panneaux::{colonne, entete, gauche, note};
use crate::pdf::{self, Avance, Forme, Objet, Saisie};
use crate::pdfium::{self, Doc, Mot};
use crate::{ocr, App, Msg, Produit, Tache};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontFamily, FontId, Key, Layout, Modifiers, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextureHandle, Ui};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

pub enum Demande {
    Ouvrir(PathBuf),
    Page(ClePage),
}
pub type ClePage = (PathBuf, usize, u32);

pub fn rendeur(tx: mpsc::Sender<Msg>, ctx: egui::Context) -> mpsc::Sender<Demande> {
    let (demandes, rx) = mpsc::channel::<Demande>();
    std::thread::spawn(move || {
        let mut ouvert: Option<(PathBuf, Doc)> = None;
        let mut pile = Vec::new();
        while let Ok(d) = rx.recv() {
            pile.push(d);
            loop {
                pile.extend(rx.try_iter());
                let reponse = match pile.pop() {
                    None => break,
                    Some(Demande::Ouvrir(p)) => {
                        let r = Doc::ouvrir(&p, "").map_err(|e| e.to_string()).map(|d| {
                            let tailles = d.tailles.clone();
                            ouvert = Some((p.clone(), d));
                            tailles
                        });
                        Msg::PdfOuvert(p, r)
                    }
                    Some(Demande::Page(cle)) => {
                        if ouvert.as_ref().is_none_or(|o| o.0 != cle.0) {
                            ouvert = Doc::ouvrir(&cle.0, "").ok().map(|d| (cle.0.clone(), d));
                        }
                        let im = ouvert.as_ref().and_then(|(_, d)| d.rendre(cle.1, cle.2 as f32 / d.tailles.get(cle.1)?.0).ok());
                        Msg::PdfPage(cle, im.map(|i| egui::ColorImage::from_rgb([i.width() as usize, i.height() as usize], &i.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<u8>>())))
                    }
                };
                if tx.send(reponse).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        }
    });
    demandes
}

pub enum Etat {
    EnCours,
    Pret(Vec<(f32, f32)>),
    Verrou(Option<String>),
    Rate(String),
}
pub struct Document {
    pub chemin: PathBuf,
    travail: PathBuf,
    etat: Etat,
}
impl Document {
    fn tailles(&self) -> Option<&[(f32, f32)]> {
        if let Etat::Pret(t) = &self.etat {
            Some(t)
        } else {
            None
        }
    }
}

type Place = (usize, usize, i32);
pub type ResultatApercu = Result<(PathBuf, Vec<(f32, f32)>), String>;

pub enum Lecture {
    Rien,
    EnCours,
    Rate(String),
    Champs(Vec<pdf::Champ>),
    Infos([String; 4]),
    Signets(Vec<pdf::Signet>),
    Analyse(Vec<(String, String)>),
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Geste {
    #[default]
    Rien,
    Creer,
    Deplacer((f32, f32)),
    Tirer,
}

#[derive(Default)]
pub struct Edition {
    page: usize,
    mode: usize,
    objets: Vec<(usize, Objet)>,
    choisi: Option<usize>,
    geste: Geste,
    ecrire: bool,
    montrer: bool,
    signature: Option<(Forme, f32)>,
    cahier: Option<Vec<Vec<(f32, f32)>>>,
}

pub struct Reglages {
    pages: String,
    decoupe: usize,
    tous_les: usize,
    par: usize,
    grille: usize,
    vertical: bool,
    format: usize,
    rogner: bool,
    marges: [f32; 4],
    filigrane: String,
    logo: Option<(String, Arc<image::RgbaImage>)>,
    angle: usize,
    largeur: f32,
    opacite: f32,
    couleur: usize,
    dessous: bool,
    place: usize,
    modele: usize,
    debut: i32,
    sauter: bool,
    cases: [String; 6],
    corps: f32,
    calque: Option<PathBuf>,
    repeter: bool,
    niveau: usize,
    mdp: String,
    voir: bool,
    permis: [bool; 3],
    langue: usize,
    tout_lire: bool,
    png: bool,
    dpi: usize,
    gris: bool,
    a4: bool,
    un_seul: bool,
    trait_: f32,
    texte: f32,
    cherche: String,
    url: String,
}
impl Default for Reglages {
    fn default() -> Self {
        Reglages {
            pages: String::new(),
            decoupe: 0,
            tous_les: 2,
            par: 2,
            grille: 0,
            vertical: true,
            format: 0,
            rogner: true,
            marges: [10.0; 4],
            filigrane: "BROUILLON".into(),
            logo: None,
            angle: 45,
            largeur: 70.0,
            opacite: 25.0,
            couleur: 0,
            dessous: false,
            place: 4,
            modele: 0,
            debut: 1,
            sauter: false,
            cases: Default::default(),
            corps: 10.0,
            calque: None,
            repeter: true,
            niveau: 1,
            mdp: String::new(),
            voir: false,
            permis: [true; 3],
            langue: 0,
            tout_lire: false,
            png: false,
            dpi: 1,
            gris: false,
            a4: true,
            un_seul: true,
            trait_: 2.0,
            texte: 14.0,
            cherche: String::new(),
            url: String::new(),
        }
    }
}

const FORMATS: [(&str, (f32, f32)); 4] = [("A4", pdf::A4), ("A3", (841.89, 1190.55)), ("A5", (419.53, 595.28)), ("Lettre US", (612.0, 792.0))];
const COULEURS: [(&str, Rvb); 5] = [("Rouge", [0xD8, 0x32, 0x1C]), ("Noir", [0x14, 0x16, 0x18]), ("Bleu", [0x1D, 0x4F, 0xC4]), ("Vert", [0x1B, 0x7A, 0x43]), ("Jaune", [0xFF, 0xDD, 0x33])];
const DPIS: [f32; 3] = [100.0, 150.0, 300.0];
const GRILLES: [(usize, usize); 5] = [(2, 1), (1, 2), (2, 2), (3, 3), (4, 4)];
const MODELES: [&str; 4] = ["{page}", "{page} / {total}", "Page {page}", "Page {page} sur {total}"];

pub struct Atelier {
    pub docs: Vec<Document>,
    places: Vec<Place>,
    historique: Vec<Vec<Place>>,
    choisies: BTreeSet<usize>,
    ancre: Option<usize>,
    prise: bool,
    modifie: bool,
    textures: HashMap<ClePage, (u64, Option<TextureHandle>)>,
    pub demandes: mpsc::Sender<Demande>,
    tmp: Option<Tmp>,
    compteur: usize,
    figes: usize,
    sauve: (usize, usize, usize),
    pub r: Reglages,
    apercu: Option<(String, ResultatApercu)>,
    apercu_en_cours: bool,
    pub lecture: Lecture,
    lu_pour: Option<(P, PathBuf)>,
    pub e: Edition,
    pub ecarts: Option<(PathBuf, PathBuf, Vec<pdf::Ecart>)>,
    pub trouvailles: Option<(String, Vec<pdf::Trouvaille>, Vec<String>)>,
    trouvaille: usize,
    langues: Vec<(String, String)>,
}

#[derive(Clone)]
struct Operation {
    cle: String,
    suffixe: String,
    apercu: bool,
    f: Arc<dyn Fn(&Path, &str, &Path, Avance) -> Res<()> + Send + Sync>,
}

pub fn disposer(tailles: &[(f32, f32)], large: f32, cible: f32) -> (Vec<Rect>, f32) {
    const VIDE: f32 = 34.0;
    let cible = cible.min(large - VIDE).max(80.0);
    let n = (((large - VIDE + VIDE) / (cible + VIDE)).floor() as usize).clamp(1, tailles.len().max(1));
    let depart = (large - n as f32 * (cible + VIDE) + VIDE) / 2.0;
    let mut rects = Vec::with_capacity(tailles.len());
    let mut y = 18.0;
    for rangee in tailles.chunks(n) {
        let mut haut: f32 = 0.0;
        for (k, (l, h)) in rangee.iter().enumerate() {
            let echelle = (cible / l).min(cible * 1.6 / h);
            let t = vec2(l * echelle, h * echelle);
            rects.push(Rect::from_min_size(pos2(depart + k as f32 * (cible + VIDE) + (cible - t.x) / 2.0, y), t));
            haut = haut.max(t.y);
        }
        y += haut + 46.0;
    }
    (rects, y)
}

fn largeur_de_page(tailles: &[(f32, f32)], grand: bool) -> f32 {
    let couchees = tailles.iter().filter(|t| t.0 > t.1).count() * 2 > tailles.len();
    match tailles.len() {
        0 | 1 => 420.0,
        2 => 330.0,
        _ if grand || couchees => 330.0,
        _ => 212.0,
    }
}

pub fn deplacer<T: Clone>(v: &[T], choisies: &BTreeSet<usize>, vers: usize) -> (Vec<T>, BTreeSet<usize>) {
    let avant = (0..vers).filter(|i| !choisies.contains(i));
    let apres = (vers..v.len()).filter(|i| !choisies.contains(i));
    let debut = avant.clone().count();
    let ordre: Vec<usize> = avant.chain(choisies.iter().copied()).chain(apres).collect();
    (ordre.iter().map(|i| v[*i].clone()).collect(), (debut..debut + choisies.len()).collect())
}

pub fn ecrire_pages(choisies: &BTreeSet<usize>) -> String {
    let mut morceaux: Vec<(usize, usize)> = Vec::new();
    for i in choisies {
        match morceaux.last_mut().filter(|m| m.1 + 1 == *i) {
            Some(m) => m.1 = *i,
            None => morceaux.push((*i, *i)),
        }
    }
    morceaux.iter().map(|(a, b)| if a == b { (a + 1).to_string() } else { format!("{}-{}", a + 1, b + 1) }).collect::<Vec<_>>().join(", ")
}

fn rangement(p: P) -> bool {
    matches!(p, P::Reorganiser | P::Extraire | P::Supprimer | P::Pivoter)
}
fn edition(p: P) -> bool {
    matches!(p, P::Annoter | P::Signer | P::Noircir)
}

fn champ(ui: &mut Ui, texte: &mut String, large: f32, indice: &str) -> egui::Response {
    let nuit = ui.visuals().dark_mode;
    ui.add(egui::TextEdit::singleline(texte).align(egui::Align2::LEFT_CENTER).desired_width(large).margin(vec2(10.0, 7.0)).hint_text(t(indice, 13.5, if nuit { CRAIE2 } else { MUTED })))
}
fn dire(ui: &mut Ui, texte: impl Into<String>) {
    let encre = if ui.visuals().dark_mode { CRAIE2 } else { MUTED };
    ui.label(t(texte, 13.5, encre));
}
fn reglette(ui: &mut Ui, texte: &str, valeur: &mut f32, bornes: std::ops::RangeInclusive<f32>, pas: f64, unite: &str) {
    let large = ui.painter().layout_no_wrap(texte.into(), FontId::proportional(13.5), CRAIE).size().x;
    ui.allocate_ui_with_layout(vec2(large + 168.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().interact_size.y = 20.0;
        dire(ui, texte);
        ui.allocate_ui(vec2(106.0, 24.0), |ui| curseur(ui, valeur, bornes, pas));
        ui.add_sized(vec2(46.0, 20.0), egui::Label::new(t(format!("{valeur:.0} {unite}"), 13.5, CRAIE)));
    });
}
fn pastilles(ui: &mut Ui, choisie: &mut usize) {
    ui.allocate_ui_with_layout(vec2(COULEURS.len() as f32 * 28.0, 26.0), Layout::left_to_right(Align::Center), |ui| {
    ui.spacing_mut().item_spacing.x = 2.0;
    for (i, (nom_, [r, g, b])) in COULEURS.iter().enumerate() {
        let (rect, rep) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
        ui.painter().circle_filled(rect.center(), 9.0, Color32::from_rgb(*r, *g, *b));
        ui.painter().circle_stroke(rect.center(), 9.0, Stroke::new(1.0, NUIT3));
        if *choisie == i || rep.has_focus() {
            ui.painter().circle_stroke(rect.center(), 12.0, Stroke::new(2.0, CRAIE));
        }
        if rep.on_hover_text(*nom_).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *choisie = i;
        }
    }
    });
}
fn encre_de([r, g, b]: Rvb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn signature_de_photo(im: image::RgbaImage) -> image::RgbaImage {
    if im.pixels().any(|p| p[3] < 250) {
        return im;
    }
    let mut im = im;
    for p in im.pixels_mut() {
        let clair = (p[0] as f32 * 0.3 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11) / 255.0;
        p[3] = (((0.78 - clair) / 0.4).clamp(0.0, 1.0) * 255.0) as u8;
    }
    im
}

impl Atelier {
    pub fn nouveau(demandes: mpsc::Sender<Demande>) -> Self {
        Atelier {
            docs: vec![],
            places: vec![],
            historique: vec![],
            choisies: BTreeSet::new(),
            ancre: None,
            prise: false,
            modifie: false,
            textures: HashMap::new(),
            demandes,
            tmp: None,
            compteur: 0,
            figes: 0,
            sauve: (0, 0, 0),
            r: Reglages::default(),
            apercu: None,
            apercu_en_cours: false,
            lecture: Lecture::Rien,
            lu_pour: None,
            e: Edition::default(),
            ecarts: None,
            trouvailles: None,
            trouvaille: 0,
            langues: ocr::langues(),
        }
    }

    pub fn vider(&mut self) {
        self.r.mdp.clear();
        (self.figes, self.sauve) = (0, (0, 0, 0));
        self.docs.clear();
        self.textures.clear();
        self.tmp = None;
        self.r.calque = None;
        self.oublier_travail();
        (self.ecarts, self.trouvailles, self.trouvaille) = (None, None, 0);
        self.ranger();
    }
    fn oublier_travail(&mut self) {
        (self.lecture, self.lu_pour, self.apercu) = (Lecture::Rien, None, None);
        self.e = Edition { signature: self.e.signature.take(), ..Default::default() };
    }

    pub fn poser(&mut self, chemins: Vec<PathBuf>) {
        for p in chemins {
            if !self.docs.iter().any(|d| d.chemin == p) {
                let _ = self.demandes.send(Demande::Ouvrir(p.clone()));
                self.docs.push(Document { travail: p.clone(), chemin: p, etat: Etat::EnCours });
            }
        }
    }

    pub fn ouvert(&mut self, travail: PathBuf, r: Result<Vec<(f32, f32)>, String>) {
        let Some(k) = self.docs.iter().position(|d| d.travail == travail) else { return };
        self.docs[k].etat = match r {
            Ok(t) if t.is_empty() => Etat::Rate("Ce PDF ne contient aucune page.".into()),
            Ok(t) => {
                if !self.places.iter().any(|p| p.0 == k) {
                    self.places.extend((0..t.len()).map(|i| (k, i, 0)));
                    if !self.modifie {
                        self.places.sort_by_key(|p| p.0);
                    }
                }
                Etat::Pret(t)
            }
            Err(e) if e == pdfium::MDP_REQUIS => Etat::Verrou(None),
            Err(e) => Etat::Rate(e),
        };
    }

    fn ranger(&mut self) {
        self.places = self.docs.iter().enumerate().flat_map(|(k, d)| (0..d.tailles().map_or(0, <[_]>::len)).map(move |i| (k, i, 0))).collect();
        self.historique.clear();
        self.choisies.clear();
        (self.ancre, self.modifie, self.prise) = (None, false, false);
        self.r.pages.clear();
    }

    fn changer(&mut self, places: Vec<Place>, choisies: BTreeSet<usize>) {
        if places != self.places {
            let avant = std::mem::replace(&mut self.places, places);
            self.historique.push(avant);
            self.modifie = true;
        }
        self.choisir(choisies);
    }
    fn choisir(&mut self, choisies: BTreeSet<usize>) {
        self.r.pages = ecrire_pages(&choisies);
        self.choisies = choisies;
    }
    fn tourner(&mut self, quart: i32) {
        let mut p = self.places.clone();
        for (i, f) in p.iter_mut().enumerate() {
            if self.choisies.is_empty() || self.choisies.contains(&i) {
                f.2 = (f.2 + quart).rem_euclid(360);
            }
        }
        self.changer(p, self.choisies.clone());
    }
    fn enlever(&mut self) {
        if self.choisies.len() < self.places.len() {
            let p = self.places.iter().enumerate().filter(|(i, _)| !self.choisies.contains(i)).map(|x| *x.1).collect();
            self.changer(p, BTreeSet::new());
        }
    }
    fn decaler(&mut self, pas: isize) {
        let (Some(a), Some(z)) = (self.choisies.first(), self.choisies.last()) else { return };
        let vers = if pas < 0 { a.saturating_sub(1) } else { (z + 2).min(self.places.len()) };
        let (p, c) = deplacer(&self.places, &self.choisies, vers);
        self.changer(p, c);
    }
    fn annuler(&mut self) {
        if let Some(p) = self.historique.pop() {
            self.places = p;
            self.modifie = !self.historique.is_empty();
            self.choisir(BTreeSet::new());
        }
    }

    fn feuilles(&self, garder: impl Fn(usize) -> bool) -> Vec<pdf::Feuille> {
        self.places.iter().enumerate().filter(|(i, _)| garder(*i)).map(|(_, (d, page, tour))| pdf::Feuille { fichier: self.docs[*d].travail.clone(), page: *page, tour: *tour }).collect()
    }
    fn principal(&self) -> Option<PathBuf> {
        (self.docs.len() == 1).then(|| self.docs[0].travail.clone())
    }

    fn fichier_temporaire(&mut self, quoi: &str) -> Res<PathBuf> {
        if self.tmp.is_none() {
            self.tmp = Some(Tmp::nouveau()?);
        }
        self.compteur += 1;
        Ok(self.tmp.as_ref().unwrap().f(&format!("{quoi} {}.pdf", self.compteur)))
    }

    fn trace(&self) -> (usize, usize, usize) {
        (self.historique.len(), self.e.objets.len(), self.figes)
    }
    pub fn enregistre(&mut self) {
        self.sauve = self.trace();
    }
    pub fn a_perdre(&self) -> bool {
        self.trace() != self.sauve
    }

    fn figer_objets(&mut self) -> Res<()> {
        for k in 0..self.docs.len() {
            let objets: Vec<Objet> = self.e.objets.iter().filter(|o| o.0 == k).map(|o| o.1.clone()).collect();
            if objets.is_empty() {
                continue;
            }
            let (src, dst) = (self.docs[k].travail.clone(), self.fichier_temporaire("dessin")?);
            if objets.iter().any(|o| matches!(o.forme, Forme::Cache)) {
                pdf::noircir(&src, &objets, &dst, &|_| {})?;
            } else {
                pdf::dessiner(&src, &objets, &dst)?;
            }
            self.docs[k].travail = dst;
            self.e.objets.retain(|o| o.0 != k);
            self.reporter();
        }
        Ok(())
    }
    fn reporter(&mut self) {
        let perdu = self.a_perdre();
        self.figes += 1;
        if !perdu {
            self.enregistre();
        }
    }

    fn figer(&mut self) -> Res<()> {
        if !self.modifie {
            return Ok(());
        }
        let dst = self.fichier_temporaire("table")?;
        pdf::assembler(&self.feuilles(|_| true), self.principal().as_deref(), &dst)?;
        let tailles = Doc::ouvrir(&dst, "")?.tailles.clone();
        self.docs = vec![Document { chemin: self.docs[0].chemin.clone(), travail: dst, etat: Etat::Pret(tailles) }];
        self.reporter();
        self.ranger();
        if self.sauve.2 == self.figes {
            self.enregistre();
        }
        Ok(())
    }

    fn page(&mut self, ui: &Ui, chemin: &Path, page: usize, large: f32) -> Option<TextureHandle> {
        let image = ui.ctx().cumulative_frame_nr();
        let px = ((large * ui.ctx().pixels_per_point() / 80.0).ceil() as u32 * 80).min(2400);
        let cle = (chemin.to_path_buf(), page, px);
        if let Some((vu, tex)) = self.textures.get_mut(&cle) {
            *vu = image;
            if tex.is_some() {
                return tex.clone();
            }
        } else {
            if self.textures.len() > 160 {
                self.textures.retain(|_, v| v.0 + 2 >= image || v.1.is_none());
            }
            self.textures.insert(cle.clone(), (image, None));
            let _ = self.demandes.send(Demande::Page(cle));
        }
        self.textures.iter().find(|(k, v)| k.0 == chemin && k.1 == page && v.1.is_some()).and_then(|(_, v)| v.1.clone())
    }
    pub fn page_prete(&mut self, cle: ClePage, tex: Option<TextureHandle>) {
        if let Some(v) = self.textures.get_mut(&cle) {
            v.1 = tex;
        }
    }

    pub fn poids_total(&self) -> u64 {
        self.docs.iter().filter_map(|d| d.chemin.metadata().ok()).map(|m| m.len()).sum()
    }
    pub fn nombre_de_pages(&self) -> usize {
        self.places.len()
    }

    fn operation(&self, p: P, total: Option<i32>) -> Option<Operation> {
        macro_rules! op {
            ($suffixe:expr, $apercu:expr, $cle:expr, |$s:ident, $n:ident, $d:ident, $cb:ident| $corps:expr) => {
                Some(Operation { cle: format!("{p:?} {}", $cle), suffixe: $suffixe.to_string(), apercu: $apercu, f: Arc::new(move |$s: &Path, $n: &str, $d: &Path, $cb: Avance| $corps) })
            };
        }
        let r = &self.r;
        match p {
            P::Planche => {
                let par = r.par;
                op!(format!("{par} par feuille"), true, par, |s, _n, d, _cb| pdf::par_feuille(s, par, d))
            }
            P::Livret => op!("livret", true, "", |s, _n, d, _cb| pdf::livret(s, d)),
            P::Affiche => {
                let (c, l) = GRILLES[r.grille];
                op!("affiche", true, r.grille, |s, _n, d, _cb| pdf::affiche(s, c, l, d))
            }
            P::Format => {
                let (nom_, taille) = FORMATS[r.format];
                op!(nom_, true, nom_, |s, _n, d, _cb| pdf::format_de_page(s, taille, d))
            }
            P::Couper => {
                let v = r.vertical;
                op!("coupé", true, v, |s, _n, d, _cb| pdf::couper_en_deux(s, v, d))
            }
            P::Recadrer => {
                let (rogner, m) = (r.rogner, r.marges.map(|m| m * pdf::MM));
                op!("recadré", true, format!("{rogner} {:?}", if rogner { [0.0; 4] } else { m }), |s, _n, d, cb| {
                    if !rogner {
                        return pdf::recadrer(s, &[m], d);
                    }
                    let doc = Doc::ouvrir(s, "")?;
                    let n = doc.tailles.len();
                    let marges = (0..n)
                        .map(|i| {
                            cb(i as f32 / n as f32);
                            moteur::stop()?;
                            pdf::marges_blanches(&doc, i)
                        })
                        .collect::<Res<Vec<_>>>()?;
                    pdf::recadrer(s, &marges, d)
                })
            }
            P::Filigrane => {
                let marque = match &r.logo {
                    Some((_, im)) => pdf::Marque::Image(im.clone()),
                    None if r.filigrane.trim().is_empty() => return None,
                    None => pdf::Marque::Texte(r.filigrane.trim().into()),
                };
                let f = pdf::Filigrane { marque, angle: r.angle as f32, taille: r.largeur / 100.0, opacite: r.opacite / 100.0, couleur: COULEURS[r.couleur].1, dessous: r.dessous };
                op!("filigrane", true, format!("{} {:?} {} {} {} {} {}", r.filigrane, r.logo.as_ref().map(|l| &l.0), r.angle, r.largeur, r.opacite, r.couleur, r.dessous), |s, _n, d, _cb| pdf::filigrane(s, &f, d))
            }
            P::Numeroter | P::Entete => {
                let mut cases = r.cases.clone();
                if p == P::Numeroter {
                    cases = Default::default();
                    cases[r.place] = MODELES[r.modele].into();
                }
                if cases.iter().all(|c| c.trim().is_empty()) {
                    return None;
                }
                let cle = format!("{cases:?} {} {} {} {}", r.corps, r.couleur, r.debut, r.sauter);
                let b = pdf::Bandeau { cases, corps: r.corps, couleur: COULEURS[r.couleur].1, debut: if p == P::Numeroter { r.debut } else { 1 }, sauter_premiere: r.sauter, total };
                op!(if p == P::Numeroter { "numéroté" } else { "en-tête" }, true, cle, |s, n, d, _cb| pdf::bandeau(s, &b, n, d))
            }
            P::Superposer => {
                let autre = r.calque.clone()?;
                let (dessous, repeter) = (r.dessous, r.repeter);
                op!("superposé", true, format!("{autre:?} {dessous} {repeter}"), |s, _n, d, _cb| pdf::superposer(s, &autre, dessous, repeter, d))
            }
            P::Redresser => op!("redressé", true, "", |s, _n, d, cb| pdf::redresser(s, d, cb)),
            P::Gris => op!("gris", true, "", |s, _n, d, _cb| pdf::changer_couleurs(s, false, d)),
            P::Inverser => op!("inversé", true, "", |s, _n, d, _cb| pdf::changer_couleurs(s, true, d)),
            P::Pixelliser => {
                let (dpi, gris) = (DPIS[r.dpi], r.gris);
                op!("en images", true, format!("{dpi} {gris}"), |s, _n, d, cb| pdf::pixelliser(s, dpi, gris, d, cb))
            }
            P::Aplatir => op!("aplati", true, "", |s, _n, d, _cb| pdf::aplatir(s, d)),
            P::Compresser => {
                let niveau = r.niveau;
                op!("compressé", false, niveau, |s, _n, d, cb| pdf::compresser(s, niveau, d, cb))
            }
            P::Proteger => {
                let pr = pdf::Protection { mdp: r.mdp.clone(), imprimer: r.permis[0], copier: r.permis[1], modifier: r.permis[2] };
                op!("protégé", false, "", |s, _n, d, _cb| pdf::proteger(s, &pr, d))
            }
            P::Lire => {
                let (langue, tout) = (self.langues.get(r.langue)?.0.clone(), r.tout_lire);
                op!("texte", false, "", |s, _n, d, cb| pdf::reconnaitre(s, &langue, tout, d, cb).map(drop))
            }
            P::Effacer => op!("sans métadonnées", false, "", |s, _n, d, _cb| pdf::effacer_infos(s, d)),
            P::Reparer => op!("réparé", false, "", |s, _n, d, _cb| pdf::reparer(s, d)),
            P::Web => op!("web", false, "", |s, _n, d, _cb| pdf::pour_le_web(s, d)),
            P::EnTexte => op!("", false, "", |s, _n, d, _cb| pdf::vers_texte(s, d)),
            P::EnWord | P::EnHtml | P::EnEpub => op!("", false, "", |s, _n, d, cb| {
                let doc = Doc::ouvrir(s, "")?;
                if !(0..doc.tailles.len()).any(|i| doc.mots(i).is_ok_and(|m| !m.is_empty())) {
                    return Err(pdf::SANS_TEXTE.into());
                }
                bureau::convertir(s, d, cb).map(drop)
            }),
            P::Deverrouiller => {
                let ouverts: Vec<PathBuf> = self.docs.iter().map(|d| d.chemin.clone()).collect();
                op!("sans mot de passe", false, "", |s, _n, d, _cb| {
                    if pdf::chiffre(s) {
                        pdf::dechiffrer(s, "", d)
                    } else if ouverts.iter().any(|o| o == s) {
                        Err("Ce PDF n'a pas de mot de passe.".into())
                    } else {
                        std::fs::copy(s, d).map(drop).map_err(|e| e.to_string().into())
                    }
                })
            }
            _ => None,
        }
    }
}

fn extension(p: P) -> &'static str {
    match p {
        P::EnWord => "docx",
        P::EnHtml => "html",
        P::EnEpub => "epub",
        P::EnTexte => "txt",
        _ => "pdf",
    }
}

fn verbe(p: P) -> &'static str {
    match p {
        P::Compresser => "Compresser",
        P::Proteger => "Protéger",
        P::Lire => "Reconnaître le texte",
        P::EnWord => "Convertir en Word",
        P::EnHtml => "Convertir en HTML",
        P::EnEpub => "Convertir en EPUB",
        P::EnTexte => "Récupérer le texte",
        P::EnImages => "Exporter les images",
        P::Reparer => "Réparer",
        P::Effacer => "Effacer les métadonnées",
        P::Web => "Optimiser",
        P::Deverrouiller => "Enlever le mot de passe",
        P::Noircir => "Noircir et enregistrer",
        P::Fusionner => "Fusionner",
        P::Diviser => "Diviser",
        P::Creer => "Créer le PDF",
        P::Comparer => "Comparer",
        P::Chercher => "Chercher",
        P::Extraire => "Extraire ces pages",
        P::Supprimer => "Supprimer ces pages",
        _ => "Enregistrer une copie",
    }
}

impl App {
    fn en_fond(&self, f: impl FnOnce() -> Box<dyn FnOnce(&mut App) + Send> + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Suite(f()));
            ctx.request_repaint();
        });
    }

    pub fn quitter_rangement(&mut self, vers: P) -> bool {
        if !rangement(vers) && self.outil == Outil::Pdf(vers) {
            return true;
        }
        let figer = self.atelier.figer_objets().and_then(|()| if rangement(vers) { Ok(()) } else { self.atelier.figer() });
        if let Err(e) = figer {
            self.toast(e.to_string());
            return false;
        }
        self.depot.retain(|d| !d.pdf || self.atelier.docs.iter().any(|x| x.chemin == d.chemin));
        self.atelier.oublier_travail();
        self.atelier.r.couleur = matches!(vers, P::Numeroter | P::Entete | P::Signer) as usize;
        true
    }

    fn lots(&self, p: P) -> Vec<(PathBuf, PathBuf, usize)> {
        self.atelier.docs.iter().filter(|d| d.tailles().is_some() || (p == P::Reparer && matches!(d.etat, Etat::Rate(_)))).map(|d| (d.chemin.clone(), d.travail.clone(), d.tailles().map_or(0, <[_]>::len))).collect()
    }

    fn executer(&mut self, p: P) {
        let Some(op) = self.atelier.operation(p, None) else {
            return self.toast(match p {
                P::Superposer => "Choisissez d'abord le PDF à poser.",
                P::Lire => "Windows n'a aucune langue de reconnaissance installée.",
                _ => "Écrivez d'abord le texte à ajouter.",
            });
        };
        let mut taches: Vec<Tache> = Vec::new();
        let lots = self.lots(p);
        for (chemin, travail, _) in &lots {
            let (chemin, travail, f, suffixe) = (chemin.clone(), travail.clone(), op.f.clone(), op.suffixe.clone());
            taches.push((
                nom(&chemin),
                Box::new(move |cb| {
                    let dst = libre(&chemin.with_file_name(format!("{}.{}", format!("{} {suffixe}", tige(&chemin)).trim_end(), extension(p))));
                    match f(&travail, &tige(&chemin), &dst, cb) {
                        Ok(()) => Ok(Produit::Fichier(dst)),
                        Err(Erreur::Msg(m)) if m == pdf::DEJA_PETIT => Ok(Produit::Note(m)),
                        Err(e) => {
                            let _ = std::fs::remove_file(&dst);
                            Err(e)
                        }
                    }
                }),
            ));
        }
        self.lancer(taches, "Travail en cours", lots.into_iter().map(|l| l.0).collect());
    }

    fn une_tache(&mut self, source: PathBuf, f: impl FnOnce(&dyn Fn(f32)) -> Res<Produit> + Send + 'static) {
        self.lancer(vec![(nom(&source), Box::new(f))], "Travail en cours", vec![source]);
    }

    fn enregistrer_pages(&mut self, p: P) {
        let a = &self.atelier;
        let Some(source) = a.docs.first().map(|d| d.chemin.clone()) else { return };
        let (feuilles, suffixe) = match p {
            P::Extraire => (a.feuilles(|i| a.choisies.contains(&i)), "extrait"),
            P::Supprimer => (a.feuilles(|i| !a.choisies.contains(&i)), "allégé"),
            _ => (a.feuilles(|_| true), "modifié"),
        };
        if feuilles.is_empty() || (p == P::Supprimer && a.choisies.is_empty()) {
            return self.toast(if p == P::Supprimer && !feuilles.is_empty() { "Choisissez d'abord les pages à supprimer." } else if p == P::Extraire { "Choisissez d'abord les pages à extraire." } else { "Il ne resterait aucune page." });
        }
        let principal = a.principal();
        self.une_tache(source.clone(), move |_| {
            let dst = libre(&source.with_file_name(format!("{} {suffixe}.pdf", tige(&source))));
            pdf::assembler(&feuilles, principal.as_deref(), &dst).map(|()| Produit::Fichier(dst))
        });
    }

    fn parties(&self, n: usize) -> Result<Vec<Vec<usize>>, String> {
        let r = &self.atelier.r;
        match r.decoupe {
            0 => Ok((0..n).map(|i| vec![i]).collect()),
            1 => Ok((0..n).collect::<Vec<_>>().chunks(r.tous_les.max(1)).map(<[_]>::to_vec).collect()),
            _ => pdf::lire_pages(&r.pages, n),
        }
    }

    fn diviser(&mut self) {
        let mut taches: Vec<Tache> = Vec::new();
        let lots = self.lots(P::Diviser);
        for (chemin, travail, n) in &lots {
            let parties = match self.parties(*n) {
                Ok(p) => p,
                Err(e) => return self.toast(e),
            };
            let (chemin, travail) = (chemin.clone(), travail.clone());
            taches.push((
                nom(&chemin),
                Box::new(move |cb| {
                    let dossier = libre(&chemin.with_file_name(format!("{} divisé", tige(&chemin))));
                    std::fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
                    pdf::diviser(&travail, &parties, &dossier, &tige(&chemin), cb).map(Produit::Lot)
                }),
            ));
        }
        self.lancer(taches, "On divise le PDF", lots.into_iter().map(|l| l.0).collect());
    }

    fn en_images(&mut self) {
        let (png, dpi) = (self.atelier.r.png, DPIS[self.atelier.r.dpi]);
        let lots = self.lots(P::EnImages);
        let taches = lots
            .iter()
            .cloned()
            .map(|(chemin, travail, _)| -> Tache { (nom(&chemin), Box::new(move |cb| pdf::vers_images(&travail, png, dpi, chemin.parent().unwrap_or(&chemin), &tige(&chemin), cb).map(Produit::Lot))) })
            .collect();
        self.lancer(taches, "On enregistre les images", lots.into_iter().map(|l| l.0).collect());
    }

    fn enregistrer_objets(&mut self, p: P) {
        let mut par_doc: HashMap<usize, Vec<Objet>> = HashMap::new();
        for (d, o) in &self.atelier.e.objets {
            par_doc.entry(*d).or_default().push(o.clone());
        }
        if par_doc.is_empty() {
            return self.toast(match p {
                P::Noircir => "Tracez d'abord un rectangle sur ce qu'il faut cacher.",
                P::Signer => "Posez d'abord votre signature sur la page.",
                _ => "Ajoutez d'abord quelque chose sur la page.",
            });
        }
        let suffixe = match p {
            P::Noircir => "noirci",
            P::Signer => "signé",
            _ => "annoté",
        };
        let mut sources = Vec::new();
        let mut taches: Vec<Tache> = Vec::new();
        for (d, objets) in par_doc {
            let (chemin, travail) = (self.atelier.docs[d].chemin.clone(), self.atelier.docs[d].travail.clone());
            sources.push(chemin.clone());
            taches.push((
                nom(&chemin),
                Box::new(move |cb| {
                    let dst = libre(&chemin.with_file_name(format!("{} {suffixe}.pdf", tige(&chemin))));
                    if p == P::Noircir { pdf::noircir(&travail, &objets, &dst, cb) } else { pdf::dessiner(&travail, &objets, &dst) }?;
                    Ok(Produit::Fichier(dst))
                }),
            ));
        }
        self.lancer(taches, "On enregistre la copie", sources);
    }

    fn suivre_apercu(&mut self, p: P) {
        let Some(doc) = self.atelier.docs.iter().find(|d| d.tailles().is_some()) else { return };
        let n = doc.tailles().unwrap().len();
        let (chemin, travail) = (doc.chemin.clone(), doc.travail.clone());
        let Some(op) = self.atelier.operation(p, Some(n as i32)).filter(|o| o.apercu) else {
            self.atelier.apercu = None;
            return;
        };
        let cle = format!("{} {}", op.cle, travail.display());
        if self.atelier.apercu_en_cours || self.travail.is_some() || self.atelier.apercu.as_ref().is_some_and(|a| a.0 == cle) {
            return;
        }
        let (debut, dst) = match (self.atelier.fichier_temporaire("début"), self.atelier.fichier_temporaire("aperçu")) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => return self.toast(e.to_string()),
        };
        self.atelier.apercu_en_cours = true;
        moteur::reprendre();
        self.en_fond(move || {
            let essai = || -> Res<(PathBuf, Vec<(f32, f32)>)> {
                let source = if n > 8 && p != P::Livret {
                    let f: Vec<pdf::Feuille> = (0..8).map(|page| pdf::Feuille { fichier: travail.clone(), page, tour: 0 }).collect();
                    pdf::assembler(&f, Some(&travail), &debut)?;
                    debut
                } else {
                    travail
                };
                (op.f)(&source, &tige(&chemin), &dst, &|_| {})?;
                let tailles = Doc::ouvrir(&dst, "")?.tailles.clone();
                Ok((dst, tailles))
            };
            let r = essai().map_err(|e| e.to_string());
            Box::new(move |app: &mut App| {
                app.atelier.apercu_en_cours = false;
                if app.outil == Outil::Pdf(p) {
                    if let Some((_, Ok((vieux, _)))) = app.atelier.apercu.replace((cle, r)) {
                        let _ = std::fs::remove_file(vieux);
                    }
                }
            })
        });
    }

    fn suivre_lecture(&mut self, p: P) {
        let Some(travail) = self.atelier.docs.iter().find(|d| d.tailles().is_some()).map(|d| d.travail.clone()) else { return };
        let pour = Some((p, travail.clone()));
        if self.atelier.lu_pour == pour || self.travail.is_some() {
            return;
        }
        self.atelier.lu_pour = pour.clone();
        self.atelier.lecture = Lecture::EnCours;
        moteur::reprendre();
        self.en_fond(move || {
            let lu = match p {
                P::Remplir => pdf::champs(&travail).map(Lecture::Champs),
                P::Infos => pdf::infos(&travail).map(Lecture::Infos),
                P::Signets => pdf::signets(&travail).map(Lecture::Signets),
                _ => pdf::analyser(&travail).map(Lecture::Analyse),
            };
            Box::new(move |app: &mut App| {
                if app.atelier.lu_pour == pour {
                    app.atelier.lecture = lu.unwrap_or_else(|e| Lecture::Rate(e.to_string()));
                }
            })
        });
    }

    pub fn p_pdf(&mut self, ui: &mut Ui, p: P) {
        let vide = !self.depot.iter().any(|d| accepte(Outil::Pdf(p), d));
        if vide {
            return self.pdf_absent(ui, p);
        }
        let cadre = egui::Frame::new().inner_margin(egui::Margin { left: 26, right: 26, top: 10, bottom: 20 });
        let ferme = !matches!(p, P::Fusionner | P::Creer | P::Chercher) && self.atelier.docs.iter().any(|d| matches!(d.etat, Etat::Verrou(_)));
        egui::Panel::bottom("barre").frame(cadre).show_separator_line(false).resizable(false).show_collapsible(ui, &mut !ferme, |ui| {
            egui::Frame::new().fill(NUIT).corner_radius(12).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                sombre(ui);
                self.barre_etat(ui);
                ui.add_enabled_ui(self.travail.is_none(), |ui| self.barre_reglages(ui, p));
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| match p {
            P::Fusionner | P::Creer => self.vue_liste(ui, p),
            P::Chercher => self.vue_chercher(ui),
            _ if self.vue_verrou(ui, p) => {}
            P::Comparer => self.vue_comparer(ui),
            P::Remplir | P::Infos | P::Signets | P::Analyser => {
                self.suivre_lecture(p);
                self.vue_lecture(ui, p);
            }
            p if edition(p) => self.vue_edition(ui, p),
            p if rangement(p) || p == P::Diviser => self.vue_pages(ui, p),
            p => {
                self.suivre_apercu(p);
                self.vue_resultat(ui, p);
            }
        });
    }

    fn pdf_absent(&mut self, ui: &mut Ui, p: P) {
        let def = crate::catalogue::definition(Outil::Pdf(p)).expect("outil au catalogue");
        egui::Frame::new().inner_margin(egui::Margin { left: 44, right: 30, top: 26, bottom: 20 }).show(ui, |ui| {
            entete(ui, def.titre, def.sous);
            let detail = match p {
                P::Creer => "Word, Excel, PowerPoint, OpenDocument, RTF, texte, Markdown, EPUB ou images.",
                P::Comparer => "Puis un deuxième, pour voir ce qui change entre les deux.",
                P::Chercher => "Ou un dossier : tous les PDF qu'il contient seront lus.",
                P::Fusionner => "Et d'autres PDF, documents Word ou images à mettre à la suite.",
                _ => "Glissez-le ici depuis un dossier. L'original n'est jamais modifié : Workbench écrit une copie à côté.",
            };
            if zone_depot(ui, &format!("Posez {}", def.refus), detail, "Choisir un fichier") {
                self.choisir_pour(Outil::Pdf(p));
            }
            if p == P::Creer {
                ui.add_space(18.0);
                self.carte_onlyoffice(ui);
            }
        });
    }

    fn carte_onlyoffice(&self, ui: &mut Ui) {
        let texte = match self.onlyoffice {
            OnlyOffice::Pret(..) => return,
            OnlyOffice::JamaisOuvert => "OnlyOffice est installé mais n'a jamais été ouvert. Lancez-le une fois, puis revenez ici.",
            OnlyOffice::Absent => "Word, Excel et PowerPoint passent par OnlyOffice, un logiciel gratuit qui n'est pas sur cet ordinateur. Les images, elles, n'en ont pas besoin.",
        };
        ui.scope(|ui| {
            ui.set_max_width(560.0);
            carte(ui, AMBRE_PALE, AMBRE_PALE, |ui| {
                ui.label(t(texte, 14.0, TXT));
                if matches!(self.onlyoffice, OnlyOffice::Absent) {
                    ui.horizontal(|ui| lien_onlyoffice(ui));
                }
            });
        });
    }

    fn barre_etat(&mut self, ui: &mut Ui) {
        if let Some(tr) = &mut self.travail {
            ui.horizontal(|ui| {
                ui.label(gras(if tr.annulation { "Annulation en cours" } else { &tr.message }, 14.5, CRAIE));
                ui.label(t(format!("{}, {} s", tr.phase, tr.debut.elapsed().as_secs()), 13.5, CRAIE2));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled_ui(!tr.annulation, |ui| bouton(ui, "Annuler", Bouton::Sombre, true, false)).inner.clicked() {
                        tr.annulation = true;
                        moteur::annuler();
                    }
                    jauge(ui, tr.frac);
                });
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
            ui.add_space(10.0);
            return;
        }
        let Some(b) = self.bilan.clone() else { return };
        let (mut fermer, mut continuer) = (false, None);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                fermer = bouton(ui, "Fermer", Bouton::Sombre, true, false).clicked();
                if let Some(f) = &b.montrer {
                    if bouton(ui, "Dossier", Bouton::Sombre, true, false).on_hover_text("Montrer le fichier dans son dossier").clicked() {
                        moteur::montrer_dans_explorateur(f);
                    }
                    if b.seul && bouton(ui, "Ouvrir", Bouton::Sombre, true, false).clicked() {
                        moteur::ouvrir_dossier(f);
                    }
                    if b.seul && ext(f) == "pdf" && bouton(ui, "Continuer avec", Bouton::Sombre, true, false).on_hover_text("Poser ce nouveau fichier sur la table").clicked() {
                        continuer = Some(f.clone());
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center).with_main_wrap(true), |ui| {
                    ui.label(gras(&b.titre, 14.5, if b.echec { ROUGE_NUIT } else { CRAIE }));
                    ui.label(t(b.detail.replace('\n', " "), 13.5, CRAIE2));
                });
            });
        });
        ui.add_space(10.0);
        if fermer {
            self.bilan = None;
        }
        if let Some(f) = continuer {
            self.fermer_fichiers();
            self.deposer(vec![f]);
        }
    }

    fn barre_reglages(&mut self, ui: &mut Ui, p: P) {
        let mut agir = false;
        let debut = ui.cursor().min;
        let large = if p == P::Analyser { 0.0 } else { ui.painter().layout_no_wrap(verbe(p).into(), police_gras(15.0), BLANC).size().x + 52.0 };
        let fin = debut.x + ui.available_width();
        ui.allocate_ui_with_layout(vec2(ui.available_width() - large, 38.0), Layout::left_to_right(Align::Center).with_main_wrap(true), |ui| {
            ui.spacing_mut().interact_size.y = 38.0;
            ui.set_max_width(ui.available_width());
            self.reglages(ui, p);
        });
        if large > 0.0 {
            let place = Rect::from_min_max(pos2(fin - large, debut.y), pos2(fin, debut.y + 38.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(place).layout(Layout::right_to_left(Align::Center)), |ui| {
                    let pret = match p {
                        P::Supprimer | P::Extraire => !self.atelier.choisies.is_empty(),
                        P::Reorganiser | P::Pivoter => self.atelier.modifie || self.atelier.docs.len() > 1,
                        P::Annoter | P::Signer | P::Noircir => !self.atelier.e.objets.is_empty() || self.atelier.figes > 0,
                        P::Comparer => self.lots(p).len() >= 2,
                        P::Proteger => !self.atelier.r.mdp.is_empty(),
                        P::Chercher => !self.atelier.r.cherche.trim().is_empty(),
                        P::Fusionner | P::Creer => matches!(self.onlyoffice, OnlyOffice::Pret(..)) || !self.depot.iter().any(|d| d.document),
                        P::Remplir => matches!(&self.atelier.lecture, Lecture::Champs(c) if !c.is_empty()),
                        P::EnWord | P::EnHtml | P::EnEpub => matches!(self.onlyoffice, OnlyOffice::Pret(..)) && !self.lots(p).is_empty(),
                        _ => !self.lots(p).is_empty(),
                    };
                    agir = ui.add_enabled_ui(pret, |ui| bouton(ui, verbe(p), Bouton::Primaire, false, false)).inner.clicked();
            });
        }
        if agir {
            match p {
                P::Reorganiser | P::Pivoter | P::Extraire | P::Supprimer => self.enregistrer_pages(p),
                P::Diviser => self.diviser(),
                P::EnImages => self.en_images(),
                P::Fusionner | P::Creer => self.creer(p),
                P::Annoter | P::Signer | P::Noircir => self.enregistrer_objets(p),
                P::Comparer => self.comparer(),
                P::Chercher => self.chercher(),
                P::Remplir | P::Infos | P::Signets => self.enregistrer_lecture(),
                _ => self.executer(p),
            }
        }
    }

    fn reglages(&mut self, ui: &mut Ui, p: P) {
        let n = self.atelier.places.len();
        match p {
            P::Reorganiser | P::Pivoter => {
                let k = self.atelier.choisies.len();
                dire(ui, if k == 0 { if p == P::Pivoter { "Toutes les pages".into() } else { "Cliquez sur une page, ou glissez-la ailleurs".to_string() } } else { format!("{k} page{0} choisie{0}", pluriel(k)) });
                if p == P::Pivoter && n > 0 && bouton(ui, "Vers la gauche", Bouton::Sombre, true, false).clicked() {
                    self.atelier.tourner(-90);
                }
                if (k > 0 || p == P::Pivoter) && n > 0 {
                    if bouton(ui, if p == P::Pivoter { "Vers la droite" } else { "Pivoter" }, Bouton::Sombre, true, false).on_hover_text("Un quart de tour à droite").clicked() {
                        self.atelier.tourner(90);
                    }
                }
                if k > 0 && p == P::Reorganiser {
                    if bouton(ui, "Avancer", Bouton::Sombre, true, false).on_hover_text("Une place plus tôt").clicked() {
                        self.atelier.decaler(-1);
                    }
                    if bouton(ui, "Reculer", Bouton::Sombre, true, false).on_hover_text("Une place plus loin").clicked() {
                        self.atelier.decaler(1);
                    }
                    if bouton(ui, "Supprimer", Bouton::Sombre, true, false).on_hover_text("Touche Suppr").clicked() {
                        self.atelier.enlever();
                    }
                    if bouton(ui, "Extraire", Bouton::Sombre, true, false).on_hover_text("Enregistrer seulement ces pages").clicked() {
                        self.enregistrer_pages(P::Extraire);
                    }
                }
                if !self.atelier.historique.is_empty() && bouton(ui, "Annuler", Bouton::Sombre, true, false).on_hover_text("Ctrl Z").clicked() {
                    self.atelier.annuler();
                }
            }
            P::Extraire | P::Supprimer => {
                dire(ui, "Pages");
                if champ(ui, &mut self.atelier.r.pages, 170.0, "1-3, 5").changed() {
                    self.atelier.choisies = pdf::lire_pages(&self.atelier.r.pages, n).map(|v| v.into_iter().flatten().collect()).unwrap_or_default();
                }
                let k = self.atelier.choisies.len();
                dire(ui, if k == 0 { "ou cliquez dessus".into() } else { format!("{k} sur {n}") });
            }
            P::Diviser => {
                let r = &mut self.atelier.r;
                choix(ui, &mut r.decoupe, &[(0, "Page par page"), (1, "Par paquets"), (2, "Aux pages…")]);
                if r.decoupe == 1 {
                    dire(ui, "de");
                    ui.add(egui::DragValue::new(&mut r.tous_les).range(1..=999).suffix(" pages"));
                }
                if r.decoupe == 2 {
                    champ(ui, &mut r.pages, 170.0, "1-3, 4-6, 7");
                }
                let total: Result<usize, String> = self.lots(p).iter().map(|l| self.parties(l.2).map(|v| v.len())).sum();
                match total {
                    Ok(0) => {}
                    Ok(k) => dire(ui, format!("{k} fichier{}", pluriel(k))),
                    Err(e) => dire(ui, e),
                }
            }
            P::Planche => {
                dire(ui, "Par feuille");
                choix(ui, &mut self.atelier.r.par, &[(2, "2"), (4, "4"), (6, "6"), (8, "8"), (9, "9"), (16, "16")]);
            }
            P::Livret => dire(ui, "Imprimez recto verso, retournement sur le bord court, puis pliez en deux."),
            P::Affiche => {
                dire(ui, "Feuilles A4");
                choix(ui, &mut self.atelier.r.grille, &[(0, "2 × 1"), (1, "1 × 2"), (2, "2 × 2"), (3, "3 × 3"), (4, "4 × 4")]);
            }
            P::Format => choix(ui, &mut self.atelier.r.format, &[(0, FORMATS[0].0), (1, FORMATS[1].0), (2, FORMATS[2].0), (3, FORMATS[3].0)]),
            P::Couper => choix(ui, &mut self.atelier.r.vertical, &[(true, "Gauche et droite"), (false, "Haut et bas")]),
            P::Recadrer => {
                let r = &mut self.atelier.r;
                choix(ui, &mut r.rogner, &[(true, "Enlever les marges blanches"), (false, "Choisir les marges")]);
                if !r.rogner {
                    for (quoi, m) in ["gauche", "haut", "droite", "bas"].into_iter().zip(&mut r.marges) {
                        dire(ui, quoi);
                        ui.add(egui::DragValue::new(m).range(0.0..=150.0).speed(0.5).fixed_decimals(0).suffix(" mm"));
                    }
                }
            }
            P::Filigrane => {
                let r = &mut self.atelier.r;
                match &r.logo {
                    Some((nom_, _)) => {
                        dire(ui, nom_.clone());
                        if bouton(ui, "Revenir au texte", Bouton::Sombre, true, false).clicked() {
                            r.logo = None;
                        }
                    }
                    None => {
                        champ(ui, &mut r.filigrane, 150.0, "Votre texte");
                        if bouton(ui, "Image…", Bouton::Sombre, true, false).clicked() {
                            if let Some((nom_, im)) = self.choisir_image() {
                                self.atelier.r.logo = Some((nom_, Arc::new(im)));
                            }
                        }
                        let r = &mut self.atelier.r;
                        choix(ui, &mut r.angle, &[(45, "En biais"), (0, "À plat")]);
                        pastilles(ui, &mut r.couleur);
                    }
                }
                let r = &mut self.atelier.r;
                reglette(ui, "Largeur", &mut r.largeur, 10.0..=100.0, 5.0, "%");
                reglette(ui, "Opacité", &mut r.opacite, 5.0..=100.0, 5.0, "%");
                ui.checkbox(&mut r.dessous, t("sous le texte", 13.5, CRAIE));
            }
            P::Numeroter => {
                let r = &mut self.atelier.r;
                egui::ComboBox::from_id_salt("modele").selected_text(MODELES[r.modele].replace("{page}", "1").replace("{total}", "12")).show_ui(ui, |ui| {
                    for (i, m) in MODELES.iter().enumerate() {
                        ui.selectable_value(&mut r.modele, i, m.replace("{page}", "1").replace("{total}", "12"));
                    }
                });
                let places = ["En haut à gauche", "En haut au milieu", "En haut à droite", "En bas à gauche", "En bas au milieu", "En bas à droite"];
                egui::ComboBox::from_id_salt("place").width(140.0).selected_text(places[r.place]).show_ui(ui, |ui| {
                    for (i, m) in places.iter().enumerate() {
                        ui.selectable_value(&mut r.place, i, *m);
                    }
                });
                dire(ui, "Commencer à");
                ui.add(egui::DragValue::new(&mut r.debut).range(0..=9999));
                reglette(ui, "Taille", &mut r.corps, 7.0..=24.0, 1.0, "pt");
                pastilles(ui, &mut r.couleur);
                ui.checkbox(&mut r.sauter, t("pas sur la première page", 13.5, CRAIE));
            }
            P::Entete => {
                let r = &mut self.atelier.r;
                ui.vertical(|ui| {
                    for (quoi, k) in [("Haut", 0), ("Bas", 3)] {
                        ui.horizontal(|ui| {
                            ui.add_sized(vec2(36.0, 24.0), egui::Label::new(t(quoi, 13.5, CRAIE2)));
                            for (i, indice) in ["gauche", "milieu", "droite"].iter().enumerate() {
                                champ(ui, &mut r.cases[k + i], 118.0, indice);
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        dire(ui, "Ajouter");
                        for (texte, code) in [("numéro", "{page}"), ("total", "{total}"), ("date", "{date}"), ("nom du fichier", "{nom}")] {
                            if bouton(ui, texte, Bouton::Sombre, true, false).on_hover_text(format!("Écrit {code} dans le pied de page, au milieu")).clicked() {
                                r.cases[4].push_str(code);
                            }
                        }
                        reglette(ui, "Taille", &mut r.corps, 7.0..=24.0, 1.0, "pt");
                    });
                });
            }
            P::Superposer => {
                let texte = self.atelier.r.calque.as_ref().map_or("Choisir le PDF à poser…".into(), |c| nom(c));
                if bouton(ui, &texte, Bouton::Sombre, true, false).clicked() {
                    if let Some(f) = rfd::FileDialog::new().set_title("Quel PDF poser par-dessus ou par-dessous ?").add_filter("PDF", &["pdf"]).pick_file() {
                        self.atelier.r.calque = Some(f);
                    }
                }
                let r = &mut self.atelier.r;
                choix(ui, &mut r.dessous, &[(false, "Par-dessus"), (true, "Par-dessous")]);
                ui.checkbox(&mut r.repeter, t("sa première page partout", 13.5, CRAIE));
            }
            P::Redresser => dire(ui, "Jusqu'à 10 degrés, page par page."),
            P::Gris => dire(ui, "Le texte reste net et copiable."),
            P::Inverser => dire(ui, "Les photos sont inversées aussi."),
            P::Aplatir => dire(ui, "Les cases remplies et les annotations ne seront plus modifiables."),
            P::Pixelliser | P::EnImages => {
                let r = &mut self.atelier.r;
                if p == P::EnImages {
                    choix(ui, &mut r.png, &[(false, "JPG"), (true, "PNG")]);
                }
                choix(ui, &mut r.dpi, &[(0, "Léger"), (1, "Normal"), (2, "Impression")]);
                if p == P::Pixelliser {
                    ui.checkbox(&mut r.gris, t("en noir et blanc", 13.5, CRAIE));
                } else {
                    dire(ui, format!("{:.0} points par pouce", DPIS[r.dpi]));
                }
            }
            P::Compresser => {
                let r = &mut self.atelier.r;
                choix(ui, &mut r.niveau, &[(0, "Sans perte"), (1, "Équilibré"), (2, "Le plus léger")]);
                dire(ui, ["Les images ne changent pas.", "Photos ramenées à 150 points par pouce.", "Photos ramenées à 100 points par pouce : visible à l'impression."][r.niveau]);
            }
            P::Proteger => {
                let r = &mut self.atelier.r;
                dire(ui, "Mot de passe");
                ui.add(egui::TextEdit::singleline(&mut r.mdp).align(egui::Align2::LEFT_CENTER).password(!r.voir).desired_width(170.0).margin(vec2(10.0, 7.0)));
                if bouton(ui, if r.voir { "Cacher" } else { "Voir" }, Bouton::Sombre, true, false).clicked() {
                    r.voir = !r.voir;
                }
                for (coche, texte) in r.permis.iter_mut().zip(["imprimer", "copier", "modifier"]) {
                    ui.checkbox(coche, t(texte, 13.5, CRAIE));
                }
                dire(ui, "Sans ce mot de passe, personne ne pourra le rouvrir, vous non plus.");
            }
            P::Lire => {
                let langues = &self.atelier.langues;
                if langues.is_empty() {
                    dire(ui, "Aucune langue de reconnaissance dans Windows : ajoutez-en une dans Paramètres, Langue.");
                } else {
                    let r = &mut self.atelier.r;
                    egui::ComboBox::from_id_salt("langue").width(150.0).selected_text(&langues[r.langue].1).show_ui(ui, |ui| {
                        for (i, l) in langues.iter().enumerate() {
                            ui.selectable_value(&mut r.langue, i, &l.1);
                        }
                    });
                    ui.checkbox(&mut r.tout_lire, t("même les pages qui ont déjà du texte", 13.5, CRAIE));
                }
            }
            P::EnWord | P::EnHtml | P::EnEpub => match self.onlyoffice {
                OnlyOffice::Pret(..) => dire(ui, "La mise en page est approchée : relisez le résultat."),
                OnlyOffice::JamaisOuvert => dire(ui, "Ouvrez OnlyOffice une première fois, puis revenez ici."),
                OnlyOffice::Absent => {
                    dire(ui, "Il faut OnlyOffice :");
                    lien_onlyoffice(ui);
                }
            },
            P::Deverrouiller => dire(ui, "Il faut connaître le mot de passe : Workbench ne le devine pas."),
            P::Effacer => dire(ui, "Titre, auteur, dates, logiciel. Le contenu des pages ne change pas."),
            P::Reparer => dire(ui, "Les pages encore lisibles sont recopiées dans un fichier neuf."),
            P::Web => dire(ui, "Utile pour un PDF affiché sur un site."),
            P::EnTexte => dire(ui, "Le texte seul, sans la mise en page."),
            P::Annoter | P::Signer | P::Noircir => self.reglages_edition(ui, p),
            P::Fusionner | P::Creer => {
                if bouton(ui, "Ajouter des fichiers", Bouton::Sombre, true, false).clicked() {
                    self.choisir_pour(Outil::Pdf(p));
                }
                let r = &mut self.atelier.r;
                if p == P::Creer {
                    choix(ui, &mut r.un_seul, &[(true, "Un seul PDF"), (false, "Un PDF par fichier")]);
                    choix(ui, &mut r.a4, &[(true, "Images sur A4"), (false, "Taille de l'image")]);
                }
            }
            P::Comparer => {
                if self.atelier.docs.len() < 2 {
                    if bouton(ui, "Choisir le deuxième PDF", Bouton::Sombre, true, false).clicked() {
                        self.choisir_pour(Outil::Pdf(p));
                    }
                } else {
                    dire(ui, format!("« {} » puis « {} »", nom(&self.atelier.docs[0].chemin), nom(&self.atelier.docs[1].chemin)));
                    if bouton(ui, "Échanger", Bouton::Sombre, true, false).clicked() {
                        self.atelier.docs.swap(0, 1);
                        self.atelier.ranger();
                        self.atelier.ecarts = None;
                    }
                }
            }
            P::Chercher => {
                let r = champ(ui, &mut self.atelier.r.cherche, 260.0, "Mot ou phrase");
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    self.chercher();
                }
                dire(ui, "Accents et majuscules sans importance.");
            }
            P::Infos => dire(ui, "Laissez vide pour effacer."),
            P::Remplir => dire(ui, "Les cases remplies restent modifiables. Pour les figer, passez ensuite par Aplatir."),
            P::Signets => {
                if bouton(ui, "Ajouter un signet", Bouton::Sombre, true, false).clicked() {
                    if let Lecture::Signets(v) = &mut self.atelier.lecture {
                        v.push(pdf::Signet { titre: "Nouveau signet".into(), page: v.last().map_or(0, |s| s.page), niveau: v.last().map_or(0, |s| s.niveau) });
                    }
                }
            }
            P::Analyser => {
                if bouton(ui, "Copier ces informations", Bouton::Sombre, true, false).clicked() {
                    if let Lecture::Analyse(v) = &self.atelier.lecture {
                        self.ctx.copy_text(v.iter().map(|(a, b)| format!("{a} : {b}")).collect::<Vec<_>>().join("\n"));
                        self.toast("Copié");
                    }
                }
            }
        }
    }

    fn vue_verrou(&mut self, ui: &mut Ui, p: P) -> bool {
        let (mut essai, mut reparer) = (None, false);
        for (k, d) in self.atelier.docs.iter().enumerate() {
            match &d.etat {
                Etat::EnCours => {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                    ui.centered_and_justified(|ui| ui.label(t("Ouverture du PDF…", 16.0, MUTED)));
                    return true;
                }
                Etat::Verrou(erreur) => {
                    egui::Frame::new().inner_margin(egui::Margin { left: 44, right: 30, top: 60, bottom: 0 }).show(ui, |ui| {
                        ui.label(titre("Ce PDF demande son mot de passe", 30.0));
                        ui.add_space(4.0);
                        ui.label(t(nom(&d.chemin), 16.0, MUTED));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            let r = ui.add(egui::TextEdit::singleline(&mut self.atelier.r.mdp).align(egui::Align2::LEFT_CENTER).password(true).desired_width(260.0).margin(vec2(12.0, 10.0)).hint_text(t("Mot de passe", 14.0, MUTED)));
                            if bouton(ui, "Ouvrir", Bouton::Primaire, false, false).clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                                essai = Some(k);
                            }
                        });
                        ui.add_space(6.0);
                        match erreur {
                            Some(e) => ui.label(gras(e, 14.0, ROUGE)),
                            None => ui.label(t("Les copies faites ensuite ne seront plus protégées.", 14.0, MUTED)),
                        };
                    });
                    break;
                }
                Etat::Rate(e) if p != P::Reparer => {
                    egui::Frame::new().inner_margin(egui::Margin { left: 44, right: 30, top: 60, bottom: 0 }).show(ui, |ui| {
                        ui.label(titre("Ce PDF ne s'ouvre pas", 30.0));
                        ui.add_space(4.0);
                        ui.label(t(nom(&d.chemin), 16.0, MUTED));
                        ui.add_space(8.0);
                        ui.label(t(e, 15.0, TXT2));
                        ui.add_space(12.0);
                        reparer = bouton(ui, "Essayer de le réparer", Bouton::Primaire, false, false).clicked();
                    });
                    if reparer {
                        self.ouvrir_outil(Outil::Pdf(P::Reparer));
                    }
                    return true;
                }
                _ => {}
            }
        }
        let Some(k) = essai else { return self.atelier.docs.iter().any(|d| matches!(d.etat, Etat::Verrou(_))) };
        let mdp = std::mem::take(&mut self.atelier.r.mdp);
        let resultat = self.atelier.fichier_temporaire("ouvert").and_then(|dst| pdf::dechiffrer(&self.atelier.docs[k].travail, &mdp, &dst).map(|()| dst));
        let d = &mut self.atelier.docs[k];
        match resultat {
            Ok(dst) => {
                (d.travail, d.etat) = (dst.clone(), Etat::EnCours);
                let _ = self.atelier.demandes.send(Demande::Ouvrir(dst));
            }
            Err(e) => d.etat = Etat::Verrou(Some(if e.to_string() == pdfium::MDP_REQUIS { "Ce n'est pas le bon mot de passe.".into() } else { e.to_string() })),
        }
        true
    }

    fn vue_pages(&mut self, ui: &mut Ui, p: P) {
        let a = &mut self.atelier;
        let tailles: Vec<(f32, f32)> = a
            .places
            .iter()
            .map(|(d, i, tour)| {
                let (l, h) = a.docs[*d].tailles().map_or(pdf::A4, |t| t[*i]);
                if tour % 180 == 0 { (l, h) } else { (h, l) }
            })
            .collect();
        let paquets: Vec<String> = if p == P::Diviser {
            let mut v = vec![String::new(); tailles.len()];
            let mut depart = 0;
            for (_, _, n) in self.lots(p) {
                for (k, partie) in self.parties(n).unwrap_or_default().iter().enumerate() {
                    for i in partie {
                        v[depart + i] = format!(" · fichier {}", k + 1);
                    }
                }
                depart += n;
            }
            v
        } else {
            vec![]
        };
        let a = &mut self.atelier;
        let clavier = ui.memory(|m| m.focused().is_none());
        if rangement(p) && clavier {
            if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Z)) {
                a.annuler();
                return;
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::A)) {
                a.choisir((0..a.places.len()).collect());
            }
            if p == P::Reorganiser && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete)) {
                a.enlever();
                return;
            }
        }
        egui::ScrollArea::vertical().id_salt("pages").auto_shrink([false, false]).show(ui, |ui| {
            let cible = largeur_de_page(&tailles, false);
            let (rects, haut) = disposer(&tailles, ui.available_width(), cible);
            let (zone, _) = ui.allocate_exact_size(vec2(ui.available_width(), haut), Sense::hover());
            let vue = ui.clip_rect().expand(200.0);
            let souris = ui.input(|i| i.pointer.interact_pos());
            let mut lacher = None;
            for (i, r) in rects.iter().enumerate() {
                let r = r.translate(zone.min.to_vec2());
                if !vue.intersects(r) {
                    continue;
                }
                let (d, page, tour) = a.places[i];
                let chemin = a.docs[d].travail.clone();
                let tex = a.page(ui, &chemin, page, if tour % 180 == 0 { r.width() } else { r.height() });
                let choisie = a.choisies.contains(&i);
                poser_page(ui.painter(), tex.as_ref(), r, tour);
                if a.prise && choisie {
                    ui.painter().rect_filled(r, 0, BG.gamma_multiply(0.7));
                }
                let encre = if choisie { ACCENT_DARK } else { MUTED };
                let legende = format!("{}{}", i + 1, paquets.get(i).map_or("", |s| s));
                ui.painter().text(pos2(r.center().x, r.bottom() + 15.0), Align2::CENTER_CENTER, legende, if choisie { police_gras(13.5) } else { FontId::proportional(13.5) }, encre);
                if !rangement(p) {
                    continue;
                }
                let rep = ui.interact(r, ui.scope_id().with(("page", i)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let avance = ui.ctx().animate_bool_with_time(ui.scope_id().with(("crayon", d, page)), choisie, if choisie && self.animations { 0.2 } else { 0.0 });
                if choisie {
                    crayon(ui.painter(), r, avance);
                } else if rep.hovered() || rep.has_focus() {
                    ui.painter().rect_stroke(r, 0, Stroke::new(2.0, if rep.has_focus() { TXT } else { TIRET }), StrokeKind::Outside);
                }
                if rep.clicked() {
                    let (ctrl, maj) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
                    let mut c = a.choisies.clone();
                    match a.ancre.filter(|_| maj) {
                        Some(b) => c.extend(b.min(i)..=b.max(i)),
                        None if ctrl || p != P::Reorganiser => {
                            if !c.remove(&i) {
                                c.insert(i);
                            }
                        }
                        None => c = if choisie && c.len() == 1 { BTreeSet::new() } else { BTreeSet::from([i]) },
                    }
                    a.ancre = Some(i);
                    a.choisir(c);
                }
                if p == P::Reorganiser && rep.drag_started() {
                    if !choisie {
                        a.choisir(BTreeSet::from([i]));
                    }
                    a.prise = true;
                }
                if rep.drag_stopped() && a.prise {
                    lacher = souris;
                }
            }
            if !a.prise {
                return;
            }
            let Some(s) = souris.or(lacher) else { return };
            let distance = |r: &Rect| {
                let r = r.translate(zone.min.to_vec2());
                ((s.y - r.center().y).abs() / r.height()).round() * 10_000.0 + (s.x - r.center().x).abs()
            };
            let Some((k, r)) = rects.iter().enumerate().min_by(|x, y| distance(x.1).total_cmp(&distance(y.1))) else { return };
            let r = r.translate(zone.min.to_vec2());
            let vers = k + (s.x > r.center().x) as usize;
            let x = if vers > k { r.right() + 17.0 } else { r.left() - 17.0 };
            ui.painter().line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(4.0, ACCENT));
            let n = a.choisies.len();
            let bulle = Rect::from_min_size(s + vec2(14.0, 10.0), vec2(86.0, 28.0));
            ui.painter().rect_filled(bulle, 7, NUIT);
            ui.painter().text(bulle.center(), Align2::CENTER_CENTER, format!("{n} page{}", pluriel(n)), police_gras(13.0), CRAIE);
            let bord = ui.clip_rect();
            if s.y < bord.top() + 40.0 {
                ui.scroll_with_delta(vec2(0.0, 12.0));
            } else if s.y > bord.bottom() - 40.0 {
                ui.scroll_with_delta(vec2(0.0, -12.0));
            }
            ui.ctx().request_repaint();
            if lacher.is_some() || !ui.input(|i| i.pointer.any_down()) {
                a.prise = false;
                let (places, choisies) = deplacer(&a.places, &a.choisies, vers);
                a.changer(places, choisies);
            }
        });
    }

    fn vue_resultat(&mut self, ui: &mut Ui, p: P) {
        let a = &mut self.atelier;
        let n = a.places.len();
        let montre = match &a.apercu {
            Some((_, Ok((f, tailles)))) => Some((f.clone(), tailles.clone())),
            _ => None,
        };
        let texte = match &a.apercu {
            Some((_, Err(e))) if p == P::Redresser && e.starts_with("Toutes") => Some((if n > 8 { "Les 8 premières pages sont déjà droites.".into() } else { e.clone() }, MUTED)),
            Some((_, Err(e))) => Some((e.clone(), ROUGE)),
            Some(_) if a.docs.len() > 1 => Some((format!("Aperçu du premier fichier. Le réglage s'applique aux {} fichiers.", a.docs.len()), MUTED)),
            Some(_) if n > 8 && p != P::Livret => Some(("Aperçu des 8 premières pages.".into(), MUTED)),
            None if a.apercu_en_cours => Some(("Préparation de l'aperçu…".into(), MUTED)),
            _ => None,
        };
        egui::ScrollArea::vertical().id_salt("resultat").auto_shrink([false, false]).show(ui, |ui| {
            if let Some((s, encre)) = texte {
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.add_space(30.0);
                    ui.label(t(s, 14.5, encre));
                });
            }
            let pages: Vec<(PathBuf, usize, (f32, f32))> = match montre {
                Some((f, tailles)) => tailles.into_iter().enumerate().map(|(i, t)| (f.clone(), i, t)).collect(),
                None => a.places.iter().filter_map(|(d, i, _)| Some((a.docs[*d].travail.clone(), *i, a.docs[*d].tailles()?[*i]))).collect(),
            };
            let tailles: Vec<(f32, f32)> = pages.iter().map(|p| p.2).collect();
            let grand = matches!(p, P::Filigrane | P::Numeroter | P::Entete | P::Superposer | P::Recadrer | P::Redresser);
            let cible = largeur_de_page(&tailles, grand);
            let (rects, haut) = disposer(&tailles, ui.available_width(), cible);
            let (zone, _) = ui.allocate_exact_size(vec2(ui.available_width(), haut), Sense::hover());
            let vue = ui.clip_rect().expand(200.0);
            for (i, (r, (f, page, _))) in rects.iter().zip(&pages).enumerate() {
                let r = r.translate(zone.min.to_vec2());
                if vue.intersects(r) {
                    let tex = a.page(ui, f, *page, r.width());
                    poser_page(ui.painter(), tex.as_ref(), r, 0);
                    ui.painter().text(pos2(r.center().x, r.bottom() + 15.0), Align2::CENTER_CENTER, (i + 1).to_string(), FontId::proportional(13.5), MUTED);
                }
            }
        });
    }

    fn reglages_edition(&mut self, ui: &mut Ui, p: P) {
        let n = self.atelier.places.len();
        let e = &mut self.atelier.e;
        if n > 1 {
            if ui.add_enabled_ui(e.page > 0, |ui| bouton(ui, "‹", Bouton::Sombre, true, false)).inner.on_hover_text("Page précédente").clicked() {
                (e.page, e.choisi) = (e.page - 1, None);
            }
            dire(ui, format!("Page {} sur {n}", e.page + 1));
            if ui.add_enabled_ui(e.page + 1 < n, |ui| bouton(ui, "›", Bouton::Sombre, true, false)).inner.on_hover_text("Page suivante").clicked() {
                (e.page, e.choisi) = (e.page + 1, None);
            }
        }
        match p {
            P::Annoter => {
                let avant = e.mode;
                choix(ui, &mut e.mode, &[(0, "Choisir"), (1, "Texte"), (2, "Surligner"), (3, "Crayon"), (4, "Cadre"), (5, "Flèche")]);
                if e.mode != avant {
                    e.choisi = None;
                    if e.mode == 2 {
                        self.atelier.r.couleur = 4;
                    } else if avant == 2 {
                        self.atelier.r.couleur = 0;
                    }
                }
                if bouton(ui, "Image…", Bouton::Sombre, true, false).clicked() {
                    if let Some((_, im)) = self.choisir_image() {
                        let ratio = im.height() as f32 / im.width() as f32;
                        self.poser_objet(Forme::Image(Arc::new(im)), ratio, 200.0);
                    }
                }
            }
            P::Signer => {
                if bouton(ui, "Dessiner ma signature", Bouton::Sombre, true, false).clicked() {
                    e.cahier = Some(vec![]);
                }
                if bouton(ui, "Choisir une photo de signature…", Bouton::Sombre, true, false).on_hover_text("Signée sur papier blanc : le blanc disparaît").clicked() {
                    if let Some((_, im)) = self.choisir_image() {
                        let ratio = im.height() as f32 / im.width() as f32;
                        let forme = Forme::Image(Arc::new(signature_de_photo(im)));
                        self.atelier.e.signature = Some((forme.clone(), ratio));
                        self.poser_objet(forme, ratio, 170.0);
                    }
                }
                if let Some((forme, ratio)) = self.atelier.e.signature.clone() {
                    if bouton(ui, "La poser encore", Bouton::Sombre, true, false).clicked() {
                        self.poser_objet(forme, ratio, 170.0);
                    }
                }
            }
            _ => dire(ui, if e.objets.is_empty() { "Tracez un rectangle sur ce qu'il faut cacher." } else { "Le texte caché sera retiré du fichier, pas seulement recouvert." }),
        }
        if p != P::Noircir {
            let avant = (self.atelier.r.couleur, self.atelier.r.trait_, self.atelier.r.texte);
            pastilles(ui, &mut self.atelier.r.couleur);
            let a = &mut self.atelier;
            let choisi = a.e.choisi.and_then(|i| a.e.objets.get_mut(i)).map(|o| &mut o.1);
            let texte = a.e.mode == 1 || matches!(choisi.as_ref().map(|o| &o.forme), Some(Forme::Texte(..)));
            if p == P::Annoter && texte {
                reglette(ui, "Taille", &mut a.r.texte, 6.0..=72.0, 1.0, "pt");
            } else if p == P::Annoter && a.e.mode != 2 {
                reglette(ui, "Trait", &mut a.r.trait_, 1.0..=12.0, 1.0, "pt");
            }
            if let Some(o) = choisi {
                if avant != (a.r.couleur, a.r.trait_, a.r.texte) {
                    a.sauve.1 = usize::MAX;
                }
                if a.r.couleur != avant.0 {
                    o.couleur = COULEURS[a.r.couleur].1;
                }
                if a.r.trait_ != avant.1 {
                    o.epaisseur = a.r.trait_;
                }
                if let Forme::Texte(_, corps) = &mut o.forme {
                    if a.r.texte != avant.2 {
                        *corps = a.r.texte;
                    }
                }
            }
        }
        let e = &mut self.atelier.e;
        if let Some((_, o)) = e.choisi.and_then(|i| e.objets.get_mut(i)) {
            if let Forme::Texte(s, _) = &mut o.forme {
                let r = ui.add(egui::TextEdit::multiline(s).desired_rows(1).desired_width(260.0).margin(vec2(10.0, 7.0)).hint_text(t("Votre texte", 13.5, CRAIE2)));
                if std::mem::take(&mut e.ecrire) {
                    r.request_focus();
                }
                if r.changed() {
                    self.atelier.sauve.1 = usize::MAX;
                }
                if crate::calque::illisibles(s) {
                    ui.label(t("Certains caractères deviendront « ? »", 13.5, ROUGE_NUIT));
                }
            }
            if bouton(ui, "Enlever", Bouton::Sombre, true, false).on_hover_text("Touche Suppr").clicked() {
                e.objets.remove(e.choisi.take().unwrap());
            }
        }
    }

    fn poser_objet(&mut self, forme: Forme, ratio: f32, large: f32) {
        let a = &mut self.atelier;
        let Some((d, page, _)) = a.places.get(a.e.page).copied() else { return };
        let (l, h) = a.docs[d].tailles().map_or(pdf::A4, |t| t[page]);
        let large = large.min(l * 0.6);
        let coin = ((l - large) * 0.75, (h - large * ratio) * 0.8);
        let mut o = Objet { page, a: coin, b: (coin.0 + large, coin.1 + large * ratio), forme, couleur: COULEURS[a.r.couleur].1, epaisseur: 1.6 };
        if let Forme::Traits(_) = o.forme {
            let c = o.cadre();
            o.deplacer(coin.0 - c[0], coin.1 - c[1]);
            o.tirer((coin.0 + large, coin.1));
        }
        a.e.objets.push((d, o));
        a.e.choisi = Some(a.e.objets.len() - 1);
        (a.e.mode, a.e.montrer) = (0, true);
    }

    fn choisir_image(&mut self) -> Option<(String, image::RgbaImage)> {
        let f = rfd::FileDialog::new().set_title("Choisir une image").add_filter("Images", &["png", "jpg", "jpeg", "webp", "heic", "bmp", "gif"]).pick_file()?;
        let lire = || -> Res<image::RgbaImage> {
            let tmp = Tmp::nouveau()?;
            let png = crate::convert::vignette(&f, &tmp.f("image.png"), 1600, None)?;
            Ok(image::open(png).map_err(|e| e.to_string())?.to_rgba8())
        };
        match lire() {
            Ok(im) => Some((nom(&f), im)),
            Err(e) => {
                self.toast(format!("Image illisible : {e}"));
                None
            }
        }
    }

    fn vue_edition(&mut self, ui: &mut Ui, p: P) {
        let a = &mut self.atelier;
        a.e.page = a.e.page.min(a.places.len().saturating_sub(1));
        let Some((d, page, _)) = a.places.get(a.e.page).copied() else { return };
        let (l, h) = a.docs[d].tailles().map_or(pdf::A4, |t| t[page]);
        if a.e.cahier.is_some() {
            return self.vue_cahier(ui);
        }
        if ui.memory(|m| m.focused().is_none()) {
            let touche = |k: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
            if touche(Key::PageDown) && a.e.page + 1 < a.places.len() {
                (a.e.page, a.e.choisi) = (a.e.page + 1, None);
            }
            if touche(Key::PageUp) && a.e.page > 0 {
                (a.e.page, a.e.choisi) = (a.e.page - 1, None);
            }
            if touche(Key::Delete) || touche(Key::Backspace) {
                if let Some(i) = a.e.choisi.take() {
                    a.e.objets.remove(i);
                }
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Z)) {
                a.e.objets.pop();
                a.e.choisi = None;
            }
        }
        let chemin = a.docs[d].travail.clone();
        egui::ScrollArea::vertical().id_salt(("edition", a.e.page)).scroll_source(egui::scroll_area::ScrollSource::SCROLL_BAR | egui::scroll_area::ScrollSource::MOUSE_WHEEL).auto_shrink([false, false]).show(ui, |ui| {
            let large = (ui.available_width() - 80.0).min(820.0).min(820.0 * l / h.min(l * 1.5));
            let k = large / l;
            let (zone, _) = ui.allocate_exact_size(vec2(ui.available_width(), h * k + 48.0), Sense::hover());
            let r = Rect::from_min_size(pos2(zone.center().x - large / 2.0, zone.top() + 22.0), vec2(large, h * k));
            let tex = a.page(ui, &chemin, page, large);
            poser_page(ui.painter(), tex.as_ref(), r, 0);
            let vers = |q: (f32, f32)| r.min + vec2(q.0, q.1) * k;
            let depuis = |q: Pos2| (((q.x - r.left()) / k).clamp(0.0, l), ((q.y - r.top()) / k).clamp(0.0, h));
            let peintre = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
            for (i, (od, o)) in a.e.objets.iter().enumerate().filter(|(_, x)| x.0 == d && x.1.page == page) {
                let _ = od;
                self::peindre(&peintre, ui, o, &vers, k);
                if a.e.choisi == Some(i) {
                    let [x0, y0, x1, y1] = o.cadre();
                    let c = Rect::from_min_max(vers((x0, y0)), vers((x1, y1))).expand(4.0);
                    pointilles(ui, c, Stroke::new(1.5, TXT), 5.0, 4.0);
                    ui.painter().circle(c.max, 6.0, BLANC, Stroke::new(2.0, ACCENT));
                    if std::mem::take(&mut a.e.montrer) {
                        ui.scroll_to_rect(c, Some(Align::Center));
                    }
                }
            }
            let rep = ui.interact(r, ui.scope_id().with("feuille"), Sense::click_and_drag());
            let mode = match p {
                P::Noircir => 6,
                P::Signer => 0,
                _ => a.e.mode,
            };
            rep.clone().on_hover_cursor(if mode == 1 { egui::CursorIcon::Text } else if mode == 0 { egui::CursorIcon::Default } else { egui::CursorIcon::Crosshair });
            let debut = if rep.clicked() { rep.interact_pointer_pos() } else { ui.input(|i| i.pointer.press_origin()).filter(|_| rep.drag_started()) };
            if let Some(q) = debut.map(depuis) {
                let dans = |o: &Objet, marge: f32| {
                    let [x0, y0, x1, y1] = o.cadre();
                    (x0 - marge..=x1 + marge).contains(&q.0) && (y0 - marge..=y1 + marge).contains(&q.1)
                };
                let coin = a.e.choisi.and_then(|i| a.e.objets.get(i)).is_some_and(|(_, o)| {
                    let [.., x1, y1] = o.cadre();
                    (q.0 - x1).hypot(q.1 - y1) < 14.0 / k
                });
                let ici = |x: &(usize, Objet)| x.0 == d && x.1.page == page;
                let touche = a.e.objets.iter().rposition(|x| ici(x) && dans(&x.1, 4.0 / k)).filter(|i| mode == 0 || a.e.choisi == Some(*i));
                let couleur = if mode == 6 { [0; 3] } else { COULEURS[a.r.couleur].1 };
                if coin {
                    a.e.geste = Geste::Tirer;
                } else if touche.is_some() || mode == 0 {
                    a.e.choisi = touche;
                    a.e.geste = if touche.is_some() { Geste::Deplacer(q) } else { Geste::Rien };
                    if let Some((_, o)) = touche.map(|i| &a.e.objets[i]) {
                        if let Forme::Texte(_, corps) = o.forme {
                            a.r.texte = corps;
                        }
                        a.r.couleur = COULEURS.iter().position(|c| c.1 == o.couleur).unwrap_or(a.r.couleur);
                    }
                } else {
                    let forme = match mode {
                        1 => Forme::Texte("Votre texte".into(), a.r.texte),
                        2 => Forme::Surligne,
                        3 => Forme::Traits(vec![vec![q]]),
                        4 => Forme::Cadre,
                        5 => Forme::Fleche,
                        _ => Forme::Cache,
                    };
                    let q = if mode == 1 { (q.0, q.1 - a.r.texte * 0.6) } else { q };
                    a.e.objets.push((d, Objet { page, a: q, b: q, forme, couleur, epaisseur: a.r.trait_ }));
                    a.e.choisi = Some(a.e.objets.len() - 1);
                    a.e.geste = if mode == 1 { Geste::Rien } else { Geste::Creer };
                    if mode == 1 {
                        (a.e.mode, a.e.ecrire) = (0, true);
                    }
                }
            }
            if let (true, Some(q), Some(i)) = (rep.dragged(), rep.interact_pointer_pos().map(depuis), a.e.choisi) {
                if a.e.geste != Geste::Rien {
                    a.sauve.1 = usize::MAX;
                }
                let o = &mut a.e.objets[i].1;
                match a.e.geste {
                    Geste::Creer => match &mut o.forme {
                        Forme::Traits(v) => v[0].push(q),
                        _ => o.b = q,
                    },
                    Geste::Deplacer(avant) => {
                        o.deplacer(q.0 - avant.0, q.1 - avant.1);
                        a.e.geste = Geste::Deplacer(q);
                    }
                    Geste::Tirer => o.tirer(q),
                    Geste::Rien => {}
                }
            }
            if rep.drag_stopped() || rep.clicked() {
                if a.e.geste == Geste::Creer {
                    let minuscule = a.e.choisi.is_some_and(|i| {
                        let [x0, y0, x1, y1] = a.e.objets[i].1.cadre();
                        (x1 - x0).max(y1 - y0) < 3.0
                    });
                    if minuscule {
                        a.e.objets.pop();
                        a.e.choisi = None;
                    } else if mode == 3 {
                        a.e.choisi = None;
                    }
                }
                a.e.geste = Geste::Rien;
            }
        });
    }

    fn vue_cahier(&mut self, ui: &mut Ui) {
        let (mut fini, mut quitter) = (false, false);
        let encre = COULEURS[self.atelier.r.couleur].1;
        let Some(traits) = &mut self.atelier.e.cahier else { return };
        egui::Frame::new().inner_margin(egui::Margin { left: 44, right: 44, top: 34, bottom: 10 }).show(ui, |ui| {
            ui.label(titre("Signez dans le cadre", 28.0));
            ui.add_space(4.0);
            ui.label(t("Avec la souris, le pavé tactile ou un stylet. Votre signature reste sur cet ordinateur et s'oublie à la fermeture.", 15.0, MUTED));
            ui.add_space(12.0);
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width().min(680.0), 250.0), Sense::click_and_drag());
            ui.painter().rect(rect, 10, BLANC, Stroke::new(1.0, LINE), StrokeKind::Inside);
            let bas = rect.bottom() - 60.0;
            ui.painter().line_segment([pos2(rect.left() + 40.0, bas), pos2(rect.right() - 40.0, bas)], Stroke::new(1.0, TIRET));
            if r.drag_started() {
                traits.push(vec![]);
            }
            if let (true, Some(q), Some(tr)) = (r.dragged(), r.interact_pointer_pos(), traits.last_mut()) {
                let q = rect.shrink(4.0).clamp(q) - rect.min;
                if tr.last().is_none_or(|d| (d.0 - q.x).hypot(d.1 - q.y) > 1.2) {
                    tr.push((q.x, q.y));
                }
            }
            for tr in traits.iter() {
                ui.painter().add(Shape::line(tr.iter().map(|q| rect.min + vec2(q.0, q.1)).collect(), Stroke::new(3.0, encre_de(encre))));
            }
            r.on_hover_cursor(egui::CursorIcon::Crosshair);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                fini = ui.add_enabled_ui(traits.iter().any(|t| t.len() > 2), |ui| bouton(ui, "Poser sur la page", Bouton::Primaire, false, false)).inner.clicked();
                if bouton(ui, "Recommencer", Bouton::Normal, false, false).clicked() {
                    traits.clear();
                }
                quitter = bouton(ui, "Abandonner", Bouton::Normal, false, false).clicked();
            });
        });
        if fini {
            let traits: Vec<Vec<(f32, f32)>> = self.atelier.e.cahier.take().unwrap().into_iter().filter(|t| t.len() > 1).collect();
            let forme = Forme::Traits(traits);
            self.atelier.e.signature = Some((forme.clone(), 0.35));
            self.poser_objet(forme, 0.35, 170.0);
        }
        if quitter {
            self.atelier.e.cahier = None;
        }
    }

    fn vue_liste(&mut self, ui: &mut Ui, p: P) {
        let lot: Vec<usize> = (0..self.depot.len()).filter(|i| accepte(Outil::Pdf(p), &self.depot[*i])).collect();
        let (mut echange, mut retirer) = (None, None);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 44, right: 30, top: 26, bottom: 10 }).show(ui, |ui| {
                let (titre_, sous) = if p == P::Creer { ("Convertir en PDF", "Les fichiers se suivent dans cet ordre.") } else { ("Fusionner", "Le PDF final suivra cet ordre, de haut en bas.") };
                entete(ui, titre_, sous);
                if lot.iter().any(|i| self.depot[*i].document) {
                    self.carte_onlyoffice(ui);
                    ui.add_space(8.0);
                }
                for (rang, i) in lot.iter().enumerate() {
                    let d = &self.depot[*i];
                    egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, SOFT_LINE)).corner_radius(8).inner_margin(egui::Margin::symmetric(14, 9)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().interact_size.y = 34.0;
                        ui.horizontal(|ui| {
                            ui.label(gras(format!("{}", rang + 1), 15.0, TXT));
                            ui.add_space(4.0);
                            icone(ui, d.icone(), MUTED, 22.0);
                            let pages = self.atelier.docs.iter().find(|x| x.chemin == d.chemin).and_then(|x| x.tailles()).map(|t| format!("{} page{}", t.len(), pluriel(t.len())));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if bouton(ui, "Retirer", Bouton::Normal, true, false).clicked() {
                                    retirer = Some(*i);
                                }
                                if ui.add_enabled_ui(rang + 1 < lot.len(), |ui| bouton(ui, "Descendre", Bouton::Normal, true, false)).inner.clicked() {
                                    echange = Some((*i, lot[rang + 1]));
                                }
                                if ui.add_enabled_ui(rang > 0, |ui| bouton(ui, "Monter", Bouton::Normal, true, false)).inner.clicked() {
                                    echange = Some((*i, lot[rang - 1]));
                                }
                                ui.label(t(pages.unwrap_or_else(|| d.nature().into()), 13.5, MUTED));
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(t(nom(&d.chemin), 15.0, TXT)).truncate()));
                            });
                        });
                    });
                }
                if p == P::Fusionner && lot.len() == 1 {
                    ui.add_space(8.0);
                    ui.label(t("Ajoutez au moins un autre fichier : glissez-le ici, ou passez par le bouton du bas.", 14.5, MUTED));
                }
            });
        });
        if let Some((a, b)) = echange {
            self.depot.swap(a, b);
        }
        if let Some(i) = retirer {
            let parti = self.depot.remove(i).chemin;
            self.atelier.docs.retain(|d| d.chemin != parti);
            self.atelier.ranger();
            if self.depot.is_empty() {
                self.fermer_fichiers();
                self.aller(Outil::Pdf(p));
            }
        }
    }

    fn creer(&mut self, p: P) {
        let chemins: Vec<PathBuf> = self.depot.iter().filter(|d| accepte(Outil::Pdf(p), d)).map(|d| d.chemin.clone()).collect();
        let lot: Vec<(PathBuf, PathBuf)> = chemins.iter().map(|c| (c.clone(), self.atelier.docs.iter().find(|d| d.chemin == *c).map_or(c.clone(), |d| d.travail.clone()))).collect();
        if p == P::Fusionner && lot.len() < 2 {
            return self.toast("Ajoutez au moins un autre fichier à fusionner.");
        }
        let a4 = self.atelier.r.a4;
        let groupes: Vec<Vec<(PathBuf, PathBuf)>> = if p == P::Creer && !self.atelier.r.un_seul { lot.into_iter().map(|l| vec![l]).collect() } else { vec![lot] };
        let taches = groupes
            .into_iter()
            .map(|g| -> Tache {
                let premier = g[0].0.clone();
                (
                    nom(&premier),
                    Box::new(move |cb| {
                        let titre_ = if p == P::Fusionner { format!("{} fusionné.pdf", tige(&premier)) } else { format!("{}.pdf", tige(&premier)) };
                        let dst = libre(&premier.with_file_name(titre_));
                        let sources: Vec<PathBuf> = g.into_iter().map(|x| x.1).collect();
                        pdf::fusionner(&sources, a4, &dst, cb).map(|()| Produit::Fichier(dst))
                    }),
                )
            })
            .collect();
        self.lancer(taches, "On prépare le PDF", chemins);
    }

    fn vue_lecture(&mut self, ui: &mut Ui, p: P) {
        let Some((d, _, _)) = self.atelier.places.first().copied() else { return };
        let (chemin, travail) = (self.atelier.docs[d].chemin.clone(), self.atelier.docs[d].travail.clone());
        let mut lecture = std::mem::replace(&mut self.atelier.lecture, Lecture::Rien);
        let def = crate::catalogue::definition(Outil::Pdf(p)).expect("outil au catalogue");
        let n = self.atelier.docs[d].tailles().map_or(0, <[_]>::len);
        egui::Frame::new().inner_margin(egui::Margin { left: 44, right: 24, top: 26, bottom: 4 }).show(ui, |ui| {
            entete(ui, def.titre, &if self.atelier.docs.len() > 1 { format!("Pour « {} » seulement.", nom(&chemin)) } else { nom(&chemin) });
            match &mut lecture {
                Lecture::Rien | Lecture::EnCours => {
                    ui.label(t("Lecture du PDF…", 15.0, MUTED));
                }
                Lecture::Rate(e) => {
                    ui.label(gras(e.as_str(), 15.0, ROUGE));
                }
                Lecture::Infos(v) => {
                    for (valeur, (_, quoi)) in v.iter_mut().zip(pdf::CHAMPS_INFO) {
                        ui.label(gras(quoi, 14.0, TXT));
                        champ(ui, valeur, 460.0, "");
                        ui.add_space(8.0);
                    }
                }
                Lecture::Analyse(v) => {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        egui::Grid::new("analyse").num_columns(2).spacing(vec2(26.0, 11.0)).show(ui, |ui| {
                            for (a, b) in v {
                                ui.label(t(a.as_str(), 14.5, MUTED));
                                ui.scope(|ui| {
                                    ui.set_max_width((ui.available_width() - 20.0).max(200.0));
                                    ui.add(egui::Label::new(gras(b.as_str(), 14.5, TXT)).wrap());
                                });
                                ui.end_row();
                            }
                        });
                    });
                }
                Lecture::Signets(v) => {
                    if v.is_empty() {
                        ui.label(t("Ce PDF n'a pas encore de signets. Ajoutez-en un par chapitre : ils s'affichent à gauche dans les lecteurs de PDF.", 15.0, MUTED));
                    }
                    let mut retirer = None;
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        let mut plafond = 0;
                        for (i, s) in v.iter_mut().enumerate() {
                            s.niveau = s.niveau.min(plafond);
                            plafond = s.niveau + 1;
                            ui.horizontal(|ui| {
                                ui.add_space(s.niveau as f32 * 26.0);
                                champ(ui, &mut s.titre, 300.0 - s.niveau.min(6) as f32 * 26.0, "Titre");
                                let mut page = s.page + 1;
                                ui.add(egui::DragValue::new(&mut page).range(1..=n.max(1)).prefix("page "));
                                s.page = page - 1;
                                if ui.add_enabled_ui(s.niveau > 0, |ui| bouton(ui, "‹", Bouton::Normal, true, false)).inner.on_hover_text("Remonter d'un niveau").clicked() {
                                    s.niveau -= 1;
                                }
                                if ui.add_enabled_ui(i > 0, |ui| bouton(ui, "›", Bouton::Normal, true, false)).inner.on_hover_text("Ranger sous le précédent").clicked() {
                                    s.niveau += 1;
                                }
                                if bouton(ui, "Enlever", Bouton::Normal, true, false).clicked() {
                                    retirer = Some(i);
                                }
                            });
                        }
                    });
                    if let Some(i) = retirer {
                        v.remove(i);
                    }
                }
                Lecture::Champs(v) if v.is_empty() => {
                    ui.label(t("Ce PDF n'a pas de cases à remplir.", 15.0, TXT2));
                    ui.add_space(4.0);
                    ui.label(t("Pour écrire dessus quand même, utilisez Annoter.", 15.0, MUTED));
                    ui.add_space(12.0);
                    if bouton(ui, "Ouvrir Annoter", Bouton::Normal, false, false).clicked() {
                        self.ouvrir_outil(Outil::Pdf(P::Annoter));
                    }
                }
                Lecture::Champs(v) => {
                    let (large, haut) = (gauche(ui), ui.available_height());
                    ui.horizontal_top(|ui| {
                        let mut page = self.atelier.e.page.min(n.saturating_sub(1));
                        colonne(ui, REGLAGES, |ui| {
                            egui::ScrollArea::vertical().id_salt("champs").max_height(haut).min_scrolled_height(haut).auto_shrink([false, false]).show(ui, |ui| {
                                for c in v.iter_mut() {
                                    let r = match &mut c.saisie {
                                        Saisie::Case(oui) => ui.checkbox(oui, t(&c.libelle, 14.0, TXT)),
                                        Saisie::Texte(s) => {
                                            ui.label(t(&c.libelle, 13.5, TXT2));
                                            champ(ui, s, REGLAGES - 34.0, "")
                                        }
                                        Saisie::Choix(options, choisi) => {
                                            ui.label(t(&c.libelle, 13.5, TXT2));
                                            egui::ComboBox::from_id_salt(&c.nom)
                                                .width(REGLAGES - 34.0)
                                                .selected_text(if choisi.is_empty() { "Choisir…" } else { choisi.as_str() })
                                                .show_ui(ui, |ui| {
                                                    for o in options.iter() {
                                                        ui.selectable_value(choisi, o.clone(), o);
                                                    }
                                                })
                                                .response
                                        }
                                    };
                                    if r.has_focus() || r.clicked() {
                                        page = c.page;
                                    }
                                    ui.add_space(8.0);
                                }
                            });
                        });
                        ui.add_space(12.0);
                        self.atelier.e.page = page;
                        let (l, h) = self.atelier.docs[d].tailles().map_or(pdf::A4, |t| t[page]);
                        let taille = caler(vec2(l, h) * 3.0, vec2(large - 20.0, haut - 20.0));
                        let (rect, _) = ui.allocate_exact_size(taille, Sense::hover());
                        let tex = self.atelier.page(ui, &travail, page, rect.width());
                        poser_page(ui.painter(), tex.as_ref(), rect, 0);
                    });
                }
            }
        });
        if matches!(self.atelier.lecture, Lecture::Rien) && self.outil == Outil::Pdf(p) {
            self.atelier.lecture = lecture;
        }
    }

    fn enregistrer_lecture(&mut self) {
        let Some((d, _, _)) = self.atelier.places.first().copied() else { return };
        let (chemin, travail) = (self.atelier.docs[d].chemin.clone(), self.atelier.docs[d].travail.clone());
        type Ecrire = Box<dyn FnOnce(&Path, &Path) -> Res<()> + Send>;
        let (suffixe, f): (&str, Ecrire) = match &self.atelier.lecture {
            Lecture::Champs(c) => {
                let c = c.clone();
                ("rempli", Box::new(move |s, d| pdf::remplir(s, &c, d)))
            }
            Lecture::Infos(v) => {
                let v = v.clone();
                ("informations", Box::new(move |s, d| pdf::ecrire_infos(s, &v, d)))
            }
            Lecture::Signets(v) => {
                let v = v.clone();
                ("signets", Box::new(move |s, d| pdf::ecrire_signets(s, &v, d)))
            }
            _ => return,
        };
        self.une_tache(chemin.clone(), move |_| {
            let dst = libre(&chemin.with_file_name(format!("{} {suffixe}.pdf", tige(&chemin))));
            f(&travail, &dst).map(|()| Produit::Fichier(dst))
        });
    }

    fn comparer(&mut self) {
        let lots = self.lots(P::Comparer);
        if lots.len() < 2 {
            return self.toast("Il faut deux PDF à comparer.");
        }
        let (a, b) = (lots[0].1.clone(), lots[1].1.clone());
        self.atelier.ecarts = None;
        self.une_tache(lots[0].0.clone(), move |cb| pdf::comparer(&a, &b, cb).map(|e| Produit::Ecarts(a, b, e)));
    }

    fn vue_comparer(&mut self, ui: &mut Ui) {
        let Some((a, b, ecarts)) = self.atelier.ecarts.take() else {
            return self.vue_pages(ui, P::Comparer);
        };
        egui::ScrollArea::vertical().id_salt("ecarts").auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 34, right: 24, top: 24, bottom: 20 }).show(ui, |ui| {
                let n = ecarts.len();
                ui.label(titre(&if n == 0 { "Aucun mot ne change".to_string() } else { format!("{n} page{0} différente{0}", pluriel(n)) }, 26.0));
                ui.label(t("Rouge : enlevé du premier. Vert : ajouté dans le deuxième. Seul le texte est comparé, pas les images.", 14.5, MUTED));
                ui.add_space(12.0);
                for e in &ecarts {
                    ui.label(gras(format!("Page {}", e.page + 1), 15.0, TXT));
                    let large = (ui.available_width() - 24.0) / 2.0;
                    ui.horizontal_top(|ui| {
                        for (f, mots, teinte) in [(&a, &e.avant, Color32::from_rgba_unmultiplied(0xD8, 0x32, 0x1C, 90)), (&b, &e.apres, Color32::from_rgba_unmultiplied(0x1B, 0x9A, 0x50, 90))] {
                            self.page_marquee(ui, f, e.page, large, mots, teinte);
                            ui.add_space(8.0);
                        }
                    });
                    ui.add_space(18.0);
                }
            });
        });
        self.atelier.ecarts = Some((a, b, ecarts));
    }

    fn page_marquee(&mut self, ui: &mut Ui, f: &Path, page: usize, large: f32, mots: &[Mot], teinte: Color32) {
        let taille = self.atelier.docs.iter().find(|d| d.travail == f).and_then(|d| d.tailles()).and_then(|t| t.get(page).copied());
        let (l, h) = taille.unwrap_or(pdf::A4);
        let (rect, _) = ui.allocate_exact_size(vec2(large, large * h / l), Sense::hover());
        if taille.is_none() {
            ui.painter().rect_stroke(rect, 0, Stroke::new(1.0, LINE), StrokeKind::Inside);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Cette page n'existe pas ici", FontId::proportional(14.5), MUTED);
            return;
        }
        if ui.is_rect_visible(rect) {
            let tex = self.atelier.page(ui, f, page, large);
            poser_page(ui.painter(), tex.as_ref(), rect, 0);
            let k = large / l;
            for m in mots {
                ui.painter().rect_filled(Rect::from_min_max(rect.min + vec2(m.x0, m.y0) * k, rect.min + vec2(m.x1, m.y1) * k).expand(1.5), 2, teinte);
            }
        }
    }

    fn chercher(&mut self) {
        fn lister(d: &Path, v: &mut Vec<PathBuf>, niveau: usize) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let (p, genre) = (e.path(), e.file_type());
                if genre.is_ok_and(|g| g.is_dir()) && niveau < 12 {
                    lister(&p, v, niveau + 1);
                } else if ext(&p) == "pdf" {
                    v.push(p);
                }
            }
        }
        let sources: Vec<PathBuf> = self.depot.iter().filter(|d| accepte(Outil::Pdf(P::Chercher), d)).map(|d| self.atelier.docs.iter().find(|x| x.chemin == d.chemin).map_or(d.chemin.clone(), |x| x.travail.clone())).collect();
        let mots = self.atelier.r.cherche.trim().to_string();
        let Some(source) = self.depot.first().map(|d| d.chemin.clone()) else { return };
        if mots.is_empty() {
            return self.toast("Écrivez un mot à chercher.");
        }
        (self.atelier.trouvailles, self.atelier.trouvaille) = (None, 0);
        self.une_tache(source, move |cb| {
            let mut v = Vec::new();
            for s in &sources {
                if s.is_dir() {
                    lister(s, &mut v, 0);
                } else {
                    v.push(s.clone());
                }
            }
            v.sort();
            if v.is_empty() {
                return Err("Aucun PDF dans ce dossier.".into());
            }
            pdf::chercher(&v, &mots, cb).map(|(t, i)| Produit::Trouvailles(mots, t, i))
        });
    }

    fn vue_chercher(&mut self, ui: &mut Ui) {
        let Some((mots, v, illisibles)) = self.atelier.trouvailles.take() else {
            egui::Frame::new().inner_margin(egui::Margin { left: 44, right: 30, top: 26, bottom: 10 }).show(ui, |ui| {
                entete(ui, "Chercher dans des PDF", "Écrivez un mot dans la barre du bas. Les résultats donnent le fichier et la page.");
                for d in &self.depot {
                    ui.horizontal(|ui| {
                        icone(ui, d.icone(), MUTED, 22.0);
                        ui.label(t(d.chemin.display().to_string(), 14.5, TXT2));
                    });
                }
            });
            return;
        };
        let noms: HashMap<PathBuf, String> = self.atelier.docs.iter().map(|d| (d.travail.clone(), nom(&d.chemin))).collect();
        let vrai_nom = |f: &Path| noms.get(f).cloned().unwrap_or_else(|| nom(f));
        let mut choisi = self.atelier.trouvaille;
        egui::Frame::new().inner_margin(egui::Margin { left: 34, right: 20, top: 24, bottom: 0 }).show(ui, |ui| {
            ui.label(titre(&match v.len() {
                0 => format!("« {mots} » n'apparaît nulle part"),
                n => format!("« {mots} » : {n} résultat{}", pluriel(n)),
            }, 24.0));
            if !illisibles.is_empty() {
                ui.label(t(format!("Non lus, protégés ou abîmés : {}", illisibles.join(", ")), 13.5, MUTED));
            }
            ui.add_space(10.0);
            let (large, haut) = (ui.available_width(), ui.available_height());
            let liste = large * 0.52;
            ui.horizontal_top(|ui| {
                colonne(ui, liste, |ui| {
                    egui::ScrollArea::vertical().id_salt("trouvailles").max_height(haut).min_scrolled_height(haut).auto_shrink([false, false]).show_rows(ui, 74.0, v.len(), |ui, rangees| {
                        for i in rangees {
                            let tr = &v[i];
                            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::click());
                            if i == choisi || r.hovered() {
                                ui.painter().rect_filled(rect, 7, if i == choisi { CARD } else { SOFT });
                            }
                            let p = ui.painter().with_clip_rect(rect.shrink(8.0));
                            p.text(rect.min + vec2(12.0, 10.0), Align2::LEFT_TOP, format!("{}, page {}", vrai_nom(&tr.fichier), tr.page + 1), police_gras(13.5), if i == choisi { ACCENT_DARK } else { TXT });
                            let g = p.layout(tr.extrait.clone(), FontId::proportional(13.0), TXT2, rect.width() - 24.0);
                            p.galley(rect.min + vec2(12.0, 29.0), g, TXT2);
                            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                choisi = i;
                            }
                        }
                    });
                });
                if let Some(tr) = v.get(choisi) {
                    ui.add_space(10.0);
                    let taille = caler(vec2(pdf::A4.0, pdf::A4.1) * 2.0, vec2(large - liste - 40.0, haut - 16.0));
                    let (rect, _) = ui.allocate_exact_size(taille, Sense::hover());
                    let tex = self.atelier.page(ui, &tr.fichier, tr.page, rect.width());
                    let vrai = tex.as_ref().map_or(rect, |t| Rect::from_min_size(rect.min, caler(t.resolution_vec2() * 4.0, rect.size())));
                    poser_page(ui.painter(), tex.as_ref(), vrai, 0);
                }
            });
        });
        self.atelier.trouvaille = choisi;
        self.atelier.trouvailles = Some((mots, v, illisibles));
    }

    pub fn p_page_web(&mut self, ui: &mut Ui) {
        entete(ui, "Page web vers PDF", "Workbench ouvre la page avec Edge ou Chrome, sans la montrer, et l'enregistre.");
        let mut agir = false;
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let r = champ(ui, &mut self.atelier.r.url, 440.0, "https://fr.wikipedia.org/wiki/Annecy");
            let pret = self.travail.is_none() && bureau::adresse(&self.atelier.r.url).is_some();
            agir = ui.add_enabled_ui(pret, |ui| bouton(ui, "Enregistrer en PDF", Bouton::Primaire, true, false)).inner.clicked() || (pret && r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
        });
        ui.add_space(4.0);
        if bureau::navigateur().is_none() {
            ui.label(gras("Il faut Edge ou Chrome sur cet ordinateur.", 14.0, ROUGE));
        } else {
            note(ui, "La page est ouverte sans vos comptes : ce qui demande une connexion ne sera pas visible.");
        }
        if agir {
            let url = self.atelier.r.url.trim().to_string();
            let hote = bureau::adresse(&url).unwrap_or_default().split("://").nth(1).and_then(|r| r.split(['/', '?', '#', ':']).next()).unwrap_or("page").trim_start_matches("www.").to_string();
            let Some(dst) = rfd::FileDialog::new().set_title("Enregistrer la page en PDF").set_file_name(format!("{hote}.pdf")).add_filter("PDF", &["pdf"]).save_file() else { return };
            self.lancer(vec![(hote, Box::new(move |cb| bureau::page_web(&url, &dst, cb).map(Produit::Fichier)))], "On enregistre la page", vec![]);
        }
        self.progression(ui);
    }

    pub fn resume_fichiers(&self) -> String {
        let n = self.atelier.nombre_de_pages();
        if self.depot.iter().any(|d| d.pdf) && n > 0 {
            return format!("{n} page{}, {}", pluriel(n), poids(self.atelier.poids_total()));
        }
        match self.depot.first() {
            Some(d) if d.fichier => poids(d.chemin.metadata().map_or(0, |m| m.len())),
            Some(d) => d.nature().into(),
            None => String::new(),
        }
    }
}

fn peindre(p: &egui::Painter, ui: &Ui, o: &Objet, vers: &dyn Fn((f32, f32)) -> Pos2, k: f32) {
    let [x0, y0, x1, y1] = o.cadre();
    let r = Rect::from_min_max(vers((x0, y0)), vers((x1, y1)));
    let encre = encre_de(o.couleur);
    let s = Stroke::new((o.epaisseur * k).max(1.0), encre);
    match &o.forme {
        Forme::Texte(texte, corps) => {
            let police = FontId::new(corps * k, FontFamily::Name("helvetica".into()));
            for (i, l) in texte.lines().enumerate() {
                p.text(vers((x0, y0 + corps * (0.95 + 1.25 * i as f32))) + vec2(0.0, corps * k * 0.22), Align2::LEFT_BOTTOM, l, police.clone(), encre);
            }
        }
        Forme::Traits(v) => v.iter().for_each(|l| {
            p.add(Shape::line(l.iter().map(|q| vers(*q)).collect(), s));
        }),
        Forme::Surligne => {
            p.rect_filled(r, 0, encre.gamma_multiply(0.45));
        }
        Forme::Cadre => {
            p.rect_stroke(r, 0, s, StrokeKind::Middle);
        }
        Forme::Fleche => {
            p.line_segment([vers(o.a), vers(o.b)], s);
            p.add(Shape::line(o.pointe().iter().map(|q| vers(*q)).collect(), s));
        }
        Forme::Image(im) => {
            let cle = egui::Id::unique(("objet", Arc::as_ptr(im) as usize));
            let tex = ui.ctx().data_mut(|d| d.get_temp::<TextureHandle>(cle)).unwrap_or_else(|| {
                let t = ui.ctx().load_texture("objet", egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw()), egui::TextureOptions::LINEAR);
                ui.ctx().data_mut(|d| d.insert_temp(cle, t.clone()));
                t
            });
            p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), BLANC);
        }
        Forme::Cache => {
            p.rect_filled(r, 0, Color32::from_black_alpha(225));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rangement_des_pages() {
        let v = ["a", "b", "c", "d", "e"];
        let d = |c: &[usize], vers| {
            let (v, c) = deplacer(&v, &c.iter().copied().collect(), vers);
            (v.concat(), c.into_iter().collect::<Vec<_>>())
        };
        assert_eq!(d(&[0], 3), ("bcade".into(), vec![2]));
        assert_eq!(d(&[3, 4], 0), ("deabc".into(), vec![0, 1]));
        assert_eq!(d(&[1, 3], 5), ("acebd".into(), vec![3, 4]));
        assert_eq!(d(&[2], 2), ("abcde".into(), vec![2]));
        assert_eq!(ecrire_pages(&BTreeSet::from([0, 1, 2, 4, 6, 7])), "1-3, 5, 7-8");
        assert_eq!(ecrire_pages(&BTreeSet::new()), "");
    }

    #[test]
    fn disposition() {
        let (r, h) = disposer(&[(595.0, 842.0), (842.0, 595.0), (595.0, 842.0), (595.0, 842.0)], 800.0, 212.0);
        assert!(r[0].top() == r[2].top() && r[3].top() > r[0].bottom() + 30.0 && h > r[3].bottom());
        assert!(r.iter().all(|r| r.left() >= 0.0 && r.right() <= 800.0 && r.width() <= 212.1));
        assert!(r.windows(2).take(2).all(|w| w[0].right() < w[1].left()));
        assert_eq!(disposer(&[(595.0, 842.0)], 200.0, 420.0).0.len(), 1);
    }

    #[test]
    fn signature_sur_papier() {
        let im = image::RgbaImage::from_fn(2, 1, |x, _| if x == 0 { image::Rgba([250, 250, 245, 255]) } else { image::Rgba([20, 20, 60, 255]) });
        let s = signature_de_photo(im);
        assert_eq!((s.get_pixel(0, 0)[3], s.get_pixel(1, 0)[3]), (0, 255));
    }
}

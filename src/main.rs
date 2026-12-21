#![windows_subsystem = "windows"]
mod archives;
mod atelier;
mod bureau;
mod calque;
mod catalogue;
mod convert;
mod cote;
mod dessin;
mod fond;
mod moteur;
mod ocr;
mod outils;
mod panneaux;
mod pdf;
mod pdfium;
mod securite;

use catalogue::{accepte, definition, depuis_nom, Depose, Groupe, Outil, OUTILS, P};
use convert::{Genre, Info, Qualite};
use dessin::*;
use eframe::egui::{self, vec2, Align, Align2, Color32, Layout, Rect, Sense, Stroke, TextureHandle, Vec2};
use moteur::{nom, pluriel, poids, tige, Erreur, Res};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub struct Fichier {
    pub chemin: PathBuf,
    pub genre: Genre,
    pub taille: u64,
    pub info: Option<Info>,
    pub cibles: Vec<&'static str>,
    pub cible: usize,
}

pub enum Produit {
    Rien,
    Fichier(PathBuf),
    Extraction(archives::Rapport),
    Zip(PathBuf),
    Scan(securite::Resultat),
    Empreintes(PathBuf, outils::Empreintes),
    Lot(Vec<PathBuf>),
    Note(String),
    Ecarts(PathBuf, PathBuf, Vec<pdf::Ecart>),
    Trouvailles(String, Vec<pdf::Trouvaille>, Vec<String>),
}
pub type Tache = (String, Box<dyn FnOnce(&dyn Fn(f32)) -> Res<Produit> + Send>);

pub struct ZipPret {
    zip: PathBuf,
    dest: PathBuf,
    rapport: Result<archives::Rapport, String>,
    vers: Outil,
}
pub enum Msg {
    Info(PathBuf, Info),
    Apercu(Cle, Option<egui::ColorImage>),
    Zip(ZipPret),
    Avance(f32, String),
    Fini(Vec<Produit>),
    Erreur(String, String),
    Annule(Vec<Produit>),
    Modele(Result<(), String>),
    PdfOuvert(PathBuf, Result<Vec<(f32, f32)>, String>),
    PdfPage(atelier::ClePage, Option<egui::ColorImage>),
    Suite(Box<dyn FnOnce(&mut App) + Send>),
}

pub struct Travail {
    message: String,
    phase: String,
    frac: f32,
    debut: Instant,
    annulation: bool,
}
#[derive(Clone, Default)]
pub struct Bilan {
    pub titre: String,
    pub echec: bool,
    pub detail: String,
    pub montrer: Option<PathBuf>,
    pub voir_zip: Option<PathBuf>,
    pub recommencer: bool,
    pub seul: bool,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Cle {
    chemin: PathBuf,
    max: u32,
    pos: i64,
}
enum Apercu {
    EnCours,
    Pret(TextureHandle),
    Rate,
}

struct FenetreResultat {
    produits: Vec<PathBuf>,
    source: Option<PathBuf>,
    i0: Info,
    i1: Info,
    total: u64,
    x: f32,
}

#[derive(PartialEq)]
pub enum Modele {
    Inconnu,
    Chargement,
    Pret,
    Echec(String),
}

pub struct App {
    ctx: egui::Context,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    pub outil: Outil,
    pub depot: Vec<Depose>,
    pub fichiers: Vec<Fichier>,
    origine_zip: HashMap<PathBuf, PathBuf>,
    extractions: HashSet<PathBuf>,
    zips_prets: Vec<ZipPret>,
    resultats: Vec<PathBuf>,
    sources: Vec<PathBuf>,
    toast: Option<(String, f64)>,
    pub travail: Option<Travail>,
    pub bilan: Option<Bilan>,
    fenetre: Option<FenetreResultat>,
    apercus: HashMap<Cle, Apercu>,
    compteur: u64,
    pub damier: TextureHandle,
    pub modele: Modele,
    pub qualite: Qualite,
    pub e: panneaux::Etats,
    pub atelier: atelier::Atelier,
    pub recents: cote::Recents,
    pub onlyoffice: bureau::OnlyOffice,
    pub cherche: String,
    pub tout: bool,
    pub animations: bool,
    quitter: bool,
}

fn zip_temp() -> PathBuf {
    std::env::temp_dir().join("workbench_zip")
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, arguments: Vec<String>) -> Self {
        let ctx = cc.egui_ctx.clone();
        polices(&ctx);
        theme(&ctx);
        let (tx, rx) = mpsc::channel();
        let animations = windows::UI::ViewManagement::UISettings::new().and_then(|u| u.AnimationsEnabled()).unwrap_or(true);
        if !animations {
            ctx.all_styles_mut(|s| s.animation_time = 0.0);
        }
        let demandes = atelier::rendeur(tx.clone(), ctx.clone());
        let mut app = App {
            damier: texture_damier(&ctx),
            ctx,
            tx,
            rx,
            outil: Outil::Accueil,
            depot: vec![],
            fichiers: vec![],
            origine_zip: HashMap::new(),
            extractions: HashSet::new(),
            zips_prets: vec![],
            resultats: vec![],
            sources: vec![],
            toast: None,
            travail: None,
            bilan: None,
            fenetre: None,
            apercus: HashMap::new(),
            compteur: 0,
            modele: Modele::Inconnu,
            qualite: Qualite::Normale,
            e: panneaux::Etats::default(),
            atelier: atelier::Atelier::nouveau(demandes),
            recents: cote::Recents::lire(),
            onlyoffice: bureau::onlyoffice(),
            cherche: String::new(),
            tout: false,
            animations,
            quitter: false,
        };
        let mut vers = None;
        let mut chemins = Vec::new();
        let mut it = arguments.into_iter();
        while let Some(a) = it.next() {
            if a == "--outil" {
                vers = it.next().and_then(|n| depuis_nom(&n));
            } else if Path::new(&a).exists() {
                chemins.push(PathBuf::from(a));
            }
        }
        if !chemins.is_empty() {
            app.deposer(chemins);
        }
        if let Some(o) = vers {
            app.ouvrir_outil(o);
        }
        app
    }

    pub fn toast(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), self.ctx.input(|i| i.time) + 5.0));
    }

    pub fn occupe(&mut self) -> bool {
        if self.travail.is_some() {
            self.toast("Traitement en cours, patientez ou cliquez sur Annuler.");
        }
        self.travail.is_some()
    }

    pub fn aller(&mut self, outil: Outil) {
        if self.travail.is_some() {
            if outil != self.outil {
                self.toast("Traitement en cours, patientez ou cliquez sur Annuler.");
            }
            return;
        }
        self.outil = outil;
        self.bilan = None;
        self.apercus.clear();
        if outil == Outil::Mdp && self.e.mdp.mot.is_empty() {
            self.tirer_mdp();
        }
    }

    pub fn deposer(&mut self, chemins: Vec<PathBuf>) {
        if chemins.is_empty() || self.occupe() {
            return;
        }
        let nouveaux: Vec<Depose> = chemins.into_iter().map(Depose::nouveau).collect();
        let outil = self.outil;
        if !nouveaux.iter().any(|d| accepte(outil, d)) {
            return self.deposer_accueil(nouveaux);
        }
        let (bons, refuses): (Vec<Depose>, Vec<Depose>) = nouveaux.into_iter().partition(|d| accepte(outil, d));
        if !refuses.is_empty() {
            let noms: Vec<String> = refuses.iter().take(3).map(|d| nom(&d.chemin)).collect();
            self.toast(format!("Laissé de côté : {}", noms.join(", ")));
        }
        if matches!(outil, Outil::Securite | Outil::Empreintes) || (outil == Outil::Archives && bons.iter().all(|d| d.zip)) {
            self.depot.clear();
        }
        self.poser(bons);
        if !matches!(outil, Outil::Pdf(_)) {
            self.alimenter(outil);
        }
    }

    fn poser(&mut self, depot: Vec<Depose>) {
        for d in depot {
            if !self.depot.iter().any(|x| x.chemin == d.chemin) {
                self.recents.fichier(d.chemin.clone());
                if d.pdf {
                    self.atelier.poser(vec![d.chemin.clone()]);
                }
                self.depot.push(d);
            }
        }
    }

    fn deposer_accueil(&mut self, depot: Vec<Depose>) {
        if !depot.iter().any(|d| OUTILS.iter().any(|o| accepte(o.cle, d))) {
            return self.toast("Aucun outil ne s'applique à ce fichier.");
        }
        if self.fermer_fichiers() {
            self.poser(depot);
            self.accueil();
        }
    }

    fn accueil(&mut self) {
        self.aller(Outil::Accueil);
        if self.depot.iter().any(|d| d.pdf) {
            self.ouvrir_outil(Outil::Pdf(P::Reorganiser));
        }
    }

    pub fn fermer_fichiers(&mut self) -> bool {
        if self.occupe() || (self.atelier.a_perdre() && !confirmer_perte()) {
            return false;
        }
        self.depot.clear();
        self.fichiers.clear();
        self.resultats.clear();
        self.atelier.vider();
        (self.e.zip, self.e.scan, self.e.emp) = Default::default();
        (self.bilan, self.tout) = (None, false);
        self.cherche.clear();
        true
    }

    pub fn choisir_medias(&mut self) -> Vec<PathBuf> {
        let medias: Vec<&str> = convert::IMAGES.iter().chain(&convert::IMAGES_LUES).chain(&convert::VIDEOS).chain(&convert::SONS).copied().chain(["zip"]).collect();
        rfd::FileDialog::new().set_title("Choisir des images, des vidéos, des sons ou un zip").add_filter("Médias et archives zip", &medias).add_filter("Tous les fichiers", &["*"]).pick_files().unwrap_or_default()
    }

    pub fn choisir_pour(&mut self, outil: Outil) {
        let images = || convert::IMAGES.iter().chain(&convert::IMAGES_LUES).chain(&bureau::DOCUMENTS).copied();
        let (quoi, formats): (&str, Vec<&str>) = match outil {
            Outil::Pdf(P::Creer) => ("Documents et images", images().collect()),
            Outil::Pdf(P::Fusionner) => ("PDF, documents et images", images().chain(["pdf"]).collect()),
            Outil::Pdf(_) => ("PDF", vec!["pdf"]),
            _ => ("Tous les fichiers", vec!["*"]),
        };
        let choisis = rfd::FileDialog::new().set_title("Quels fichiers poser sur la table ?").add_filter(quoi, &formats).pick_files().unwrap_or_default();
        self.deposer(choisis);
    }

    pub fn ouvrir_outil(&mut self, cle: Outil) {
        if self.occupe() {
            return;
        }
        let seul = definition(cle).is_some_and(|d| d.groupe == Groupe::Seul);
        let utile = self.depot.iter().any(|d| accepte(cle, d));
        if !seul && !utile && !self.depot.is_empty() && !self.fermer_fichiers() {
            return;
        }
        if let Outil::Pdf(p) = cle {
            if !self.quitter_rangement(p) {
                return;
            }
        }
        self.recents.outil(cle);
        if utile {
            self.alimenter(cle);
        } else {
            self.aller(cle);
        }
    }

    fn alimenter(&mut self, cle: Outil) {
        let lot: Vec<PathBuf> = self.depot.iter().filter(|d| accepte(cle, d)).map(|d| d.chemin.clone()).collect();
        match cle {
            Outil::Securite => self.choisir_dossier_scan(lot[0].clone()),
            Outil::Archives => self.recevoir_archives(lot),
            Outil::Empreintes => {
                self.aller(cle);
                self.choisir_empreinte(lot[0].clone());
            }
            Outil::Convertir | Outil::Fond | Outil::Taille | Outil::Couper => self.ajouter(lot, Some(cle)),
            _ => self.aller(cle),
        }
    }

    pub fn ajouter(&mut self, chemins: Vec<PathBuf>, vers: Option<Outil>) {
        if self.occupe() || chemins.is_empty() {
            return;
        }
        let vers = vers.unwrap_or(if self.outil == Outil::Accueil { Outil::Convertir } else { self.outil });
        let (zips, reste): (Vec<PathBuf>, Vec<PathBuf>) = chemins.into_iter().partition(|p| moteur::ext(p) == "zip" && p.is_file());
        for z in &zips {
            if self.fichiers.iter().any(|f| self.origine_zip.get(&f.chemin) == Some(z)) {
                self.aller(vers);
            } else {
                self.ouvrir_zip_medias(z.clone(), vers);
            }
        }
        if !zips.is_empty() && reste.is_empty() {
            return;
        }
        let (mut refuses, mut nouveaux) = (Vec::new(), Vec::new());
        for p in reste {
            match convert::genre(&p) {
                None => refuses.push(nom(&p)),
                Some(_) if self.fichiers.iter().any(|f| f.chemin == p) => {}
                Some(genre) => {
                    nouveaux.push((p.clone(), genre));
                    self.fichiers.push(Fichier { taille: p.metadata().map_or(0, |m| m.len()), chemin: p, genre, info: None, cibles: vec![], cible: 0 });
                }
            }
        }
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            for (p, g) in nouveaux {
                let info = convert::sonder(&p, g);
                let _ = tx.send(Msg::Info(p, info));
                ctx.request_repaint();
            }
        });
        self.resultats.clear();
        if !refuses.is_empty() {
            refuses.truncate(3);
            self.toast(format!("Ignoré(s) : {}", refuses.join(", ")));
        }
        self.aller(vers);
    }

    fn dossier_extraction(z: &Path) -> PathBuf {
        use sha2::Digest;
        let cle = match z.metadata() {
            Ok(m) => format!("{}|{}|{:?}", z.display(), m.len(), m.modified().ok()),
            Err(_) => z.display().to_string(),
        };
        let h: String = sha2::Sha256::digest(cle.as_bytes()).iter().take(4).map(|o| format!("{o:02x}")).collect();
        zip_temp().join(format!("{}_{h}", tige(z).chars().take(40).collect::<String>()))
    }

    pub fn ouvrir_zip_medias(&mut self, z: PathBuf, vers: Outil) {
        let dest = Self::dossier_extraction(&z);
        let deja = self.extractions.contains(&dest);
        self.toast(format!("Ouverture de « {} »...", nom(&z)));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let rapport = if deja {
                let mut extraits = Vec::new();
                fn lister(d: &Path, v: &mut Vec<PathBuf>) {
                    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                        if e.path().is_dir() {
                            lister(&e.path(), v)
                        } else {
                            v.push(e.path())
                        }
                    }
                }
                lister(&dest, &mut extraits);
                extraits.sort();
                Ok(archives::Rapport { dest: dest.clone(), extraits, ..Default::default() })
            } else {
                if dest.starts_with(zip_temp()) {
                    let _ = std::fs::remove_dir_all(&dest);
                }
                archives::extraire_medias(&z, &dest, &|_| {}).map_err(|e| e.to_string())
            };
            let _ = tx.send(Msg::Zip(ZipPret { zip: z, dest, rapport, vers }));
            ctx.request_repaint();
        });
    }

    fn zip_pret(&mut self, z: ZipPret) {
        self.extractions.insert(z.dest);
        let rapport = match z.rapport {
            Ok(r) => r,
            Err(e) => return self.toast(e),
        };
        let medias: Vec<PathBuf> = rapport.extraits.iter().filter(|p| convert::est_media(&nom(p))).cloned().collect();
        for p in &medias {
            self.origine_zip.insert(p.clone(), z.zip.clone());
        }
        if medias.is_empty() {
            let detail = if rapport.chiffres.is_empty() { String::new() } else { format!(" ({} fichier(s) chiffré(s) ignoré(s))", rapport.chiffres.len()) };
            return self.toast(format!("Aucune image, vidéo ou son dans « {} »{detail}.", nom(&z.zip)));
        }
        let n = medias.len();
        self.ajouter(medias, Some(z.vers));
        self.toast(format!("« {} » : {n} média{1} ajouté{1}, résultats dans « {2}_workbench »", nom(&z.zip), pluriel(n), tige(&z.zip)));
    }

    pub fn dossier_sortie(&self, src: &Path) -> PathBuf {
        match self.origine_zip.get(src) {
            Some(z) => z.with_file_name(format!("{}_workbench", tige(z))),
            None => src.parent().map(Path::to_path_buf).unwrap_or_default(),
        }
    }

    pub fn retirer(&mut self, chemin: &Path) {
        if !self.occupe() {
            self.fichiers.retain(|f| f.chemin != chemin);
            self.depot.retain(|d| d.chemin != chemin);
        }
    }
    pub fn vider(&mut self) {
        let outil = self.outil;
        if self.fermer_fichiers() {
            self.aller(outil);
        }
    }

    pub fn apercu(&mut self, chemin: &Path, max: u32, pos: Option<f64>) -> Option<TextureHandle> {
        let cle = Cle { chemin: chemin.to_path_buf(), max, pos: pos.map_or(-1, |p| (p * 1000.0) as i64) };
        match self.apercus.get(&cle) {
            Some(Apercu::Pret(t)) => return Some(t.clone()),
            Some(_) => return None,
            None => {}
        }
        self.apercus.insert(cle.clone(), Apercu::EnCours);
        self.compteur += 1;
        let tmp = std::env::temp_dir().join(format!("workbench_apercu_{}_{}.png", std::process::id(), self.compteur));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let image = convert::vignette(&cle.chemin, &tmp, max, pos).ok().and_then(|p| image::open(p).ok()).map(|i| {
                let i = i.to_rgba8();
                egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())
            });
            let _ = std::fs::remove_file(&tmp);
            let _ = tx.send(Msg::Apercu(cle, image));
            ctx.request_repaint();
        });
        None
    }
    pub fn apercu_rate(&self, chemin: &Path, max: u32) -> bool {
        matches!(self.apercus.get(&Cle { chemin: chemin.to_path_buf(), max, pos: -1 }), Some(Apercu::Rate))
    }

    pub fn lancer(&mut self, taches: Vec<Tache>, message: &str, sources: Vec<PathBuf>) {
        if taches.is_empty() || self.travail.is_some() {
            return;
        }
        moteur::reprendre();
        self.sources = sources;
        self.bilan = None;
        self.travail = Some(Travail { message: message.into(), phase: taches[0].0.clone(), frac: 0.0, debut: Instant::now(), annulation: false });
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let n = taches.len() as f32;
        std::thread::spawn(move || {
            let envoyer = |m: Msg| {
                let _ = tx.send(m);
                ctx.request_repaint();
            };
            let mut produits = Vec::new();
            for (i, (nom, travail)) in taches.into_iter().enumerate() {
                let avance = |f: f32| envoyer(Msg::Avance((i as f32 + f.clamp(0.0, 1.0)) / n, nom.clone()));
                avance(0.0);
                match travail(&avance) {
                    Ok(p) => produits.push(p),
                    Err(Erreur::Annule) => return envoyer(Msg::Annule(produits)),
                    Err(Erreur::Msg(m)) => return envoyer(Msg::Erreur(m, nom)),
                }
                if moteur::annule() {
                    return envoyer(Msg::Annule(produits));
                }
            }
            envoyer(Msg::Fini(produits));
        });
    }

    fn recevoir(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Info(p, info) => {
                    for f in self.fichiers.iter_mut().filter(|f| f.chemin == p) {
                        f.cibles = convert::cibles(&p, f.genre, info.son);
                        f.cible = 0;
                        f.info = Some(info.clone());
                    }
                }
                Msg::Apercu(cle, image) => {
                    if let Some(a) = self.apercus.get_mut(&cle) {
                        *a = match image {
                            Some(i) => Apercu::Pret(self.ctx.load_texture("apercu", i, egui::TextureOptions::LINEAR)),
                            None => Apercu::Rate,
                        };
                    }
                }
                Msg::Zip(z) => self.zips_prets.push(z),
                Msg::Avance(f, phase) => {
                    if let Some(t) = &mut self.travail {
                        (t.frac, t.phase) = (f, phase);
                    }
                }
                Msg::Fini(p) => self.fini(p),
                Msg::Erreur(m, quoi) => {
                    self.repos();
                    self.bilan = Some(Bilan { titre: format!("Échec sur {quoi}"), echec: true, detail: m.chars().take(300).collect(), ..Default::default() });
                }
                Msg::Annule(p) => {
                    self.repos();
                    let faits = fichiers_de(&p);
                    let n = faits.len();
                    let detail = if n > 0 { format!("{n} fichier{0} déjà enregistré{0} avant l'arrêt", pluriel(n)) } else { "aucun fichier n'a été écrit".into() };
                    self.bilan = Some(Bilan { titre: "Traitement annulé".into(), detail, montrer: faits.first().cloned(), ..Default::default() });
                    if n > 0 {
                        self.resultats = faits;
                    }
                }
                Msg::Modele(r) => {
                    self.modele = match r {
                        Ok(()) => Modele::Pret,
                        Err(e) => Modele::Echec(e),
                    }
                }
                Msg::PdfOuvert(p, r) => self.atelier.ouvert(p, r),
                Msg::PdfPage(cle, image) => {
                    let tex = image.map(|i| self.ctx.load_texture("page", i, egui::TextureOptions::LINEAR));
                    self.atelier.page_prete(cle, tex);
                }
                Msg::Suite(f) => f(self),
            }
        }
        if self.travail.is_none() {
            for z in std::mem::take(&mut self.zips_prets) {
                self.zip_pret(z);
            }
        }
    }

    fn repos(&mut self) {
        self.travail = None;
        moteur::reprendre();
    }

    fn fini(&mut self, produits: Vec<Produit>) {
        self.repos();
        let faits = fichiers_de(&produits);
        let mut notes = Vec::new();
        for p in produits {
            match p {
                Produit::Extraction(r) => {
                    let rien = r.extraits.is_empty();
                    self.bilan = Some(Bilan {
                        titre: if rien { "Rien n'a été extrait" } else { "C'est prêt !" }.into(),
                        detail: format!("{}\ndans « {} »", r.resume(), r.dest.display()),
                        montrer: r.extraits.first().cloned(),
                        ..Default::default()
                    });
                    if !rien {
                        self.toast("Extrait");
                    }
                }
                Produit::Zip(z) => {
                    let taille = z.metadata().map_or(0, |m| m.len());
                    self.bilan = Some(Bilan {
                        titre: "C'est prêt !".into(),
                        detail: format!("« {} », {}\ndans « {} »", nom(&z), poids(taille), z.parent().unwrap_or(&z).display()),
                        montrer: Some(z.clone()),
                        voir_zip: Some(z),
                        ..Default::default()
                    });
                    self.toast("Archivé");
                }
                Produit::Scan(r) => {
                    self.e.scan.resultat = Some(r);
                    self.e.scan.choisi = None;
                    self.toast("Analyse terminée");
                }
                Produit::Empreintes(p, e) => self.e.emp.resultat = Some((p, e)),
                Produit::Note(n) => notes.push(n),
                Produit::Ecarts(a, b, e) => self.atelier.ecarts = Some((a, b, e)),
                Produit::Trouvailles(mots, t, i) => self.atelier.trouvailles = Some((mots, t, i)),
                Produit::Fichier(_) | Produit::Lot(_) | Produit::Rien => {}
            }
        }
        if matches!(self.outil, Outil::Pdf(_) | Outil::PageWeb) {
            return self.fini_pdf(faits, notes);
        }
        let Some(premier) = faits.first().cloned() else { return };
        let (n, total) = (faits.len(), faits.iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum::<u64>());
        self.bilan = Some(Bilan {
            titre: "C'est prêt !".into(),
            detail: format!("{n} fichier{}, {}, dans « {} »", pluriel(n), poids(total), premier.parent().map(nom).unwrap_or_default()),
            montrer: Some(premier.clone()),
            recommencer: true,
            ..Default::default()
        });
        self.toast = Some(("Enregistré".into(), f64::MAX));
        let source = self.sources.first().cloned();
        let sonde = |p: &Path| convert::genre(p).map(|g| convert::sonder(p, g)).unwrap_or_default();
        self.fenetre = Some(FenetreResultat { i0: source.as_deref().map(sonde).unwrap_or_default(), i1: sonde(&premier), source, produits: faits.clone(), total, x: 0.5 });
        self.resultats = faits;
    }

    fn fini_pdf(&mut self, faits: Vec<PathBuf>, notes: Vec<String>) {
        let Some(premier) = faits.first().cloned() else {
            if let Some(n) = notes.into_iter().next() {
                self.bilan = Some(Bilan { titre: "Aucun fichier écrit".into(), detail: n, ..Default::default() });
            }
            return;
        };
        self.atelier.enregistre();
        let somme = |v: &[PathBuf]| v.iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum::<u64>();
        let (n, apres) = (faits.len(), somme(&faits));
        let mut detail = match n {
            1 => format!("{}, {}", nom(&premier), poids(apres)),
            _ => format!("{n} fichiers, {}, dans « {} »", poids(apres), premier.parent().map(nom).unwrap_or_default()),
        };
        if self.outil == Outil::Pdf(P::Compresser) && notes.is_empty() {
            let avant = somme(&self.sources).max(1);
            detail += &format!(" au lieu de {} (−{:.0} %)", poids(avant), 100.0 - apres as f64 * 100.0 / avant as f64);
        } else if !notes.is_empty() {
            detail += &format!(". {} déjà au plus léger", notes.len());
        }
        self.bilan = Some(Bilan { titre: "Enregistré".into(), detail, montrer: Some(premier), seul: n == 1, ..Default::default() });
    }

    pub fn progression(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        if let Some(t) = &mut self.travail {
            let temps = ui.input(|i| i.time);
            ui.vertical_centered(|ui| {
                anneau(ui, t.frac, temps);
                ui.label(gras(&t.message, 15.0, TXT));
                ui.label(dessin::t(format!("{}, {} s", t.phase, t.debut.elapsed().as_secs()), 12.0, MUTED));
                ui.add_space(6.0);
                jauge(ui, t.frac);
                ui.add_space(6.0);
                ui.add_enabled_ui(!t.annulation, |ui| {
                    if bouton(ui, if t.annulation { "Annulation..." } else { "Annuler" }, Bouton::Normal, true, false).clicked() {
                        t.annulation = true;
                        t.message = "Annulation en cours...".into();
                        moteur::annuler();
                    }
                });
            });
            ui.ctx().request_repaint_after(Duration::from_millis(50));
            return;
        }
        let Some(b) = self.bilan.clone() else { return };
        ui.label(gras(&b.titre, 15.0, if b.echec { ROUGE } else { TXT }));
        ui.label(dessin::t(&b.detail, 12.0, MUTED));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(p) = &b.montrer {
                if bouton(ui, "Ouvrir le dossier", Bouton::Normal, true, false).clicked() {
                    moteur::montrer_dans_explorateur(p);
                }
            }
            if let Some(z) = &b.voir_zip {
                if bouton(ui, "Voir le contenu", Bouton::Normal, true, false).clicked() {
                    self.ouvrir_archive(z.clone());
                }
            }
            if b.recommencer && bouton(ui, "Recommencer", Bouton::Normal, true, false).clicked() {
                self.bilan = None;
            }
        });
    }

    fn barre_haut(&mut self, root: &mut egui::Ui) {
        let cadre = egui::Frame::new().fill(NUIT).inner_margin(egui::Margin::symmetric(22, 0));
        egui::Panel::top("haut").exact_size(60.0).show_separator_line(false).frame(cadre).show(root, |ui| {
            sombre(ui);
            let (mut accueil, mut ouvrir, mut fermer) = (false, false, false);
            ui.horizontal_centered(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let n = self.depot.len();
                    if n > 0 {
                        fermer = bouton(ui, if n > 1 { "Fermer les fichiers" } else { "Fermer le fichier" }, Bouton::Sombre, true, false).clicked();
                    }
                    ouvrir = bouton(ui, if n > 0 { "Ajouter" } else { "Ouvrir" }, Bouton::Sombre, true, false).clicked();
                    if !self.resultats.is_empty() && self.travail.is_none() && !matches!(self.outil, Outil::Pdf(_)) && bouton(ui, "Exporter", Bouton::Sombre, true, false).on_hover_text("Copier le résultat ailleurs").clicked() {
                        self.exporter();
                    }
                    if let Some((message, _)) = &self.toast {
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(dessin::t(message, 13.5, CRAIE)).truncate());
                        ui.add_space(6.0);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let mot = ui.add(egui::Button::new(gras("Workbench", 17.0, CRAIE)).frame(false)).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if mot.has_focus() {
                            ui.painter().rect_stroke(mot.rect.expand(4.0), 6, Stroke::new(2.0, CRAIE), egui::StrokeKind::Outside);
                        }
                        accueil = mot.on_hover_text("Revenir au début").clicked();
                        if let Some(d) = self.depot.first() {
                            ui.add_space(14.0);
                            let quoi = if n > 1 { format!("{} et {} autre{}", nom(&d.chemin), n - 1, pluriel(n - 1)) } else { nom(&d.chemin) };
                            let mut mise = egui::text::LayoutJob::default();
                            mise.append(&quoi, 0.0, egui::TextFormat::simple(police_gras(14.5), CRAIE));
                            mise.append(&format!(", {}", self.resume_fichiers()), 0.0, egui::TextFormat::simple(egui::FontId::proportional(14.5), CRAIE2));
                            ui.add(egui::Label::new(mise).truncate());
                        }
                    });
                });
            });
            if ouvrir {
                let outil = self.outil;
                self.choisir_pour(outil);
            }
            if fermer && self.fermer_fichiers() {
                self.aller(Outil::Accueil);
            }
            if accueil {
                self.accueil();
            }
        });
    }

    fn p_accueil(&mut self, ui: &mut egui::Ui) {
        if self.depot.is_empty() {
            let w = ((ui.available_width() - 520.0) / 2.0).max(0.0);
            let choisir = ui.horizontal_top(|ui| {
                ui.add_space(w);
                ui.vertical(|ui| zone_depot(ui, "Posez un fichier\nsur la table", "PDF, image, vidéo, son, document Word ou Excel, dossier. Seuls les outils utiles à ce fichier s'afficheront à droite.", "Choisir un fichier")).inner
            })
            .inner;
            if choisir {
                self.choisir_pour(Outil::Accueil);
            }
            return;
        }
        ui.label(dessin::t("Choisissez un outil à droite.", 15.0, MUTED));
        ui.add_space(10.0);
        let seul = self.depot.len() == 1;
        let boite = if seul { vec2(ui.available_width().min(760.0), (ui.available_height() - 70.0).max(240.0)) } else { vec2(212.0, 212.0) };
        let lot: Vec<(PathBuf, &str, bool, &str)> = self.depot.iter().map(|d| (d.chemin.clone(), d.icone(), matches!(d.genre, Some(Genre::Image | Genre::Video)), d.nature())).collect();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(26.0, 18.0);
            for (chemin, dessin_, visible, nature) in lot {
                let tex = if visible { self.apercu(&chemin, if seul { 1200 } else { 500 }, None) } else { None };
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let place = match &tex {
                        Some(t) => caler(t.resolution_vec2(), boite),
                        None => vec2(212.0, 212.0),
                    };
                    let (rect, _) = ui.allocate_exact_size(if seul { place } else { boite }, Sense::hover());
                    let r = Rect::from_center_size(rect.center(), place);
                    match &tex {
                        Some(t) => image_sur_damier(ui, &self.damier, t, r),
                        None => {
                            ui.painter().rect(r, 10, CARD, Stroke::new(1.0, SOFT_LINE), egui::StrokeKind::Inside);
                            picto(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(56.0)), dessin_, MUTED);
                        }
                    }
                    ui.set_max_width(if seul { 760.0 } else { 212.0 });
                    ui.add(egui::Label::new(gras(nom(&chemin), 14.0, TXT)).truncate());
                    ui.label(dessin::t(chemin.metadata().ok().filter(|m| m.is_file()).map_or(nature.to_string(), |m| format!("{nature}, {}", poids(m.len()))), 13.0, MUTED));
                });
            }
        });
    }

    fn exporter(&mut self) {
        let Some(premier) = self.resultats.first().cloned() else { return };
        if self.resultats.len() == 1 {
            let Some(cible) = rfd::FileDialog::new().set_file_name(nom(&premier)).save_file() else { return };
            match std::fs::copy(&premier, &cible) {
                Ok(_) => self.toast = Some(("Exporté".into(), f64::MAX)),
                Err(e) => self.toast(format!("Export impossible : {e}")),
            }
            return;
        }
        let Some(dossier) = rfd::FileDialog::new().set_title("Où exporter les fichiers ?").pick_folder() else { return };
        let deja: Vec<String> = self.resultats.iter().map(|p| nom(p)).filter(|n| dossier.join(n).exists()).collect();
        if !deja.is_empty() {
            let question = format!("{} fichier(s) du même nom existent déjà dans ce dossier ({}).\nLes remplacer ?", deja.len(), deja.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
            let reponse = rfd::MessageDialog::new().set_title("Fichiers déjà présents").set_description(question).set_buttons(rfd::MessageButtons::YesNo).show();
            if reponse != rfd::MessageDialogResult::Yes {
                return;
            }
        }
        for p in &self.resultats {
            if let Err(e) = std::fs::copy(p, dossier.join(nom(p))) {
                return self.toast(format!("Export impossible : {e}"));
            }
        }
        self.toast = Some((format!("{} exportés", self.resultats.len()), f64::MAX));
    }

    fn comparateur(&self, ui: &mut egui::Ui, avant: &TextureHandle, apres: &TextureHandle, x: &mut f32, etiquettes: (&str, &str)) {
        let taille = caler(apres.resolution_vec2(), vec2(560.0, 340.0));
        let (rect, r) = ui.allocate_exact_size(taille, Sense::click_and_drag());
        if let Some(p) = r.interact_pointer_pos() {
            *x = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        }
        image_sur_damier(ui, &self.damier, apres, rect);
        let coupe = rect.left() + rect.width() * *x;
        let gauche = Rect::from_min_max(rect.min, egui::pos2(coupe, rect.bottom()));
        let peintre = ui.painter().with_clip_rect(gauche);
        let plein = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        peintre.image(self.damier.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(rect.width() / 22.0, rect.height() / 22.0)), BLANC);
        peintre.image(avant.id(), rect, plein, BLANC);
        let p = ui.painter();
        p.line_segment([egui::pos2(coupe, rect.top()), egui::pos2(coupe, rect.bottom())], Stroke::new(3.0, BLANC));
        let centre = egui::pos2(coupe, rect.center().y);
        p.circle(centre, 15.0, BLANC, Stroke::new(1.0, LINE));
        p.text(centre, Align2::CENTER_CENTER, "‹›", police_gras(15.0), ACCENT);
        etiquette(ui, rect.left_top() + vec2(10.0, 10.0), Align2::LEFT_TOP, etiquettes.0, TXT2);
        etiquette(ui, rect.right_top() + vec2(-10.0, 10.0), Align2::RIGHT_TOP, etiquettes.1, TXT2);
        r.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    }

    fn fenetre_resultat(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.fenetre.take() else { return };
        let produit = f.produits[0].clone();
        let visible = |p: &Path| matches!(convert::genre(p), Some(Genre::Image | Genre::Video));
        let apres = if visible(&produit) { self.apercu(&produit, 900, None) } else { None };
        let avant = f.source.clone().filter(|s| visible(s) && apres.is_some()).and_then(|s| self.apercu(&s, 900, None));
        let mut fermer = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let cadre = egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).inner_margin(20.0).shadow(egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(70) });
        egui::Window::new("resultat").title_bar(false).resizable(false).collapsible(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(cadre).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.label(titre("C'est prêt !", 21.0));
            let n = f.produits.len();
            let quoi = if n == 1 { nom(&produit) } else { format!("{n} fichiers, à commencer par « {} »", nom(&produit)) };
            ui.label(dessin::t(format!("{quoi}, {}", poids(f.total)), 14.5, TXT2));
            ui.label(dessin::t(format!("enregistré dans « {} »", produit.parent().unwrap_or(&produit).display()), 13.0, MUTED));
            if let (Some(l0), Some(h0), Some(l1), Some(h1)) = (f.i0.l, f.i0.h, f.i1.l, f.i1.h) {
                if (l0, h0) != (l1, h1) {
                    ui.label(dessin::t(format!("Votre image est passée de {l0} × {h0} à {l1} × {h1} pixels."), 13.0, MUTED));
                }
            }
            ui.add_space(8.0);
            let px = |i: &Info| i.l.map(|l| format!(", {l} px")).unwrap_or_default();
            match (&avant, &apres) {
                (Some(a), Some(b)) => self.comparateur(ui, a, b, &mut f.x, (&format!("avant{}", px(&f.i0)), &format!("après{}", px(&f.i1)))),
                (None, Some(b)) => {
                    let (rect, _) = ui.allocate_exact_size(caler(b.resolution_vec2(), vec2(560.0, 340.0)), Sense::hover());
                    image_sur_damier(ui, &self.damier, b, rect);
                }
                _ => {}
            }
            ui.add_space(10.0);
            let dims = match (f.i1.l, f.i1.h) {
                (Some(l), Some(h)) => format!("{l} × {h}"),
                _ => "—".into(),
            };
            let fiche = [("Format", moteur::ext(&produit).to_uppercase()), ("Dimensions", dims), ("Poids", poids(produit.metadata().map_or(0, |m| m.len())))];
            ui.columns(3, |colonnes| {
                for (col, (etiq, valeur)) in colonnes.iter_mut().zip(&fiche) {
                    egui::Frame::new().fill(SOFT).stroke(Stroke::new(1.0, SOFT_LINE)).inner_margin(egui::Margin::symmetric(10, 8)).show(col, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(dessin::t(*etiq, 11.5, MUTED));
                        ui.label(gras(valeur, 14.5, TXT));
                    });
                }
            });
            ui.add_space(8.0);
            egui::Frame::new().fill(VERT_PALE).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(dessin::t("L'original reste intact dans votre dossier.", 12.5, VERT));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if bouton(ui, "Ouvrir le dossier", Bouton::Primaire, false, false).clicked() {
                    moteur::montrer_dans_explorateur(&produit);
                }
                fermer |= bouton(ui, "Fermer", Bouton::Normal, false, false).clicked();
            });
        });
        if !fermer {
            self.fenetre = Some(f);
        }
    }
}

fn fichiers_de(produits: &[Produit]) -> Vec<PathBuf> {
    produits
        .iter()
        .flat_map(|p| match p {
            Produit::Fichier(f) => vec![f.clone()],
            Produit::Lot(v) => v.clone(),
            _ => vec![],
        })
        .collect()
}

fn confirmer_perte() -> bool {
    let reponse = rfd::MessageDialog::new().set_title("Modifications non enregistrées").set_description("Les changements faits sur ce PDF ne sont pas enregistrés.\nFermer quand même ?").set_buttons(rfd::MessageButtons::YesNo).show();
    reponse == rfd::MessageDialogResult::Yes
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.recevoir();
        let (deposes, survol, temps) = ctx.input(|i| (i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>(), !i.raw.hovered_files.is_empty(), i.time));
        if !deposes.is_empty() {
            self.fenetre = None;
            self.deposer(deposes);
        }
        if ctx.input(|i| i.events.contains(&egui::Event::WindowFocused(true))) {
            self.onlyoffice = bureau::onlyoffice();
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitter && self.atelier.a_perdre() {
            self.quitter = confirmer_perte();
            if !self.quitter {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        if self.toast.as_ref().is_some_and(|(_, fin)| temps > *fin) {
            self.toast = None;
        } else if self.toast.as_ref().is_some_and(|(_, fin)| *fin < f64::MAX) {
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        self.barre_haut(root);
        let large = if root.available_width() < 1200.0 { 300.0 } else { 356.0 };
        let nuit = egui::Frame::new().fill(NUIT);
        egui::Panel::right("outils").exact_size(large).resizable(false).show_separator_line(false).frame(nuit.inner_margin(egui::Margin { left: 18, right: 14, top: 6, bottom: 12 })).show(root, |ui| {
            ui.add_enabled_ui(self.fenetre.is_none(), |ui| {
                egui::Panel::bottom("onlyoffice").show_separator_line(false).frame(nuit.inner_margin(egui::Margin { left: 8, right: 0, top: 10, bottom: 0 })).show(ui, |ui| self.pied_onlyoffice(ui));
                egui::CentralPanel::default().frame(nuit).show(ui, |ui| self.colonne_outils(ui));
            });
        });
        egui::CentralPanel::default().frame(nuit).show(root, |ui| {
            let zone = ui.max_rect();
            ui.painter().rect_filled(zone, egui::CornerRadius { ne: 14, ..Default::default() }, BG);
            if let Outil::Pdf(p) = self.outil {
                self.p_pdf(ui, p);
            } else {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Frame::new().inner_margin(egui::Margin { left: 44, right: 30, top: 26, bottom: 24 }).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add_enabled_ui(self.fenetre.is_none(), |ui| if self.outil == Outil::Accueil { self.p_accueil(ui) } else { self.panneau(ui) });
                    });
                });
            }
            coin_de_table(ui.painter(), zone.right_top());
            if survol {
                let p = ui.painter();
                p.rect_filled(zone, egui::CornerRadius { ne: 14, ..Default::default() }, ACCENT_PALE.gamma_multiply(0.9));
                pointilles(ui, zone.shrink(8.0), Stroke::new(2.0, ACCENT), 9.0, 6.0);
                p.text(zone.center(), Align2::CENTER_CENTER, "Posez ici", police_gras(24.0), ACCENT_DARK);
            }
        });
        self.fenetre_resultat(&ctx);
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if self.travail.is_some() {
            moteur::annuler();
            std::thread::sleep(Duration::from_millis(250));
        }
        for d in &self.extractions {
            if d.starts_with(zip_temp()) && d != &zip_temp() {
                let _ = std::fs::remove_dir_all(d);
            }
        }
        let _ = std::fs::remove_dir(zip_temp());
    }
}

fn smoke() {
    let journal = std::env::temp_dir().join("workbench_smoke.txt");
    let d = std::env::temp_dir().join(format!("workbench_smoke_{}", std::process::id()));
    let essai = || -> Res<Vec<String>> {
        let mut l = Vec::new();
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let ici = std::env::current_exe().map_err(|e| e.to_string())?;
        if !convert::ffmpeg().starts_with(ici.parent().unwrap()) {
            return Err(format!("ffmpeg embarqué absent : {} serait utilisé", convert::ffmpeg().display()).into());
        }
        l.push(format!("ffmpeg embarqué : {}", convert::ffmpeg().display()));
        let rien = |_: f32| {};
        let src = d.join("test.png");
        outils::qr("https://example.org").map_err(Erreur::Msg)?.image(300, [0, 0, 0], [255, 255, 255]).save(&src).map_err(|e| e.to_string())?;
        l.push("qr code : ok".into());
        let grand = convert::redimensionner(&src, &d.join("grand.png"), Genre::Image, 401, 401, None, &rien)?;
        if convert::sonder(&grand, Genre::Image).l != Some(401) {
            return Err("redimensionnement : mauvaise taille".into());
        }
        l.push("redimensionnement : ok".into());
        let jpg = convert::convertir(&src, &d.join("test.jpg"), Genre::Image, &Info::default(), Qualite::Normale, &rien)?;
        l.push(format!("conversion : ok ({})", poids(jpg.metadata().map_or(0, |m| m.len()))));
        let t = Instant::now();
        fond::precharger(&rien)?;
        l.push(format!("modèle chargé : {:.1} s", t.elapsed().as_secs_f32()));
        let t = Instant::now();
        fond::detourer(&jpg, &d.join("sans fond.png"), fond::Fond::Transparent, 0, &rien)?;
        l.push(format!("détourage : {:.1} s", t.elapsed().as_secs_f32()));
        let z = archives::compresser(&[src.clone(), jpg.clone()], &d.join("lot.zip"), &rien)?;
        let r = archives::extraire_medias(&z, &d.join("extrait"), &rien)?;
        if r.extraits.len() != 2 {
            return Err(format!("archives : {} extrait(s) au lieu de 2", r.extraits.len()).into());
        }
        l.push("archives : ok".into());
        let r = securite::analyser(&d.join("extrait"), securite::trouver_mpcmdrun().as_deref(), &rien)?;
        l.push(format!("sécurité : {} fichier(s), defender = {:?} {}", r.nb_fichiers, r.defender, r.detail).trim().to_string());
        let e = outils::empreintes(&src, &rien)?;
        l.push(format!("empreintes : ok ({}…)", &e.sha256[..12]));
        if !pdfium::dossier().starts_with(ici.parent().unwrap()) {
            return Err("moteur PDF embarqué absent".into());
        }
        let (un, deux, clos) = (d.join("un.pdf"), d.join("deux.pdf"), d.join("clos.pdf"));
        pdf::images_en_pdf(&[src.clone(), jpg.clone()], true, &un, &rien)?;
        pdf::fusionner(&[un.clone(), un.clone()], true, &deux, &rien)?;
        pdf::proteger(&deux, &pdf::Protection { mdp: "essai".into(), imprimer: true, copier: true, modifier: true }, &clos)?;
        let pages = pdfium::Doc::ouvrir(&clos, "essai")?.tailles.len();
        if pages != 4 || pdfium::Doc::ouvrir(&clos, "").is_ok() {
            return Err(format!("PDF : {pages} page(s) au lieu de 4, ou protection sans effet").into());
        }
        l.push("PDF : ok (création, fusion, mot de passe, lecture)".into());
        Ok(l)
    };
    let texte = match essai() {
        Ok(mut l) => {
            l.push("SMOKE OK".into());
            l.join("\n")
        }
        Err(e) => format!("ÉCHEC : {e}"),
    };
    let _ = std::fs::remove_dir_all(&d);
    let _ = std::fs::write(journal, texte);
}

fn main() -> eframe::Result {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.iter().any(|a| a == "--smoke") {
        smoke();
        return Ok(());
    }
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1360.0, 860.0]).with_min_inner_size([1100.0, 680.0]).with_title("Workbench").with_drag_and_drop(true);
    if let Ok(img) = image::load_from_memory(include_bytes!("../assets/icon256.png")) {
        let rgba = img.to_rgba8();
        viewport = viewport.with_icon(egui::IconData { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() });
    }
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    eframe::run_native("Workbench", options, Box::new(|cc| Ok(Box::new(App::new(cc, arguments)))))
}

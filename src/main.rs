#![windows_subsystem = "windows"]
mod archives;
mod convert;
mod dessin;
mod fond;
mod moteur;
mod outils;
mod panneaux;
mod securite;

use convert::{Genre, Info, Qualite};
use dessin::*;
use eframe::egui::{self, vec2, Align, Align2, Color32, Layout, Rect, Sense, Stroke, TextureHandle, Vec2};
use moteur::{nom, pluriel, poids, tige, Erreur, Res};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outil {
    Accueil,
    Convertir,
    Fond,
    Taille,
    Couper,
    Archives,
    Securite,
    Qr,
    Mdp,
    Empreintes,
}

pub struct DefOutil {
    pub cle: Outil,
    pub titre: &'static str,
    pub sous: &'static str,
    pub teinte: Color32,
    pub encre: Color32,
    pub glyphe: &'static str,
    pub refus: &'static str,
}

const fn def(cle: Outil, titre: &'static str, sous: &'static str, teinte: Color32, encre: Color32, glyphe: &'static str, refus: &'static str) -> DefOutil {
    DefOutil { cle, titre, sous, teinte, encre, glyphe, refus }
}
const fn rvb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub const OUTILS: [DefOutil; 9] = [
    def(Outil::Convertir, "Convertir", "Changer le format", rvb(0x2D, 0x6C, 0xDF), BLANC, "⇄", "Images, vidéos ou sons"),
    def(Outil::Fond, "Enlever le fond", "Garder le sujet seul", rvb(0xD9, 0x48, 0x22), BLANC, "✂", "Images seulement"),
    def(Outil::Taille, "Redimensionner", "Agrandir ou réduire", rvb(0x16, 0x86, 0x58), BLANC, "⤡", "Images ou vidéos"),
    def(Outil::Couper, "Couper", "Garder un passage d'une vidéo ou d'un son", rvb(0x85, 0x3F, 0xC9), BLANC, "◫", "Vidéos ou sons"),
    def(Outil::Archives, "Archives", "Extraire ou créer un zip", rvb(0xB7, 0x79, 0x0A), BLANC, "▤", ""),
    def(Outil::Securite, "Sécurité", "Vérifier un dossier", rvb(0xC8, 0x2A, 0x4E), BLANC, "⛨", "Dossier seulement"),
    def(Outil::Qr, "QR code", "Un lien, un texte ou un Wi-Fi à scanner", rvb(0x0B, 0x84, 0x91), BLANC, "▦", "N'utilise pas de fichier"),
    def(Outil::Mdp, "Mots de passe", "En tirer un solide au hasard", rvb(0x4B, 0x51, 0x60), BLANC, "✱", "N'utilise pas de fichier"),
    def(Outil::Empreintes, "Empreintes", "Vérifier qu'un fichier est le bon", rvb(0x7A, 0x5C, 0x3E), BLANC, "#", "Fichier seulement"),
];

pub struct Depose {
    pub chemin: PathBuf,
    dossier: bool,
    fichier: bool,
    zip: bool,
    genre: Option<Genre>,
}
impl Depose {
    fn nouveau(chemin: PathBuf) -> Self {
        let (dossier, fichier) = (chemin.is_dir(), chemin.is_file());
        Depose { dossier, fichier, zip: fichier && moteur::ext(&chemin) == "zip", genre: if fichier { convert::genre(&chemin) } else { None }, chemin }
    }
}
pub fn accepte(o: Outil, d: &Depose) -> bool {
    match o {
        Outil::Convertir => d.zip || d.genre.is_some(),
        Outil::Fond => d.genre == Some(Genre::Image),
        Outil::Taille => matches!(d.genre, Some(Genre::Image | Genre::Video)),
        Outil::Couper => matches!(d.genre, Some(Genre::Video | Genre::Son)) && moteur::ext(&d.chemin) != "gif",
        Outil::Archives => d.dossier || d.fichier,
        Outil::Securite => d.dossier,
        Outil::Empreintes => d.fichier,
        Outil::Qr | Outil::Mdp | Outil::Accueil => false,
    }
}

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
}
pub type Tache = (String, Box<dyn FnOnce(&dyn Fn(f32)) -> Res<Produit> + Send>);

struct ZipPret {
    zip: PathBuf,
    dest: PathBuf,
    rapport: Result<archives::Rapport, String>,
    vers: Outil,
}
enum Msg {
    Info(PathBuf, Info),
    Apercu(Cle, Option<egui::ColorImage>),
    Zip(ZipPret),
    Avance(f32, String),
    Fini(Vec<Produit>),
    Erreur(String, String),
    Annule(Vec<Produit>),
    Modele(Result<(), String>),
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
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Cle {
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
    logo: TextureHandle,
    pub damier: TextureHandle,
    pub modele: Modele,
    pub qualite: Qualite,
    pub e: panneaux::Etats,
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
        let logo = image::load_from_memory(include_bytes!("../assets/icon256.png")).expect("logo intégré illisible").to_rgba8();
        let logo = ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([logo.width() as usize, logo.height() as usize], logo.as_raw()), egui::TextureOptions::LINEAR);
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
            logo,
            modele: Modele::Inconnu,
            qualite: Qualite::Normale,
            e: panneaux::Etats::default(),
        };
        let mut vers = None;
        let mut chemins = Vec::new();
        let mut it = arguments.into_iter();
        while let Some(a) = it.next() {
            if a == "--outil" {
                vers = it.next().and_then(|n| OUTILS.iter().find(|o| format!("{:?}", o.cle).to_lowercase() == n.to_lowercase()).map(|o| o.cle));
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

    fn deposer(&mut self, chemins: Vec<PathBuf>) {
        match self.outil {
            Outil::Accueil => self.deposer_accueil(chemins),
            Outil::Securite => match chemins.iter().find(|p| p.is_dir()) {
                Some(d) => self.choisir_dossier_scan(d.clone()),
                None => self.toast("Glissez un dossier : l'analyse porte sur un dossier entier."),
            },
            Outil::Archives => self.recevoir_archives(chemins),
            Outil::Empreintes => match chemins.iter().find(|p| p.is_file()) {
                Some(f) => self.choisir_empreinte(f.clone()),
                None => self.toast("Glissez un fichier : une empreinte se calcule sur un fichier."),
            },
            Outil::Qr | Outil::Mdp => self.toast("Cet outil n'utilise pas de fichier."),
            _ => self.ajouter(chemins, None),
        }
    }

    pub fn deposer_accueil(&mut self, chemins: Vec<PathBuf>) {
        if self.occupe() {
            return;
        }
        let depot: Vec<Depose> = chemins.into_iter().map(Depose::nouveau).collect();
        if !depot.iter().any(|d| OUTILS.iter().any(|o| accepte(o.cle, d))) {
            self.toast("Aucun outil ne s'applique à ce que vous avez déposé.");
            return;
        }
        self.depot = depot;
        self.aller(Outil::Accueil);
    }

    pub fn choisir_medias(&mut self) -> Vec<PathBuf> {
        let medias: Vec<&str> = convert::IMAGES.iter().chain(&convert::IMAGES_LUES).chain(&convert::VIDEOS).chain(&convert::SONS).copied().chain(["zip"]).collect();
        rfd::FileDialog::new().set_title("Choisir des images, des vidéos, des sons ou un zip").add_filter("Médias et archives zip", &medias).add_filter("Tous les fichiers", &["*"]).pick_files().unwrap_or_default()
    }

    pub fn ouvrir_outil(&mut self, cle: Outil) {
        let lot: Vec<PathBuf> = self.depot.iter().filter(|d| accepte(cle, d)).map(|d| d.chemin.clone()).collect();
        if !self.depot.is_empty() && lot.is_empty() {
            let raison = OUTILS.iter().find(|o| o.cle == cle).map_or("", |o| o.refus);
            self.toast(format!("{raison} : déposez autre chose ou effacez le dépôt."));
            return;
        }
        if self.occupe() {
            return;
        }
        self.depot.clear();
        match (lot.first().cloned(), cle) {
            (None, _) => self.aller(cle),
            (Some(d), Outil::Securite) => self.choisir_dossier_scan(d),
            (Some(_), Outil::Archives) => self.recevoir_archives(lot),
            (Some(f), Outil::Empreintes) => {
                self.aller(cle);
                self.choisir_empreinte(f);
            }
            _ => self.ajouter(lot, Some(cle)),
        }
    }

    pub fn ajouter(&mut self, chemins: Vec<PathBuf>, vers: Option<Outil>) {
        if self.occupe() || chemins.is_empty() {
            return;
        }
        let vers = vers.unwrap_or(if self.outil == Outil::Accueil { Outil::Convertir } else { self.outil });
        let (zips, reste): (Vec<PathBuf>, Vec<PathBuf>) = chemins.into_iter().partition(|p| moteur::ext(p) == "zip" && p.is_file());
        for z in &zips {
            self.ouvrir_zip_medias(z.clone(), vers);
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
        }
    }
    pub fn vider(&mut self) {
        if !self.occupe() {
            self.fichiers.clear();
            self.resultats.clear();
            self.bilan = None;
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
                Produit::Fichier(_) | Produit::Rien => {}
            }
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
        let cadre = egui::Frame::new().fill(CARD).inner_margin(egui::Margin::symmetric(22, 14));
        egui::Panel::top("haut").frame(cadre).show(root, |ui| {
            ui.horizontal(|ui| {
                let logo = ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(34.0)).sense(Sense::click()));
                let mot = ui.add(egui::Label::new(titre("Workbench", 20.0)).sense(Sense::click()));
                let mut accueil = logo.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() | mot.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                if self.outil != Outil::Accueil {
                    ui.add_space(10.0);
                    accueil |= bouton(ui, "Tous les outils", Bouton::Normal, true, false).clicked();
                }
                if accueil {
                    self.aller(Outil::Accueil);
                }
                ui.add_space(14.0);
                egui::Frame::new().fill(SOFT).stroke(Stroke::new(1.0, SOFT_LINE)).corner_radius(8).inner_margin(egui::Margin::symmetric(9, 5)).show(ui, |ui| {
                    let premier = self.fichiers.first();
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                    ui.painter().rect_filled(rect, 5, premier.map_or(ACCENT_PALE, |f| panneaux::teinte(f.genre)));
                    match premier {
                        None => {
                            ui.label(dessin::t("Aucun fichier", 14.0, TXT));
                        }
                        Some(f) => {
                            let suite = if self.fichiers.len() > 1 { format!("  +{}", self.fichiers.len() - 1) } else { String::new() };
                            let n: String = nom(&f.chemin).chars().take(38).collect();
                            ui.label(dessin::t(format!("{n}{suite}"), 14.0, TXT));
                            let dim = match &f.info {
                                Some(Info { l: Some(l), h: Some(h), .. }) => format!("{l} × {h}"),
                                Some(Info { duree: Some(d), .. }) => moteur::minutage(*d),
                                _ => poids(f.taille),
                            };
                            ui.label(mono(dim, 11.5, MUTED));
                        }
                    }
                    ui.add_space(4.0);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(!self.resultats.is_empty() && self.travail.is_none(), |ui| {
                        if bouton(ui, "Exporter", Bouton::Primaire, true, false).on_hover_text("Copier le résultat ailleurs").clicked() {
                            self.exporter();
                        }
                    });
                    if let Some((message, _)) = &self.toast {
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(dessin::t(message, 13.0, MUTED)).truncate());
                    }
                });
            });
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
        let taille = caler(apres.size_vec2(), vec2(560.0, 340.0));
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
                    let (rect, _) = ui.allocate_exact_size(caler(b.size_vec2(), vec2(560.0, 340.0)), Sense::hover());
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
    produits.iter().filter_map(|p| if let Produit::Fichier(f) = p { Some(f.clone()) } else { None }).collect()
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
        if self.toast.as_ref().is_some_and(|(_, fin)| temps > *fin) {
            self.toast = None;
        } else if self.toast.as_ref().is_some_and(|(_, fin)| *fin < f64::MAX) {
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        self.barre_haut(root);
        let marge = egui::Frame::new().fill(BG).inner_margin(egui::Margin { left: 20, right: 20, top: 16, bottom: 16 });
        egui::CentralPanel::default().frame(marge).show(root, |ui| {
            let zone = ui.max_rect();
            egui::Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Frame::new().inner_margin(egui::Margin { left: 30, right: 30, top: 26, bottom: 24 }).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add_enabled_ui(self.fenetre.is_none(), |ui| self.panneau(ui));
                    });
                });
            });
            if survol {
                let p = ui.painter();
                p.rect_filled(zone, 0, ACCENT_PALE.gamma_multiply(0.85));
                pointilles(ui, zone.shrink(8.0), Stroke::new(2.0, ACCENT), 9.0, 6.0);
                p.text(zone.center(), Align2::CENTER_CENTER, "Déposez ici", police_gras(24.0), ACCENT_DARK);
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
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1280.0, 820.0]).with_min_inner_size([1000.0, 640.0]).with_title("Workbench").with_drag_and_drop(true);
    if let Ok(img) = image::load_from_memory(include_bytes!("../assets/icon256.png")) {
        let rgba = img.to_rgba8();
        viewport = viewport.with_icon(egui::IconData { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() });
    }
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    eframe::run_native("Workbench", options, Box::new(|cc| Ok(Box::new(App::new(cc, arguments)))))
}

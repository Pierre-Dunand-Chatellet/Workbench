//! Archives zip : lister, extraire, n'extraire que les médias, créer un zip.
//!
//! Un zip vient souvent d'ailleurs (mail, téléchargement) : on ne lui fait pas confiance.
//!   - chemin absolu, lecteur (« C: »), « .. », nom réservé Windows (CON, NUL...) : refusé ;
//!     et le dossier final, une fois résolu, doit rester dans le dossier de destination ;
//!   - plafond sur la taille décompressée totale et sur le nombre d'éléments (bombe zip) ;
//!   - membres chiffrés ignorés et signalés (on ne demande pas de mot de passe) ;
//!   - jamais d'écrasement : un fichier déjà présent reçoit un numéro.
use crate::convert;
use crate::moteur::{self, libre, nom, pluriel, stop, Erreur, Res};
use chrono::{Datelike, TimeZone, Timelike};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

/// 4 Go décompressés au plus, sur l'ensemble de l'extraction.
pub const MAX_TOTAL: u64 = 4 * 1024 * 1024 * 1024;
/// Éléments au plus dans l'archive.
pub const MAX_ENTREES: usize = 10_000;
const BLOC: usize = 1 << 20;

/// (année, mois, jour, heure, minute, seconde), en heure locale comme le veut le format zip.
pub type Date = (u16, u8, u8, u8, u8, u8);

#[derive(Clone, Debug)]
pub struct Entree {
    pub nom: String,
    pub taille: u64,
    pub date: Option<Date>,
    pub dossier: bool,
    pub chiffre: bool,
    pub refus: Option<String>,
}

/// Ce qu'une extraction a fait. Rien n'est passé sous silence.
#[derive(Clone, Debug, Default)]
pub struct Rapport {
    pub dest: PathBuf,
    pub extraits: Vec<PathBuf>,
    /// noms ignorés (mot de passe)
    pub chiffres: Vec<String>,
    /// (nom, raison) : chemins piégés
    pub refuses: Vec<(String, String)>,
    /// noms illisibles (CRC, flux cassé, méthode de compression non gérée)
    pub endommages: Vec<String>,
}

impl Rapport {
    pub fn resume(&self) -> String {
        let n = self.extraits.len();
        let mut m = vec![format!("{n} fichier{0} extrait{0}", pluriel(n))];
        if !self.chiffres.is_empty() {
            m.push(format!("{} chiffré(s) ignoré(s)", self.chiffres.len()));
        }
        if !self.refuses.is_empty() {
            m.push(format!("{} chemin(s) dangereux refusé(s)", self.refuses.len()));
        }
        if !self.endommages.is_empty() {
            m.push(format!("{} endommagé(s)", self.endommages.len()));
        }
        m.join(" · ")
    }
}

fn ouvrir(chemin: &Path) -> Res<zip::ZipArchive<File>> {
    let f = File::open(chemin).map_err(|_| format!("« {} » est introuvable.", nom(chemin)))?;
    zip::ZipArchive::new(f).map_err(|e| format!("« {} » n'est pas une archive zip valide (fichier corrompu ou incomplet) : {e}", nom(chemin)).into())
}

/// Pourquoi ce nom de membre ne doit pas être écrit sur le disque (None s'il est sain).
///
/// Ne suffit pas seul : extraire() vérifie EN PLUS que le dossier résolu reste dans la
/// destination (Windows retire les points et espaces finaux, « a/.. . » peut remonter).
pub fn raison_refus(nom: &str) -> Option<String> {
    const RESERVES: [&str; 4] = ["con", "prn", "aux", "nul"];
    let brut = nom.replace('\\', "/");
    if brut.trim_matches('/').is_empty() {
        return Some("nom vide".into());
    }
    if brut.starts_with('/') {
        return Some("chemin absolu".into());
    }
    let b = brut.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return Some("désigne un lecteur".into());
    }
    if brut.contains(':') {
        return Some("caractère « : » interdit (flux caché NTFS)".into());
    }
    for morceau in brut.trim_end_matches('/').split('/') {
        if morceau.is_empty() || morceau == "." {
            continue; // « a//b », « ./a » : inoffensifs
        }
        if morceau.trim_end_matches(['.', ' ']).is_empty() {
            return Some("remonte hors du dossier (« .. »)".into()); // « .. », et « ... » que Windows ramène à « .. »
        }
        let base = morceau.split('.').next().unwrap_or("").trim().to_lowercase();
        let numerote = |p: &str| base.strip_prefix(p).is_some_and(|r| r.len() == 1 && ("1"..="9").contains(&r));
        if RESERVES.contains(&base.as_str()) || numerote("com") || numerote("lpt") {
            return Some(format!("nom réservé par Windows (« {morceau} »)"));
        }
    }
    None
}

/// Lit l'en-tête de chaque membre sans rien décompresser (by_index_raw : un membre chiffré
/// se laisse décrire, il refuserait de s'ouvrir).
fn decrire(z: &mut zip::ZipArchive<File>) -> Vec<Entree> {
    (0..z.len())
        .filter_map(|i| {
            let f = z.by_index_raw(i).ok()?;
            let n = f.name().map(|c| c.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(f.name_raw()).into_owned());
            Some(Entree {
                refus: raison_refus(&n),
                taille: f.size(),
                date: f.last_modified().map(|d| (d.year(), d.month(), d.day(), d.hour(), d.minute(), d.second())),
                dossier: f.is_dir(),
                chiffre: f.encrypted(),
                nom: n,
            })
        })
        .collect()
}

fn trop(n: usize, verbe: &str) -> Res<()> {
    if n > MAX_ENTREES {
        return Err(format!("Cette archive contient {n} éléments : au-delà de {MAX_ENTREES}, on ne l'{verbe} pas (possible bombe zip).").into());
    }
    Ok(())
}

/// Contenu de l'archive.
pub fn lister(chemin: &Path) -> Res<Vec<Entree>> {
    let mut z = ouvrir(chemin)?;
    trop(z.len(), "ouvre")?;
    Ok(decrire(&mut z))
}

fn heure_systeme(d: Date) -> Option<std::time::SystemTime> {
    chrono::Local.with_ymd_and_hms(d.0 as i32, d.1 as u32, d.2 as u32, d.3 as u32, d.4 as u32, d.5 as u32).earliest().map(Into::into)
}

/// Extrait l'archive (ou seulement `membres`) dans `dest`. Un nom de dossier dans `membres`
/// (« photos/ ») emporte tout ce qu'il contient. Annulable.
pub fn extraire(chemin: &Path, dest: &Path, membres: Option<&[String]>, progress: &dyn Fn(f32)) -> Res<Rapport> {
    let mut rapport = Rapport { dest: dest.to_path_buf(), ..Default::default() };
    let mut z = ouvrir(chemin)?;
    trop(z.len(), "extrait")?;
    let mut a_ecrire = Vec::new();
    for (i, e) in decrire(&mut z).into_iter().enumerate() {
        if let Some(m) = membres {
            if !m.iter().any(|v| *v == e.nom || (v.ends_with('/') && e.nom.starts_with(v.as_str()))) {
                continue;
            }
        }
        if let Some(r) = &e.refus {
            rapport.refuses.push((e.nom, r.clone()));
        } else if e.chiffre {
            rapport.chiffres.push(e.nom);
        } else {
            a_ecrire.push((i, e));
        }
    }
    // la taille annoncée par l'en-tête peut mentir : on la vérifie ici, et on recompte les
    // octets réellement écrits pendant l'extraction
    let annonce: u64 = a_ecrire.iter().filter(|(_, e)| !e.dossier).map(|(_, e)| e.taille).sum();
    let go = |n: u64| n as f64 / (1u64 << 30) as f64;
    if annonce > MAX_TOTAL {
        return Err(format!("Une fois décompressée, cette archive ferait {:.1} Go (plafond : {:.0} Go). Extraction refusée.", go(annonce), go(MAX_TOTAL)).into());
    }
    fs::create_dir_all(dest).map_err(|e| format!("Dossier de destination impossible à créer : {e}"))?;
    let racine = dest.canonicalize().map_err(|e| format!("Dossier de destination illisible : {e}"))?;
    let dedans = |p: &Path| p.canonicalize().is_ok_and(|c| c.starts_with(&racine));
    let mut ecrit = 0u64;
    let mut tampon = vec![0u8; BLOC];
    for (i, e) in a_ecrire {
        stop()?;
        let rel: PathBuf = e.nom.replace('\\', "/").split('/').filter(|m| !m.is_empty() && *m != ".").collect();
        let cible = racine.join(&rel);
        let hors = |r: &mut Rapport| r.refuses.push((e.nom.clone(), "sort du dossier de destination".into()));
        let parent = if e.dossier { cible.as_path() } else { cible.parent().unwrap_or(&racine) };
        if fs::create_dir_all(parent).is_err() || !dedans(parent) {
            hors(&mut rapport);
            continue;
        }
        if e.dossier {
            continue;
        }
        let cible = libre(&cible);
        // CRC faux, flux cassé, archive tronquée, méthode inconnue : ce membre est perdu,
        // les autres peuvent encore sortir
        let Ok(mut source) = z.by_index(i) else {
            rapport.endommages.push(e.nom);
            continue;
        };
        let ecriture = |err: std::io::Error| Erreur::Msg(format!("Écriture impossible de « {} » : {err}", nom(&cible)));
        let mut sortie = File::create_new(&cible).map_err(ecriture)?; // create_new : jamais d'écrasement
        let resultat: Res<bool> = (|| loop {
            let n = match source.read(&mut tampon) {
                Ok(0) => return Ok(true),
                Ok(n) => n,
                Err(_) => return Ok(false),
            };
            ecrit += n as u64;
            if ecrit > MAX_TOTAL {
                return Err(format!("L'archive dépasse {:.0} Go une fois décompressée (taille annoncée mensongère). Extraction arrêtée.", go(MAX_TOTAL)).into());
            }
            stop()?;
            // disque plein, droits : ce n'est pas l'archive qui est en cause, on s'arrête
            sortie.write_all(&tampon[..n]).map_err(ecriture)?;
            if annonce > 0 {
                progress((ecrit as f64 / annonce as f64).min(1.0) as f32);
            }
        })();
        match resultat {
            Ok(true) => {
                if let Some(t) = e.date.and_then(heure_systeme) {
                    let _ = sortie.set_modified(t);
                }
                rapport.extraits.push(cible);
            }
            Ok(false) => {
                drop(sortie);
                let _ = fs::remove_file(&cible);
                rapport.endommages.push(e.nom);
            }
            Err(err) => {
                drop(sortie);
                let _ = fs::remove_file(&cible); // pas de fichier à moitié écrit
                return Err(err);
            }
        }
    }
    progress(1.0);
    Ok(rapport)
}

/// Extrait seulement les images, vidéos et sons de l'archive.
pub fn extraire_medias(chemin: &Path, dest: &Path, progress: &dyn Fn(f32)) -> Res<Rapport> {
    let medias: Vec<String> = lister(chemin)?.into_iter().filter(|e| !e.dossier && convert::est_media(&e.nom)).map(|e| e.nom).collect();
    extraire(chemin, dest, Some(&medias), progress)
}

/// « photo.jpg » déjà pris dans le zip -> « photo (1).jpg » (même règle que libre()).
fn nom_libre(n: &str, pris: &mut Vec<String>) -> String {
    let p = Path::new(n);
    let (t, e) = (moteur::tige(p), p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    let mut essai = n.to_string();
    let mut i = 1;
    while pris.contains(&essai) {
        essai = format!("{t} ({i}){e}");
        i += 1;
    }
    pris.push(essai.clone());
    essai
}

fn est_lien(p: &Path) -> bool {
    fs::symlink_metadata(p).map_or(true, |m| m.file_type().is_symlink())
}

/// Tout le contenu d'un dossier, dossiers vides compris, sans suivre liens ni jonctions.
fn parcourir(dossier: &Path, prefixe: &str, entrees: &mut Vec<(PathBuf, String)>) {
    let Ok(lu) = fs::read_dir(dossier) else { return };
    let mut enfants: Vec<PathBuf> = lu.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| !est_lien(p)).collect();
    enfants.sort();
    for p in enfants {
        let n = format!("{prefixe}/{}", nom(&p));
        if p.is_dir() {
            entrees.push((p.clone(), format!("{n}/")));
            parcourir(&p, &n, entrees);
        } else {
            entrees.push((p, n));
        }
    }
}

/// Crée un zip avec ces fichiers et dossiers (un dossier garde son nom et son contenu).
/// Jamais d'écrasement : `dest` déjà pris devient « nom (1).zip ». Annulable, sans laisser de
/// zip à moitié écrit. Rend le chemin créé.
pub fn compresser(chemins: &[PathBuf], dest: &Path, progress: &dyn Fn(f32)) -> Res<PathBuf> {
    let dest = libre(dest);
    let mut entrees = Vec::new(); // (chemin, nom dans le zip) ; dossier : nom finissant par /
    let mut pris = Vec::new();
    for c in chemins {
        let haut = nom_libre(&nom(c), &mut pris); // deux « photo.jpg » venus de dossiers différents
        if c.is_dir() {
            entrees.push((c.clone(), format!("{haut}/")));
            parcourir(c, &haut, &mut entrees);
        } else if c.is_file() {
            entrees.push((c.clone(), haut));
        }
    }
    entrees.retain(|(p, _)| p != &dest); // pas lui-même
    if entrees.is_empty() {
        return Err("Rien à archiver.".into());
    }
    let total: u64 = entrees.iter().filter(|(_, n)| !n.ends_with('/')).filter_map(|(p, _)| p.metadata().ok()).map(|m| m.len()).sum::<u64>().max(1);

    let ecrire = || -> Res<()> {
        // fichier verrouillé, droits, disque plein : message lisible
        let pb = |p: &Path| {
            let n = nom(p);
            move |e: std::io::Error| Erreur::Msg(format!("Archive impossible : {e} ({n})"))
        };
        let pbz = |e: zip::result::ZipError| Erreur::Msg(format!("Archive impossible : {e}"));
        let mut z = zip::ZipWriter::new(File::create_new(&dest).map_err(pb(&dest))?);
        let (mut lu, mut tampon) = (0u64, vec![0u8; BLOC]);
        for (p, n) in &entrees {
            stop()?;
            let meta = p.metadata().map_err(pb(p))?;
            let mut options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(meta.len() > 1 << 30);
            let date = meta.modified().ok().map(chrono::DateTime::<chrono::Local>::from);
            if let Some(d) = date.and_then(|d| zip::DateTime::from_date_and_time(d.year() as u16, d.month() as u8, d.day() as u8, d.hour() as u8, d.minute() as u8, d.second() as u8).ok()) {
                options = options.last_modified_time(d);
            }
            if n.ends_with('/') {
                z.add_directory(n.as_str(), options).map_err(pbz)?;
                continue;
            }
            z.start_file(n.as_str(), options).map_err(pbz)?;
            let mut f = File::open(p).map_err(pb(p))?;
            // par blocs : une vidéo de 4 Go doit rester annulable
            loop {
                let k = f.read(&mut tampon).map_err(pb(p))?;
                if k == 0 {
                    break;
                }
                stop()?;
                z.write_all(&tampon[..k]).map_err(pb(&dest))?;
                lu += k as u64;
                progress((lu as f64 / total as f64).min(1.0) as f32);
            }
        }
        z.finish().map_err(pbz)?;
        Ok(())
    };
    if let Err(e) = ecrire() {
        let _ = fs::remove_file(&dest); // pas de zip incomplet
        return Err(e);
    }
    progress(1.0);
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::tests::dossier;

    fn rien(_: f32) {}

    /// Écrit un zip avec des noms arbitraires (y compris piégés), ce que compresser() ne fait jamais.
    fn zip_brut(dst: &Path, membres: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(File::create(dst).unwrap());
        for (n, contenu) in membres {
            if n.ends_with('/') {
                z.add_directory(*n, SimpleFileOptions::default()).unwrap();
            } else {
                z.start_file(*n, SimpleFileOptions::default()).unwrap();
                z.write_all(contenu).unwrap();
            }
        }
        z.finish().unwrap();
    }

    #[test]
    fn noms_pieges_refuses() {
        for n in ["../evasion.txt", "a/../../b", "/abs.txt", "C:/x.txt", "c:x", "a/b:flux", "CON", "dossier/nul.txt", "com1.log", "a/... /b", "", "//"] {
            assert!(raison_refus(n).is_some(), "{n:?} aurait dû être refusé");
        }
        for n in ["photo.jpg", "a/b/c.png", "./a.txt", "a//b.txt", "console.txt", "com10.txt", "nullement.txt", "..cache/x", "dossier/"] {
            assert!(raison_refus(n).is_none(), "{n:?} est sain");
        }
    }

    #[test]
    fn extrait_sans_sortir_ni_ecraser() {
        let d = dossier("archives");
        let z = d.join("lot.zip");
        zip_brut(&z, &[("photos/", b""), ("photos/a.png", b"png!"), ("lisezmoi.txt", b"bonjour"), ("../evasion.txt", b"x"), ("vide/", b""), ("son.mp3", b"mp3")]);
        let liste = lister(&z).unwrap();
        assert_eq!(liste.len(), 6);
        assert!(liste.iter().find(|e| e.nom == "../evasion.txt").unwrap().refus.is_some());
        assert!(liste[0].dossier && liste[1].taille == 4 && liste[1].date.is_some());

        let dest = d.join("sortie");
        let r = extraire(&z, &dest, None, &rien).unwrap();
        assert_eq!(r.extraits.len(), 3);
        assert_eq!(r.refuses.len(), 1);
        assert_eq!(fs::read(dest.join("photos").join("a.png")).unwrap(), b"png!");
        assert!(dest.join("vide").is_dir());
        assert!(!d.join("evasion.txt").exists(), "rien ne doit sortir du dossier de destination");
        assert_eq!(r.resume(), "3 fichiers extraits · 1 chemin(s) dangereux refusé(s)");

        // une deuxième extraction numérote, elle n'écrase pas
        let r = extraire(&z, &dest, None, &rien).unwrap();
        assert!(r.extraits.iter().any(|p| p.ends_with("lisezmoi (1).txt")));
        assert_eq!(fs::read(dest.join("lisezmoi.txt")).unwrap(), b"bonjour");

        // sélection : un dossier emporte son contenu ; médias seuls
        let r = extraire(&z, &d.join("sel"), Some(&["photos/".to_string()]), &rien).unwrap();
        assert_eq!(r.extraits.len(), 1);
        let r = extraire_medias(&z, &d.join("medias"), &rien).unwrap();
        let mut noms: Vec<String> = r.extraits.iter().map(|p| nom(p)).collect();
        noms.sort();
        assert_eq!(noms, ["a.png", "son.mp3"]);

        // zip corrompu : message, pas de panique
        fs::write(d.join("faux.zip"), b"ceci n'est pas un zip").unwrap();
        assert!(matches!(lister(&d.join("faux.zip")), Err(Erreur::Msg(m)) if m.contains("pas une archive zip valide")));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn cree_un_zip_relisible() {
        let d = dossier("creer");
        fs::create_dir_all(d.join("dossier").join("sous")).unwrap();
        fs::create_dir_all(d.join("dossier").join("vide")).unwrap();
        fs::write(d.join("dossier").join("sous").join("b.txt"), vec![b'b'; 3000]).unwrap();
        fs::write(d.join("a.txt"), b"aaa").unwrap();
        fs::create_dir_all(d.join("autre")).unwrap();
        fs::write(d.join("autre").join("a.txt"), b"autre a").unwrap();

        let z = compresser(&[d.join("a.txt"), d.join("dossier"), d.join("autre").join("a.txt")], &d.join("lot.zip"), &rien).unwrap();
        let noms: Vec<String> = lister(&z).unwrap().into_iter().map(|e| e.nom).collect();
        assert_eq!(noms, ["a.txt", "dossier/", "dossier/sous/", "dossier/sous/b.txt", "dossier/vide/", "a (1).txt"]);
        let r = extraire(&z, &d.join("relu"), None, &rien).unwrap();
        assert_eq!(r.extraits.len(), 3);
        assert_eq!(fs::read(d.join("relu").join("dossier").join("sous").join("b.txt")).unwrap().len(), 3000);
        assert_eq!(fs::read(d.join("relu").join("a (1).txt")).unwrap(), b"autre a");
        // la date du fichier survit à l'aller-retour (à 2 s près : précision du format zip)
        let ecart = |a: &Path, b: &Path| a.metadata().unwrap().modified().unwrap().duration_since(b.metadata().unwrap().modified().unwrap()).map_or_else(|e| e.duration(), |x| x);
        assert!(ecart(&d.join("a.txt"), &d.join("relu").join("a.txt")).as_secs() <= 2);

        // le nom déjà pris est numéroté, jamais écrasé
        let z2 = compresser(&[d.join("a.txt")], &d.join("lot.zip"), &rien).unwrap();
        assert!(z2.ends_with("lot (1).zip"));
        assert!(matches!(compresser(&[], &d.join("rien.zip"), &rien), Err(Erreur::Msg(m)) if m == "Rien à archiver."));
        assert!(!d.join("rien.zip").exists());
        fs::remove_dir_all(&d).unwrap();
    }
}

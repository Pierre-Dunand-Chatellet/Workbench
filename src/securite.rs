//! Analyse de sécurité d'un dossier : Windows Defender, puis quelques signaux locaux.
//!
//! Couche 1 - Windows Defender (MpCmdRun.exe), sans remédiation : il signale, il ne touche à rien.
//! Couche 2 - signaux locaux, des HEURISTIQUES : extension exécutable, double extension
//! trompeuse, caractère RLO, programme Windows déguisé, macros Office, zip qui contient des
//! programmes. Ils ne remplacent pas un antivirus : ils disent « regardez ce fichier ».
//!
//! Ce module ne supprime, ne déplace et ne met en quarantaine RIEN.
use crate::moteur::{self, pluriel, stop, Res};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Gravite {
    Menace,
    Suspect,
    AVerifier,
}
impl Gravite {
    pub fn nom(self) -> &'static str {
        match self {
            Gravite::Menace => "Menace",
            Gravite::Suspect => "Suspect",
            Gravite::AVerifier => "À vérifier",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Defender {
    Rien,
    Menaces,
    Indisponible,
}

#[derive(Clone, Debug)]
pub struct Signal {
    pub gravite: Gravite,
    pub chemin: PathBuf,
    pub raison: String,
}

#[derive(Clone, Debug)]
pub struct Resultat {
    pub dossier: PathBuf,
    pub signaux: Vec<Signal>,
    pub nb_fichiers: usize,
    pub duree: f64,
    pub defender: Defender,
    pub detail: String,
}

impl Resultat {
    pub fn resume(&self) -> String {
        let locaux = self.signaux.iter().filter(|s| s.gravite != Gravite::Menace).count();
        format!("{} fichier{1} analysé{1} · {2} · {locaux} signal(aux) local(aux)", self.nb_fichiers, pluriel(self.nb_fichiers), moteur::duree(self.duree))
    }
    pub fn message_defender(&self) -> String {
        match self.defender {
            Defender::Rien => "Defender : aucune menace trouvée".into(),
            Defender::Menaces => {
                let n = self.signaux.iter().filter(|s| s.gravite == Gravite::Menace).count();
                format!("Defender : {n} menace{0} trouvée{0}", pluriel(n))
            }
            Defender::Indisponible => "Defender indisponible, seule l'analyse locale a été faite".into(),
        }
    }
}

/// Un disque entier peut prendre longtemps ; au-delà on abandonne.
const DELAI_DEFENDER: Duration = Duration::from_secs(1800);
/// On ne lit que le début des fichiers.
const LECTURE: usize = 4096;
const MAX_NOMS_ZIP: usize = 10_000;
const RLO: char = '\u{202e}';

const EXT_EXEC: &[&str] = &[
    "exe", "scr", "com", "pif", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "lnk", "msi", "msp", "dll", "cpl", "jar", "reg", "scf", "inf", "gadget", "application",
    "appref-ms",
];
/// Extensions sous lesquelles un programme Windows (en-tête MZ/PE) est NORMAL, en plus de
/// EXT_EXEC : sinon chaque module Python (.pyd) ou pilote d'un dossier de dev passerait pour « Suspect ».
const EXT_PE: &[&str] = &["sys", "ocx", "drv", "efi", "mui", "pyd", "node", "ax", "winmd", "tlb", "mun", "acm", "tsp", "bin", "ime", "rll"];
/// Ce qu'un fichier piégé prétend être : « facture.pdf.exe ».
const EXT_LEURRES: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "rtf", "txt", "csv", "jpg", "jpeg", "png", "gif", "bmp", "webp", "heic", "mp3", "wav", "mp4", "mov", "avi", "mkv", "zip", "rar", "7z",
    "html", "htm",
];
const EXT_MACROS: &[&str] = &["docm", "dotm", "xlsm", "xltm", "xlam", "pptm", "potm", "ppsm", "sldm"];
const EXT_OOXML: &[&str] = &["docx", "dotx", "xlsx", "xltx", "pptx", "potx", "ppsx"];

// ------------------------------------------------------------------ couche 2 : signaux locaux
/// Extension en minuscules sans le point, comme os.path.splitext (« .bashrc » n'en a pas).
fn extension(nom: &str) -> String {
    let n = nom.replace(RLO, "");
    match n.rfind('.') {
        Some(i) if i > 0 && !n[..i].chars().all(|c| c == '.') => n[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// Signaux qui ne demandent que le NOM du fichier.
pub fn signaux_nom(nom: &str) -> Vec<(Gravite, String)> {
    let mut res = Vec::new();
    if nom.contains(RLO) {
        res.push((Gravite::Suspect, "caractère d'inversion d'écriture (RLO) dans le nom : l'extension affichée n'est pas la vraie".to_string()));
    }
    let ext = extension(nom);
    let propre = nom.replace(RLO, "");
    let morceaux: Vec<&str> = propre.split('.').collect();
    let avant = morceaux.len().checked_sub(2).map(|i| morceaux[i].trim().to_lowercase()).unwrap_or_default();
    if EXT_EXEC.contains(&ext.as_str()) && morceaux.len() >= 3 && EXT_LEURRES.contains(&avant.as_str()) {
        res.push((Gravite::Suspect, format!("double extension : se fait passer pour un .{avant} mais c'est un .{ext}")));
    } else if EXT_EXEC.contains(&ext.as_str()) {
        res.push((Gravite::AVerifier, format!("programme ou script (.{ext})")));
    }
    if EXT_MACROS.contains(&ext.as_str()) {
        res.push((Gravite::AVerifier, format!("document Office avec macros (.{ext})")));
    }
    res
}

/// En-tête MZ ET signature PE à l'offset annoncé : un simple texte commençant par « MZ » ne
/// suffit pas à faire un programme.
fn est_pe(debut: &[u8]) -> bool {
    if debut.len() < 0x40 || &debut[..2] != b"MZ" {
        return false;
    }
    let d = u32::from_le_bytes(debut[0x3C..0x40].try_into().unwrap()) as usize;
    d >= 0x40 && d + 4 <= debut.len() && &debut[d..d + 4] == b"PE\0\0"
}

/// Signaux qui regardent le contenu (début du fichier, ou répertoire d'un zip).
pub fn signaux_contenu(chemin: &Path, debut: &[u8]) -> Vec<(Gravite, String)> {
    let mut res = Vec::new();
    let ext = extension(&moteur::nom(chemin));
    let e = ext.as_str();
    if !EXT_EXEC.contains(&e) && !EXT_PE.contains(&e) && est_pe(debut) {
        let sous = if e.is_empty() { "un nom sans extension".to_string() } else { format!("l'extension .{e}") };
        res.push((Gravite::Suspect, format!("programme Windows déguisé : contenu exécutable sous {sous}")));
    }
    if debut.starts_with(b"PK\x03\x04") && (EXT_OOXML.contains(&e) || e == "zip") {
        // zip illisible : pas notre affaire ici
        let noms: Vec<String> = fs::File::open(chemin)
            .ok()
            .and_then(|f| zip::ZipArchive::new(f).ok())
            .map(|z| z.file_names_raw().take(MAX_NOMS_ZIP).map(|n| String::from_utf8_lossy(n).into_owned()).collect())
            .unwrap_or_default();
        if EXT_OOXML.contains(&e) && noms.iter().any(|n| n.to_lowercase().ends_with("vbaproject.bin")) {
            res.push((Gravite::AVerifier, format!("document Office qui contient des macros (vbaProject.bin) sous une extension .{e} censée n'en avoir aucune")));
        }
        if e == "zip" {
            let dedans: Vec<&String> = noms.iter().filter(|n| EXT_EXEC.contains(&extension(n.trim_end_matches('/')).as_str())).collect();
            if let Some(premier) = dedans.first() {
                let exemple = premier.replace('\\', "/").rsplit('/').next().unwrap_or_default().to_string();
                res.push((Gravite::AVerifier, format!("archive qui contient {} programme(s) ou script(s), dont « {exemple} »", dedans.len())));
            }
        }
    }
    res
}

/// Tous les fichiers du dossier, sans suivre liens ni jonctions, illisibles ignorés.
fn fichiers(dossier: &Path, liste: &mut Vec<PathBuf>) -> Res<()> {
    let Ok(lu) = fs::read_dir(dossier) else { return Ok(()) };
    for e in lu.flatten() {
        let Ok(t) = e.file_type() else { continue };
        if t.is_symlink() {
            continue; // lien symbolique ou jonction
        }
        if t.is_dir() {
            fichiers(&e.path(), liste)?;
        } else {
            liste.push(e.path());
            if liste.len() % 500 == 0 {
                stop()?;
            }
        }
    }
    Ok(())
}

/// (signaux, nombre de fichiers examinés).
pub fn analyse_locale(dossier: &Path, progress: &dyn Fn(f32)) -> Res<(Vec<Signal>, usize)> {
    let mut liste = Vec::new();
    fichiers(dossier, &mut liste)?;
    liste.sort();
    let mut signaux = Vec::new();
    let mut debut = vec![0u8; LECTURE];
    for (n, p) in liste.iter().enumerate() {
        if n % 200 == 0 {
            stop()?;
            progress(n as f32 / liste.len().max(1) as f32);
        }
        let mut trouves = signaux_nom(&moteur::nom(p));
        // verrouillé, droits : on garde les signaux du nom
        let lu = fs::File::open(p).and_then(|mut f| f.read(&mut debut)).unwrap_or(0);
        trouves.extend(signaux_contenu(p, &debut[..lu]));
        signaux.extend(trouves.into_iter().map(|(gravite, raison)| Signal { gravite, chemin: p.clone(), raison }));
    }
    progress(1.0);
    Ok((signaux, liste.len()))
}

// ------------------------------------------------------------------ couche 1 : Windows Defender
fn version(nom: &str) -> Vec<u64> {
    nom.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect()
}

/// MpCmdRun.exe le plus récent de Platform\<version>\ (mis à jour par Windows), sinon celui de
/// Program Files. None si aucun.
pub fn trouver_mpcmdrun() -> Option<PathBuf> {
    let var = |n: &str, defaut: &str| PathBuf::from(std::env::var_os(n).unwrap_or_else(|| defaut.into()));
    let plateforme = var("ProgramData", r"C:\ProgramData").join("Microsoft").join("Windows Defender").join("Platform");
    let mut versions: Vec<PathBuf> = fs::read_dir(plateforme).map(|l| l.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    versions.sort_by_key(|d| std::cmp::Reverse(version(&moteur::nom(d))));
    versions.into_iter().map(|d| d.join("MpCmdRun.exe")).chain([var("ProgramFiles", r"C:\Program Files").join("Windows Defender").join("MpCmdRun.exe")]).find(|p| p.is_file())
}

/// « clé : valeur » d'une ligne de MpCmdRun, si la clé est l'une de `cles` (casse ignorée).
fn valeur<'a>(ligne: &'a str, cles: &[&str]) -> Option<&'a str> {
    let (cle, v) = ligne.split_once(':')?;
    (cles.contains(&cle.trim().to_lowercase().as_str()) && !v.trim().is_empty()).then(|| v.trim())
}

/// [(nom de la menace, chemin ou None)] depuis la sortie de MpCmdRun -Scan. Une menace sans
/// ligne « file : » (rare) est gardée avec un chemin None.
pub fn lire_sortie_defender(texte: &str) -> Vec<(String, Option<String>)> {
    let mut res = Vec::new();
    let mut courante: Option<(String, bool)> = None;
    for ligne in texte.lines() {
        if let Some(m) = valeur(ligne, &["threat"]) {
            if let Some((nom, false)) = courante.take() {
                res.push((nom, None));
            }
            courante = Some((m.to_string(), false));
        } else if let (Some(r), Some((nom, vue))) = (valeur(ligne, &["file", "containerfile", "archive"]), courante.as_mut()) {
            res.push((nom.clone(), Some(r.to_string())));
            *vue = true;
        }
    }
    if let Some((nom, false)) = courante {
        res.push((nom, None));
    }
    res
}

/// La console de MpCmdRun parle la page de codes OEM (CP850 en français), pas UTF-8 : un
/// chemin accentué lu en UTF-8 ne désignerait plus aucun fichier.
fn decoder(brut: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(brut) {
        return s.to_string();
    }
    extern "system" {
        fn MultiByteToWideChar(cp: u32, flags: u32, src: *const u8, n: i32, dst: *mut u16, cap: i32) -> i32;
    }
    const CP_OEMCP: u32 = 1;
    let mut large = vec![0u16; brut.len()];
    // SAFETY : les deux tampons sont valides sur les longueurs passées ; un octet OEM donne au
    // plus une unité UTF-16, `large` est donc assez grand.
    let n = unsafe { MultiByteToWideChar(CP_OEMCP, 0, brut.as_ptr(), brut.len() as i32, large.as_mut_ptr(), large.len() as i32) };
    String::from_utf16_lossy(&large[..n.max(0) as usize])
}

/// (état, [(menace, chemin)], détail). `exe` None = Defender introuvable.
pub fn analyse_defender(dossier: &Path, exe: Option<&Path>, delai: Duration) -> Res<(Defender, Vec<(String, Option<String>)>, String)> {
    let Some(exe) = exe.filter(|e| e.is_file()) else {
        return Ok((Defender::Indisponible, vec![], "MpCmdRun.exe introuvable".into()));
    };
    stop()?;
    let mut cmd = Command::new(exe);
    cmd.args(["-Scan", "-ScanType", "3", "-File"]).arg(dossier).arg("-DisableRemediation");
    let sortie = match moteur::lancer(&mut cmd, delai, |_| {}) {
        Ok(s) => s,
        Err(moteur::Erreur::Annule) => return Err(moteur::Erreur::Annule),
        Err(e) => return Ok((Defender::Indisponible, vec![], e.to_string())),
    };
    if sortie.expire {
        return Ok((Defender::Indisponible, vec![], format!("Defender n'a pas fini en {} s", delai.as_secs())));
    }
    let texte = decoder(&[sortie.stdout, sortie.stderr].concat());
    Ok(match sortie.code {
        Some(0) => (Defender::Rien, vec![], String::new()),
        Some(2) => {
            let menaces = lire_sortie_defender(&texte);
            if menaces.is_empty() {
                (Defender::Menaces, vec![("menace non détaillée".into(), None)], moteur::fin_de(texte.as_bytes()))
            } else {
                (Defender::Menaces, menaces, String::new())
            }
        }
        code => {
            let derniere = texte.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
            (Defender::Indisponible, vec![], format!("code {:#x} {derniere}", code.unwrap_or(-1) as u32).trim().to_string())
        }
    })
}

// ------------------------------------------------------------------ les deux ensemble
/// Un fichier = une ligne, avec sa gravité la plus haute et toutes ses raisons ; triées
/// Menace > Suspect > À vérifier, puis par nom.
pub fn trier(signaux: Vec<Signal>) -> Vec<Signal> {
    let mut groupes: BTreeMap<String, Vec<Signal>> = BTreeMap::new();
    for s in signaux {
        groupes.entry(s.chemin.to_string_lossy().to_lowercase()).or_default().push(s);
    }
    let mut lignes: Vec<Signal> = groupes
        .into_values()
        .map(|mut liste| {
            liste.sort_by_key(|s| s.gravite);
            let mut raisons: Vec<&str> = Vec::new();
            for s in &liste {
                if !raisons.contains(&s.raison.as_str()) {
                    raisons.push(&s.raison);
                }
            }
            Signal { gravite: liste[0].gravite, chemin: liste[0].chemin.clone(), raison: raisons.join(" ; ") }
        })
        .collect();
    lignes.sort_by_key(|s| (s.gravite, moteur::nom(&s.chemin).to_lowercase()));
    lignes
}

/// Analyse complète. Locale d'abord (rapide, elle compte les fichiers), puis Defender.
pub fn analyser(dossier: &Path, exe: Option<&Path>, progress: &dyn Fn(f32)) -> Res<Resultat> {
    if !dossier.is_dir() {
        return Err(format!("« {} » n'est pas un dossier.", dossier.display()).into());
    }
    let t = Instant::now();
    let (mut signaux, n) = analyse_locale(dossier, &|f| progress(0.3 * f))?;
    progress(0.35);
    let (defender, menaces, detail) = analyse_defender(dossier, exe, DELAI_DEFENDER)?;
    for (nom, chemin) in menaces {
        // « C:\x\a.zip->b.exe » : le fichier à montrer dans l'explorateur est le zip
        let (conteneur, dedans) = match chemin.as_deref().and_then(|c| c.split_once("->")) {
            Some((c, d)) => (Some(c.to_string()), Some(d.to_string())),
            None => (chemin, None),
        };
        signaux.push(Signal {
            gravite: Gravite::Menace,
            chemin: conteneur.map(PathBuf::from).unwrap_or_else(|| dossier.to_path_buf()),
            raison: format!("Windows Defender : {nom}{}", dedans.map(|d| format!(" (dans « {d} »)")).unwrap_or_default()),
        });
    }
    progress(1.0);
    Ok(Resultat { dossier: dossier.to_path_buf(), signaux: trier(signaux), nb_fichiers: n, duree: t.elapsed().as_secs_f64(), defender, detail })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::tests::dossier;
    use std::io::Write;

    // Aucun test ne crée de fichier malveillant ni le fichier EICAR : les signaux sont simulés
    // avec des fichiers anodins renommés, et la sortie « menaces » de Defender avec un faux
    // MpCmdRun (.bat qui imite sa sortie).

    fn gravites(nom: &str) -> Vec<Gravite> {
        signaux_nom(nom).into_iter().map(|s| s.0).collect()
    }

    #[test]
    fn signaux_du_nom() {
        assert_eq!(gravites("facture.pdf.exe"), [Gravite::Suspect]);
        assert_eq!(gravites("installeur.exe"), [Gravite::AVerifier]);
        assert_eq!(gravites("v1.2.exe"), [Gravite::AVerifier]); // « 2 » n'est pas un leurre
        assert_eq!(gravites("budget.xlsm"), [Gravite::AVerifier]);
        assert_eq!(gravites("photo\u{202e}gpj.exe"), [Gravite::Suspect, Gravite::AVerifier]);
        assert!(gravites("photo.jpg").is_empty() && gravites(".bashrc").is_empty() && gravites("LISEZMOI").is_empty());
    }

    /// Un faux programme : « MZ », l'offset 0x40 à 0x3C, puis « PE\0\0 ». Rien d'exécutable.
    fn faux_pe() -> Vec<u8> {
        let mut v = vec![0u8; 0x48];
        v[..2].copy_from_slice(b"MZ");
        v[0x3C] = 0x40;
        v[0x40..0x44].copy_from_slice(b"PE\0\0");
        v
    }

    #[test]
    fn signaux_du_contenu_et_tri() {
        let d = dossier("securite");
        fs::write(d.join("vacances.jpg"), faux_pe()).unwrap();
        fs::write(d.join("module.pyd"), faux_pe()).unwrap(); // normal sous cette extension
        fs::write(d.join("texte.txt"), b"MZ ceci est juste un texte qui commence par MZ et rien de plus, vraiment rien du tout").unwrap();
        fs::write(d.join("script.bat"), b"@echo bonjour").unwrap();
        fs::create_dir_all(d.join("sous")).unwrap();
        let mut z = zip::ZipWriter::new(fs::File::create(d.join("sous").join("lot.zip")).unwrap());
        for n in ["doc/lisezmoi.txt", "outils/lance.cmd", "setup.exe"] {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
        }
        z.finish().unwrap();
        let mut z = zip::ZipWriter::new(fs::File::create(d.join("rapport.docx")).unwrap());
        z.start_file("word/vbaProject.bin", zip::write::SimpleFileOptions::default()).unwrap();
        z.finish().unwrap();

        let (signaux, n) = analyse_locale(&d, &|_| {}).unwrap();
        assert_eq!(n, 6);
        let lignes = trier(signaux);
        let vus: Vec<(Gravite, String)> = lignes.iter().map(|s| (s.gravite, moteur::nom(&s.chemin))).collect();
        assert_eq!(
            vus,
            [(Gravite::Suspect, "vacances.jpg".into()), (Gravite::AVerifier, "lot.zip".into()), (Gravite::AVerifier, "rapport.docx".into()), (Gravite::AVerifier, "script.bat".into())]
        );
        assert!(lignes[1].raison.contains("2 programme(s)") && lignes[1].raison.contains("lance.cmd"));

        // Defender absent : l'analyse locale reste, et le dit
        let r = analyser(&d, None, &|_| {}).unwrap();
        assert_eq!((r.defender, r.nb_fichiers, r.signaux.len()), (Defender::Indisponible, 6, 4));
        assert_eq!(r.message_defender(), "Defender indisponible, seule l'analyse locale a été faite");

        // faux MpCmdRun qui annonce une menace dans le zip : code 2, lignes Threat / file
        let faux = d.join("MpCmdRun.bat");
        let zip_ = d.join("sous").join("lot.zip");
        fs::write(&faux, format!("@echo off\r\necho Threat                  : Faux:Test/Essai\r\necho Resources               : 1 total\r\necho     file                : {}-^>setup.exe\r\nexit /b 2\r\n", zip_.display())).unwrap();
        let r = analyser(&d, Some(&faux), &|_| {}).unwrap();
        assert_eq!(r.defender, Defender::Menaces);
        assert_eq!(r.signaux[0].gravite, Gravite::Menace);
        assert_eq!(r.signaux[0].chemin, zip_);
        assert!(r.signaux[0].raison.contains("Faux:Test/Essai") && r.signaux[0].raison.contains("dans « setup.exe »"), "{}", r.signaux[0].raison);
        assert_eq!(r.message_defender(), "Defender : 1 menace trouvée");
        // la menace et le signal local du même zip tiennent sur une seule ligne (le .bat ajoute la sienne)
        assert_eq!(r.signaux.iter().filter(|s| s.chemin == zip_).count(), 1);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sortie_defender() {
        let t = "Scan starting...\n<===========================LIST OF DETECTED THREATS==========================>\nThreat  : A\nResources : 2 total\n  file : C:\\x\\a.exe\n  containerfile : C:\\x\\b.zip\nThreat : B sans fichier\nThreat: C\n file: D:\\c.js\n";
        assert_eq!(
            lire_sortie_defender(t),
            [("A".to_string(), Some("C:\\x\\a.exe".to_string())), ("A".into(), Some("C:\\x\\b.zip".into())), ("B sans fichier".into(), None), ("C".into(), Some("D:\\c.js".into()))]
        );
        assert!(lire_sortie_defender("Scan finished.\nfile : orphelin").is_empty());
        assert_eq!(decoder(&[b'd', b'o', b's', b's', b'i', b'e', b'r', b' ', 0x82, b't', 0x82]), "dossier été");
    }

    /// Le vrai Defender, sur un dossier sain qu'on vient de créer. S'il est désactivé sur la
    /// machine, le test le dit et passe : « indisponible » est une réponse prévue.
    #[test]
    fn vrai_defender_sur_dossier_sain() {
        let d = dossier("defender");
        fs::write(d.join("note.txt"), b"bonjour").unwrap();
        let r = analyser(&d, trouver_mpcmdrun().as_deref(), &|_| {}).unwrap();
        eprintln!("Defender réel : {:?} {}", r.defender, r.detail);
        assert_ne!(r.defender, Defender::Menaces);
        assert!(r.signaux.is_empty());
        fs::remove_dir_all(&d).unwrap();
    }
}

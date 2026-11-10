//! Ce que tous les outils partagent : l'annulation, les erreurs, le lancement d'un programme
//! externe (ffmpeg, ffprobe, Defender) et quelques utilitaires de chemins.
use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Une annulation n'est pas une panne : l'interface ne l'affiche pas comme un échec.
#[derive(Debug)]
pub enum Erreur {
    Annule,
    Msg(String),
}
pub type Res<T> = Result<T, Erreur>;

impl From<String> for Erreur {
    fn from(m: String) -> Self {
        Erreur::Msg(m)
    }
}
impl From<&str> for Erreur {
    fn from(m: &str) -> Self {
        Erreur::Msg(m.to_string())
    }
}
impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Erreur::Annule => f.write_str("annulé"),
            Erreur::Msg(m) => f.write_str(m),
        }
    }
}

// ponytail: drapeau global, l'appli ne lance qu'un traitement à la fois (gardé par App::travail).
// À passer en jeton par tâche le jour où plusieurs traitements tourneraient en parallèle.
static ANNULE: AtomicBool = AtomicBool::new(false);

pub fn annuler() {
    ANNULE.store(true, Ordering::SeqCst);
}
pub fn reprendre() {
    ANNULE.store(false, Ordering::SeqCst);
}
pub fn annule() -> bool {
    ANNULE.load(Ordering::SeqCst)
}
pub fn stop() -> Res<()> {
    if annule() {
        Err(Erreur::Annule)
    } else {
        Ok(())
    }
}

/// Pas de fenêtre console noire quand l'appli (sans console) lance ffmpeg ou Defender.
pub const SANS_FENETRE: u32 = 0x0800_0000;

pub struct Sortie {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub expire: bool,
}

/// Lance un programme et attend sa fin. `sur_ligne` reçoit chaque ligne de stdout au fil de l'eau.
///
/// stdout et stderr sont vidés par deux threads : sinon un ffmpeg bavard remplit le tuyau
/// stderr (64 Ko), se bloque, et on attend un stdout qui n'avance plus. La boucle d'attente
/// tue le processus dès qu'on annule ou que le délai est dépassé : un clic sur « Annuler »
/// n'attend pas la fin d'une vidéo de vingt minutes.
pub fn lancer(cmd: &mut Command, delai: Duration, mut sur_ligne: impl FnMut(&str)) -> Res<Sortie> {
    stop()?;
    let mut enfant = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(SANS_FENETRE)
        .spawn()
        .map_err(|e| format!("lancement impossible de {:?} : {e}", cmd.get_program()))?;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let sortie = enfant.stdout.take().unwrap();
    let lecteur = std::thread::spawn(move || {
        let mut r = BufReader::new(sortie);
        loop {
            let mut ligne = Vec::new();
            match r.read_until(b'\n', &mut ligne) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if tx.send(ligne).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut erreurs = enfant.stderr.take().unwrap();
    let lecteur_err = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = erreurs.read_to_end(&mut v);
        v
    });

    let debut = Instant::now();
    let mut stdout = Vec::new();
    let mut expire = false;
    let mut recevoir = |stdout: &mut Vec<u8>, ligne: Vec<u8>| {
        sur_ligne(String::from_utf8_lossy(&ligne).trim());
        stdout.extend_from_slice(&ligne);
    };
    let etat = loop {
        while let Ok(l) = rx.try_recv() {
            recevoir(&mut stdout, l);
        }
        if let Ok(Some(e)) = enfant.try_wait() {
            break Some(e);
        }
        if annule() || debut.elapsed() > delai {
            expire = !annule();
            let _ = enfant.kill();
            break enfant.wait().ok();
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    let _ = lecteur.join();
    while let Ok(l) = rx.try_recv() {
        recevoir(&mut stdout, l);
    }
    let stderr = lecteur_err.join().unwrap_or_default();
    stop()?;
    Ok(Sortie { code: etat.and_then(|e| e.code()), stdout, stderr, expire })
}

/// Les dernières lignes utiles d'une sortie d'erreur, pour un message qui tient à l'écran.
pub fn fin_de(texte: &[u8]) -> String {
    let t = String::from_utf8_lossy(texte);
    let lignes: Vec<&str> = t.lines().filter(|l| !l.trim().is_empty()).collect();
    let debut = lignes.len().saturating_sub(10);
    let s = lignes[debut..].join("\n");
    let coupe = s.char_indices().rev().nth(399).map_or(0, |(i, _)| i);
    s[coupe..].to_string()
}

pub fn poids(n: u64) -> String {
    let mut v = n as f64;
    for unite in ["o", "Ko", "Mo", "Go"] {
        if v < 1024.0 || unite == "Go" {
            return if unite == "o" { format!("{v:.0} o") } else { format!("{v:.1} {unite}").replace('.', ",") };
        }
        v /= 1024.0;
    }
    unreachable!()
}

pub fn pluriel(n: usize) -> &'static str {
    if n > 1 {
        "s"
    } else {
        ""
    }
}

pub fn tige(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}
pub fn nom(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}
/// Extension en minuscules, sans le point.
pub fn ext(p: &Path) -> String {
    p.extension().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Jamais d'écrasement : « nom.ext » déjà pris devient « nom (1).ext », « nom (2).ext »...
pub fn libre(p: &Path) -> PathBuf {
    if !p.exists() {
        return p.to_path_buf();
    }
    let (t, e) = (tige(p), p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    (1..).map(|i| p.with_file_name(format!("{t} ({i}){e}"))).find(|q| !q.exists()).unwrap()
}

pub fn montrer_dans_explorateur(p: &Path) {
    // explorer renvoie 1 même quand ça marche : on ne regarde pas son code
    let _ = Command::new("explorer.exe").arg("/select,").arg(p).spawn();
}
pub fn ouvrir_dossier(p: &Path) {
    let _ = Command::new("explorer.exe").arg(p).spawn();
}

/// Durée lisible : « 3,2 s », « 45 s », « 2 min 05 s ».
pub fn duree(s: f64) -> String {
    if s < 10.0 {
        format!("{s:.1} s").replace('.', ",")
    } else if s < 60.0 {
        format!("{} s", s as u64)
    } else {
        format!("{} min {:02} s", s as u64 / 60, s as u64 % 60)
    }
}

/// « 1:05 » ou « 1:02:03 » pour une position dans une vidéo ou un son.
pub fn minutage(s: f64) -> String {
    let t = s.max(0.0).round() as u64;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{}:{:02}", t / 60, t % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poids_et_durees() {
        assert_eq!(poids(512), "512 o");
        assert_eq!(poids(1536), "1,5 Ko");
        assert_eq!(poids(5 * 1024 * 1024 * 1024), "5,0 Go");
        assert_eq!(duree(3.24), "3,2 s");
        assert_eq!(duree(125.0), "2 min 05 s");
        assert_eq!(minutage(65.2), "1:05");
        assert_eq!(minutage(3723.0), "1:02:03");
    }

    #[test]
    fn libre_numerote_sans_ecraser() {
        let d = std::env::temp_dir().join(format!("wb_libre_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("photo.jpg");
        assert_eq!(libre(&p), p);
        std::fs::write(&p, b"x").unwrap();
        assert_eq!(libre(&p), d.join("photo (1).jpg"));
        std::fs::write(d.join("photo (1).jpg"), b"x").unwrap();
        assert_eq!(libre(&p), d.join("photo (2).jpg"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn fin_de_garde_la_fin() {
        let long = "a\n".repeat(50) + "la vraie erreur";
        assert!(fin_de(long.as_bytes()).ends_with("la vraie erreur"));
        assert!(fin_de(&vec![b'x'; 2000]).len() <= 400);
    }
}

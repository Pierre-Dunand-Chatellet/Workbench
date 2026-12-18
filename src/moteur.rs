use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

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

pub const SANS_FENETRE: u32 = 0x0800_0000;

pub struct Sortie {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub expire: bool,
}

pub fn lancer(cmd: &mut Command, delai: Duration, sur_ligne: impl FnMut(&str)) -> Res<Sortie> {
    lancer_avec(cmd, None, delai, sur_ligne)
}

pub fn lancer_avec(cmd: &mut Command, entree: Option<String>, delai: Duration, mut sur_ligne: impl FnMut(&str)) -> Res<Sortie> {
    stop()?;
    let mut enfant = cmd
        .stdin(if entree.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(SANS_FENETRE)
        .spawn()
        .map_err(|e| format!("lancement impossible de {:?} : {e}", cmd.get_program()))?;
    if let (Some(texte), Some(mut tuyau)) = (entree, enfant.stdin.take()) {
        std::thread::spawn(move || tuyau.write_all(texte.as_bytes()));
    }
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
pub fn ext(p: &Path) -> String {
    p.extension().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn libre(p: &Path) -> PathBuf {
    if !p.exists() {
        return p.to_path_buf();
    }
    let (t, e) = (tige(p), p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    (1..).map(|i| p.with_file_name(format!("{t} ({i}){e}"))).find(|q| !q.exists()).unwrap()
}

pub fn montrer_dans_explorateur(p: &Path) {
    let _ = Command::new("explorer.exe").arg("/select,").arg(p).spawn();
}
pub fn ouvrir_dossier(p: &Path) {
    let _ = Command::new("explorer.exe").arg(p).spawn();
}

pub fn ouvrir_lien(url: &str) {
    let _ = Command::new("explorer.exe").arg(url).spawn();
}

pub struct Tmp(pub PathBuf);
impl Tmp {
    pub fn nouveau() -> Res<Tmp> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("workbench_{}_{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&d).map_err(|e| format!("dossier temporaire impossible à créer : {e}"))?;
        Ok(Tmp(d))
    }
    pub fn f(&self, nom: &str) -> PathBuf {
        self.0.join(nom)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn duree(s: f64) -> String {
    if s < 10.0 {
        format!("{s:.1} s").replace('.', ",")
    } else if s < 60.0 {
        format!("{} s", s as u64)
    } else {
        format!("{} min {:02} s", s as u64 / 60, s as u64 % 60)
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

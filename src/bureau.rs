use crate::moteur::{self, ext, fin_de, Res, Tmp};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const LIEN_ONLYOFFICE: &str = "https://www.onlyoffice.com/fr/download-desktop";
pub const DOCUMENTS: [&str; 15] = ["docx", "doc", "txt", "odt", "rtf", "xlsx", "xls", "ods", "csv", "pptx", "ppt", "odp", "html", "epub", "md"];
const DELAI: Duration = Duration::from_secs(600);

fn programmes() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect()
}

pub enum OnlyOffice {
    Pret(PathBuf, PathBuf),
    JamaisOuvert,
    Absent,
}

pub fn onlyoffice() -> OnlyOffice {
    let Some(exe) = programmes().iter().map(|d| d.join(r"ONLYOFFICE\DesktopEditors\converter\x2t.exe")).find(|p| p.is_file()) else { return OnlyOffice::Absent };
    let polices = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"ONLYOFFICE\DesktopEditors\data\fonts")).filter(|d| d.join("AllFonts.js").is_file());
    polices.map_or(OnlyOffice::JamaisOuvert, |d| OnlyOffice::Pret(exe, d))
}

fn echapper(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn convertir(src: &Path, dst: &Path, cb: &dyn Fn(f32)) -> Res<PathBuf> {
    let (exe, polices) = match onlyoffice() {
        OnlyOffice::Pret(e, p) => (e, p),
        OnlyOffice::JamaisOuvert => return Err("Ouvrez OnlyOffice une première fois, puis recommencez : il doit préparer ses polices.".into()),
        OnlyOffice::Absent => return Err("Cette conversion a besoin d'OnlyOffice, gratuit, qui n'est pas installé sur cet ordinateur.".into()),
    };
    cb(0.2);
    let tmp = Tmp::nouveau()?;
    let mut entree = src.to_path_buf();
    if ext(src) == "txt" {
        let texte = std::fs::read(src).map_err(|e| format!("lecture impossible : {e}"))?;
        let texte = String::from_utf8(texte).unwrap_or_else(|e| e.into_bytes().iter().map(|o| *o as char).collect());
        let corps: String = texte.lines().map(|l| format!("<p style=\"margin:0\">{}</p>", if l.trim().is_empty() { "&nbsp;".into() } else { echapper(l) })).collect();
        entree = tmp.f("texte.html");
        std::fs::write(&entree, format!("<!doctype html><html><head><meta charset=\"utf-8\"></head><body>{corps}</body></html>")).map_err(|e| e.to_string())?;
    }
    let travail = tmp.f("conversion");
    std::fs::create_dir_all(&travail).map_err(|e| e.to_string())?;
    let sortie = tmp.f(&format!("sortie.{}", ext(dst)));
    let balise = |n: &str, p: &Path| format!("<{n}>{}</{n}>", echapper(&p.display().to_string()));
    let reglages = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><TaskQueueDataConvert xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">{}{}{}{}{}<m_bIsNoBase64>true</m_bIsNoBase64></TaskQueueDataConvert>",
        balise("m_sFileFrom", &entree),
        balise("m_sFileTo", &sortie),
        balise("m_sAllFontsPath", &polices.join("AllFonts.js")),
        balise("m_sFontDir", &polices),
        balise("m_sTempDir", &travail),
    );
    let params = tmp.f("params.xml");
    std::fs::write(&params, reglages).map_err(|e| e.to_string())?;
    cb(0.4);
    let r = moteur::lancer(Command::new(exe).arg(&params), DELAI, |_| {})?;
    if r.expire {
        return Err("conversion trop longue, abandonnée".into());
    }
    if r.code != Some(0) || !sortie.is_file() {
        return Err(format!("OnlyOffice n'a pas réussi à convertir ce fichier (code {}). {}", r.code.unwrap_or(-1), fin_de(&r.stderr)).into());
    }
    std::fs::copy(&sortie, dst).map_err(|e| format!("écriture impossible : {e}"))?;
    cb(1.0);
    Ok(dst.to_path_buf())
}

pub fn navigateur() -> Option<PathBuf> {
    let connus = [r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe"];
    connus.iter().flat_map(|c| programmes().into_iter().map(move |d| d.join(c))).find(|p| p.is_file()).or_else(|| {
        let versions = programmes().into_iter().filter_map(|d| d.join(r"Microsoft\EdgeCore").read_dir().ok()).flatten().flatten();
        versions.map(|v| v.path().join("msedge.exe")).filter(|p| p.is_file()).max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
    })
}

pub fn adresse(saisie: &str) -> Option<String> {
    let s = saisie.trim();
    let complet = if s.contains("://") { s.to_string() } else { format!("https://{s}") };
    let reste = complet.strip_prefix("https://").or_else(|| complet.strip_prefix("http://"))?;
    let hote = reste.split(['/', '?', '#']).next().unwrap_or("");
    (!hote.is_empty() && (hote.contains('.') || hote.starts_with("localhost")) && !complet.contains(char::is_whitespace) && !complet.contains('"')).then_some(complet)
}

pub fn page_web(url: &str, dst: &Path, cb: &dyn Fn(f32)) -> Res<PathBuf> {
    let url = adresse(url).ok_or("Cette adresse n'est pas valable. Exemple : https://fr.wikipedia.org")?;
    let exe = navigateur().ok_or("Il faut Edge ou Chrome pour enregistrer une page web.")?;
    cb(0.2);
    let tmp = Tmp::nouveau()?;
    let sortie = tmp.f("page.pdf");
    let mut cmd = Command::new(exe);
    cmd.args(["--headless", "--disable-gpu", "--no-first-run", "--no-pdf-header-footer", "--virtual-time-budget=8000"]);
    cmd.arg(format!("--user-data-dir={}", tmp.f("profil").display())).arg(format!("--print-to-pdf={}", sortie.display())).arg(&url);
    let r = moteur::lancer(&mut cmd, Duration::from_secs(90), |_| {})?;
    if !sortie.metadata().is_ok_and(|m| m.len() > 0) {
        return Err(if r.expire { "La page met trop de temps à répondre." } else { "La page n'a pas pu être enregistrée. Vérifiez l'adresse et la connexion." }.into());
    }
    std::fs::copy(&sortie, dst).map_err(|e| format!("écriture impossible : {e}"))?;
    cb(1.0);
    Ok(dst.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_locale() {
        if navigateur().is_none() {
            return;
        }
        let ecoute = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", ecoute.local_addr().unwrap());
        std::thread::spawn(move || {
            for c in ecoute.incoming().flatten() {
                use std::io::{Read, Write};
                let mut c = c;
                let _ = c.read(&mut [0; 2048]);
                let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 16\r\nConnection: close\r\n\r\n<h1>Bonjour</h1>");
            }
        });
        let t = Tmp::nouveau().unwrap();
        let dst = t.f("page.pdf");
        page_web(&url, &dst, &|_| {}).unwrap();
        assert!(std::fs::read(&dst).unwrap().starts_with(b"%PDF"));
    }

    #[test]
    fn adresses() {
        assert_eq!(adresse("exemple.fr/a"), Some("https://exemple.fr/a".into()));
        assert_eq!(adresse(" http://localhost:80 "), Some("http://localhost:80".into()));
        for non in ["", "bonjour", "file:///C:/x.txt", "https://", "a.fr --flag", "javascript://a.b"] {
            assert_eq!(adresse(non), None, "{non}");
        }
    }
}

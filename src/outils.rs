//! Les petits outils sans média : QR code, mots de passe, empreintes de fichier.
use crate::moteur::{stop, Res};
use sha2::Digest;
use std::io::Read;
use std::path::Path;

// ------------------------------------------------------------------ QR code
/// Les cases d'un QR code : (côté en cases, cases sombres ligne par ligne).
pub struct Qr {
    pub cote: usize,
    pub cases: Vec<bool>,
}

/// Correction d'erreurs « M » (15 % du code peut être abîmé) : le réglage courant, lisible
/// même imprimé petit, sans grossir le code inutilement.
pub fn qr(texte: &str) -> Result<Qr, String> {
    if texte.is_empty() {
        return Err("Écrivez quelque chose à mettre dans le QR code.".into());
    }
    let code = qrcode::QrCode::with_error_correction_level(texte.as_bytes(), qrcode::EcLevel::M)
        .map_err(|_| "Texte trop long pour un QR code (environ 2 300 caractères au plus).".to_string())?;
    Ok(Qr { cote: code.width(), cases: code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect() })
}

/// Marge blanche autour du code, en cases : la norme en demande 4 pour que les téléphones
/// trouvent les bords.
pub const MARGE_QR: usize = 4;

impl Qr {
    /// Image carrée d'au moins `cote_px` pixels : chaque case fait un nombre ENTIER de pixels
    /// (des cases de largeurs inégales se lisent mal), la taille est donc arrondie au-dessus.
    pub fn image(&self, cote_px: u32, sombre: [u8; 3], clair: [u8; 3]) -> image::RgbImage {
        let total = self.cote + 2 * MARGE_QR;
        let k = (cote_px as usize).div_ceil(total).max(1);
        image::RgbImage::from_fn((total * k) as u32, (total * k) as u32, |x, y| {
            let (cx, cy) = (x as usize / k, y as usize / k);
            let dedans = (MARGE_QR..MARGE_QR + self.cote).contains(&cx) && (MARGE_QR..MARGE_QR + self.cote).contains(&cy);
            image::Rgb(if dedans && self.cases[(cy - MARGE_QR) * self.cote + cx - MARGE_QR] { sombre } else { clair })
        })
    }

    /// Le même code en SVG : net à n'importe quelle taille d'impression.
    pub fn svg(&self, sombre: [u8; 3], clair: [u8; 3]) -> String {
        let total = self.cote + 2 * MARGE_QR;
        let hex = |c: [u8; 3]| format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
        let mut chemin = String::new();
        for y in 0..self.cote {
            let mut x = 0;
            while x < self.cote {
                if !self.cases[y * self.cote + x] {
                    x += 1;
                    continue;
                }
                let debut = x; // une suite de cases sombres = un seul rectangle
                while x < self.cote && self.cases[y * self.cote + x] {
                    x += 1;
                }
                chemin += &format!("M{} {}h{}v1h-{}z", debut + MARGE_QR, y + MARGE_QR, x - debut, x - debut);
            }
        }
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total} {total}\" width=\"{0}\" height=\"{0}\" shape-rendering=\"crispEdges\">\n  <rect width=\"{total}\" height=\"{total}\" fill=\"{1}\"/>\n  <path d=\"{chemin}\" fill=\"{2}\"/>\n</svg>\n",
            total * 10,
            hex(clair),
            hex(sombre)
        )
    }
}

/// Texte d'un QR code Wi-Fi (format reconnu par iOS et Android). `\ ; , : "` sont échappés,
/// sinon un mot de passe qui en contient coupe le code en deux.
pub fn wifi(nom: &str, mot_de_passe: &str, ouvert: bool) -> String {
    let e = |s: &str| s.chars().flat_map(|c| if r#"\;,:""#.contains(c) { vec!['\\', c] } else { vec![c] }).collect::<String>();
    if ouvert || mot_de_passe.is_empty() {
        format!("WIFI:T:nopass;S:{};;", e(nom))
    } else {
        format!("WIFI:T:WPA;S:{};P:{};;", e(nom), e(mot_de_passe))
    }
}

// ------------------------------------------------------------------ mots de passe
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Recette {
    pub longueur: usize,
    pub minuscules: bool,
    pub majuscules: bool,
    pub chiffres: bool,
    pub symboles: bool,
    /// retire 0 O o 1 l I : ceux qu'on confond en recopiant à la main
    pub sans_ambigus: bool,
}

const AMBIGUS: &str = "0Oo1lI";

impl Recette {
    fn classes(&self) -> Vec<Vec<char>> {
        let garde = |s: &str| s.chars().filter(|c| !self.sans_ambigus || !AMBIGUS.contains(*c)).collect::<Vec<char>>();
        [(self.minuscules, "abcdefghijklmnopqrstuvwxyz"), (self.majuscules, "ABCDEFGHIJKLMNOPQRSTUVWXYZ"), (self.chiffres, "0123456789"), (self.symboles, "!@#$%&*+-=?_")]
            .into_iter()
            .filter(|(pris, _)| *pris)
            .map(|(_, s)| garde(s))
            .collect()
    }

    /// Bits d'entropie : longueur × log2(taille de l'alphabet).
    pub fn entropie(&self) -> f64 {
        let n: usize = self.classes().iter().map(Vec::len).sum();
        if n == 0 {
            0.0
        } else {
            self.longueur as f64 * (n as f64).log2()
        }
    }

    /// Tire un mot de passe avec le générateur aléatoire du système (celui de la cryptographie).
    /// Chaque famille cochée y figure au moins une fois : on retire tant que ce n'est pas le cas,
    /// ce qui ne biaise pas le tirage parmi les mots de passe valides.
    pub fn tirer(&self) -> Result<String, String> {
        let classes = self.classes();
        if classes.is_empty() {
            return Err("Cochez au moins une famille de caractères.".into());
        }
        if self.longueur < classes.len() {
            return Err("Longueur trop courte pour contenir chaque famille cochée.".into());
        }
        let alphabet: Vec<char> = classes.concat();
        // tirage sans biais : un octet qui tomberait dans le reste de 256 / n est rejeté
        let limite = 256 - 256 % alphabet.len();
        loop {
            let mut mot = String::with_capacity(self.longueur);
            while mot.chars().count() < self.longueur {
                let mut octets = [0u8; 64];
                getrandom::fill(&mut octets).map_err(|e| format!("générateur aléatoire du système indisponible : {e}"))?;
                mot.extend(octets.iter().filter(|o| (**o as usize) < limite).map(|o| alphabet[*o as usize % alphabet.len()]).take(self.longueur - mot.chars().count()));
            }
            if classes.iter().all(|c| mot.chars().any(|l| c.contains(&l))) {
                return Ok(mot);
            }
        }
    }
}

/// Ce que vaut une entropie, en un mot.
pub fn solidite(bits: f64) -> &'static str {
    match bits as u32 {
        0..=39 => "faible",
        40..=59 => "moyen",
        60..=89 => "solide",
        _ => "très solide",
    }
}

// ------------------------------------------------------------------ empreintes
#[derive(Clone, Debug, PartialEq)]
pub struct Empreintes {
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
    pub taille: u64,
}

fn hexa(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

/// Les trois empreintes d'un fichier en une seule lecture, annulable (un film de 20 Go).
pub fn empreintes(p: &Path, progress: &dyn Fn(f32)) -> Res<Empreintes> {
    let mut f = std::fs::File::open(p).map_err(|e| format!("lecture impossible : {e}"))?;
    let total = f.metadata().map_or(0, |m| m.len());
    let (mut a, mut b, mut c) = (md5::Md5::new(), sha1::Sha1::new(), sha2::Sha256::new());
    let (mut tampon, mut lu) = (vec![0u8; 1 << 20], 0u64);
    loop {
        stop()?;
        let n = f.read(&mut tampon).map_err(|e| format!("lecture impossible : {e}"))?;
        if n == 0 {
            break;
        }
        a.update(&tampon[..n]);
        b.update(&tampon[..n]);
        c.update(&tampon[..n]);
        lu += n as u64;
        progress((lu as f64 / total.max(1) as f64) as f32);
    }
    progress(1.0);
    Ok(Empreintes { md5: hexa(&a.finalize()), sha1: hexa(&b.finalize()), sha256: hexa(&c.finalize()), taille: lu })
}

impl Empreintes {
    /// À laquelle des trois l'empreinte collée correspond-elle ? Espaces, tirets et casse ignorés
    /// (les sites les présentent de toutes les façons).
    pub fn compare(&self, attendue: &str) -> Option<&'static str> {
        let a: String = attendue.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
        [("MD5", &self.md5), ("SHA-1", &self.sha1), ("SHA-256", &self.sha256)].into_iter().find(|(_, e)| **e == a).map(|(n, _)| n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_code() {
        let q = qr("https://dunandchatellet.fr").unwrap();
        assert_eq!(q.cote, 25); // version 2 : 26 caractères en correction M
        // les trois repères de coin : case sombre aux angles haut-gauche, haut-droit, bas-gauche
        assert!(q.cases[0] && q.cases[q.cote - 1] && q.cases[q.cote * (q.cote - 1)]);
        let im = q.image(300, [0, 0, 0], [255, 255, 255]);
        assert_eq!(im.width(), 330); // 33 cases × 10 px : arrondi au-dessus de 300, cases entières
        assert_eq!(im.get_pixel(5, 5).0, [255, 255, 255]); // marge
        assert_eq!(im.get_pixel(45, 45).0, [0, 0, 0]); // première case du repère
        let s = q.svg([107, 42, 143], [255, 255, 255]);
        assert!(s.contains("viewBox=\"0 0 33 33\"") && s.contains("fill=\"#6B2A8F\"") && s.contains("M4 4h7v1h-7z"));
        assert!(qr("").is_err() && qr(&"x".repeat(5000)).is_err());
        assert_eq!(wifi("Ma;Box", "a:b\\c", false), "WIFI:T:WPA;S:Ma\\;Box;P:a\\:b\\\\c;;");
        assert_eq!(wifi("Invités", "", false), "WIFI:T:nopass;S:Invités;;");
    }

    #[test]
    fn mots_de_passe() {
        let r = Recette { longueur: 20, minuscules: true, majuscules: true, chiffres: true, symboles: true, sans_ambigus: true };
        let mut vus = std::collections::HashSet::new();
        for _ in 0..200 {
            let m = r.tirer().unwrap();
            assert_eq!(m.chars().count(), 20);
            assert!(m.chars().any(|c| c.is_ascii_lowercase()) && m.chars().any(|c| c.is_ascii_uppercase()) && m.chars().any(|c| c.is_ascii_digit()) && m.chars().any(|c| "!@#$%&*+-=?_".contains(c)));
            assert!(!m.chars().any(|c| AMBIGUS.contains(c)), "{m}");
            vus.insert(m);
        }
        assert_eq!(vus.len(), 200, "deux tirages identiques : le hasard n'en est pas");
        // 4 chiffres : 4 × log2(10) = 13,3 bits
        let pin = Recette { longueur: 4, minuscules: false, majuscules: false, chiffres: true, symboles: false, sans_ambigus: false };
        assert!((pin.entropie() - 13.29).abs() < 0.01 && solidite(pin.entropie()) == "faible");
        assert!(pin.tirer().unwrap().chars().all(|c| c.is_ascii_digit()));
        assert!(solidite(r.entropie()) == "très solide");
        assert!(Recette { chiffres: false, ..pin }.tirer().is_err());
        assert!(Recette { longueur: 2, ..r }.tirer().is_err());
    }

    #[test]
    fn empreintes_connues() {
        let p = std::env::temp_dir().join(format!("wb_empreinte_{}.txt", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        let e = empreintes(&p, &|_| {}).unwrap();
        // valeurs de référence publiées pour « abc »
        assert_eq!(e.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(e.sha1, "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(e.sha256, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(e.taille, 3);
        assert_eq!(e.compare("BA7816BF 8F01CFEA 414140DE 5DAE2223 B00361A3 96177A9C B410FF61 F20015AD"), Some("SHA-256"));
        assert_eq!(e.compare("a9993e36-4706816a-ba3e2571-7850c26c-9cd0d89d"), Some("SHA-1"));
        assert_eq!(e.compare("900150983cd24fb0d6963f7d28e17f73"), None);
        std::fs::remove_file(&p).unwrap();
    }
}

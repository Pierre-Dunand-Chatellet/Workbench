use crate::calque::{self, Calque, Encre, Fusion, Rvb};
use crate::moteur::{self, ext, fin_de, libre, stop, Erreur, Res, Tmp};
use crate::pdfium::{self, Doc, Mot};
use crate::{convert, ocr};
use image::RgbaImage;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

pub type Avance<'a> = &'a dyn Fn(f32);
pub const A4: (f32, f32) = (595.28, 841.89);
pub const MM: f32 = 72.0 / 25.4;
const BLANC: Rvb = [255, 255, 255];

macro_rules! args {
    ($($a:expr),* $(,)?) => { vec![$($a.to_string()),*] };
}
fn ch(p: &Path) -> String {
    p.display().to_string()
}
fn msg(e: impl std::fmt::Display) -> Erreur {
    Erreur::Msg(e.to_string())
}

fn qpdf(args: Vec<String>) -> Res<Vec<u8>> {
    if args.iter().any(|a| a.contains(['\n', '\r'])) {
        return Err("retour à la ligne interdit ici".into());
    }
    let r = moteur::lancer_avec(Command::new(pdfium::dossier().join("qpdf.exe")).arg("@-"), Some(args.join("\n")), Duration::from_secs(1800), |_| {})?;
    match r.code {
        Some(0 | 3) => Ok(r.stdout),
        _ => {
            let detail = fin_de(&r.stderr);
            Err(if detail.contains("invalid password") { pdfium::MDP_REQUIS.into() } else { Erreur::Msg(format!("le PDF n'a pas pu être traité : {}", detail.lines().last().unwrap_or("erreur inconnue"))) })
        }
    }
}

struct Objets {
    table: Map<String, Value>,
    racine: Value,
    suivant: u64,
}
impl Objets {
    fn lire(p: &Path) -> Res<Objets> {
        let sortie = qpdf(args!["--json=2", "--json-key=qpdf", "--json-key=pages", "--json-key=outlines", "--json-key=acroform", ch(p)])?;
        let mut racine: Value = serde_json::from_slice(&sortie).map_err(|e| msg(format!("structure illisible : {e}")))?;
        let suivant = racine["qpdf"][0]["maxobjectid"].as_u64().unwrap_or(0) + 1;
        let table = match racine["qpdf"][1].take() {
            Value::Object(t) => t,
            _ => return Err("structure illisible".into()),
        };
        Ok(Objets { table, racine, suivant })
    }
    fn de<'a>(&'a self, v: &'a Value) -> &'a Value {
        let mut v = v;
        for _ in 0..20 {
            let Some(o) = v.as_str().filter(|s| s.ends_with(" R")).and_then(|s| self.table.get(&format!("obj:{s}"))) else { return v };
            v = o.get("value").unwrap_or_else(|| &o["stream"]["dict"]);
        }
        v
    }
    fn obj(&self, r: &str) -> Value {
        self.de(&json!(r)).clone()
    }
    fn trailer(&self) -> &Value {
        &self.table["trailer"]["value"]
    }
    fn catalogue(&self) -> (String, Value) {
        let r = self.trailer()["/Root"].as_str().unwrap_or_default().to_string();
        let v = self.obj(&r);
        (r, v)
    }
    fn pages(&self) -> Vec<String> {
        self.racine["pages"].as_array().into_iter().flatten().filter_map(|p| p["object"].as_str().map(String::from)).collect()
    }
    fn herite(&self, page: &Value, cle: &str) -> Value {
        let mut v = page.clone();
        for _ in 0..50 {
            if !v[cle].is_null() {
                return self.de(&v[cle]).clone();
            }
            v = self.de(&v["/Parent"]).clone();
        }
        Value::Null
    }
    fn boite(&self, page: &Value) -> [f32; 4] {
        let lire = |v: Value| -> Option<[f32; 4]> {
            let n: Vec<f32> = v.as_array()?.iter().filter_map(|x| self.de(x).as_f64()).map(|x| x as f32).collect();
            (n.len() == 4).then(|| [n[0].min(n[2]), n[1].min(n[3]), n[0].max(n[2]), n[1].max(n[3])])
        };
        let media = lire(self.herite(page, "/MediaBox")).unwrap_or([0.0, 0.0, A4.0, A4.1]);
        lire(self.herite(page, "/CropBox")).map_or(media, |c| [c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])])
    }
    fn neuf(&mut self) -> String {
        self.suivant += 1;
        format!("{} 0 R", self.suivant - 1)
    }
}

#[derive(Default)]
struct Changements(Map<String, Value>);
impl Changements {
    fn valeur(&mut self, r: &str, v: Value) {
        self.0.insert(format!("obj:{r}"), json!({ "value": v }));
    }
    fn appliquer(self, src: &Path, dst: &Path) -> Res<()> {
        let tmp = Tmp::nouveau()?;
        let f = tmp.f("changements.json");
        let j = json!({ "qpdf": [{ "jsonversion": 2, "pdfversion": "1.7", "pushedinheritedpageresources": false, "calledgetallpages": false, "maxobjectid": 1 }, self.0] });
        std::fs::write(&f, serde_json::to_vec(&j).map_err(msg)?).map_err(msg)?;
        qpdf(args![ch(src), format!("--update-from-json={}", ch(&f)), ch(dst)]).map(drop)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Feuille {
    pub fichier: PathBuf,
    pub page: usize,
    pub tour: i32,
}

pub fn assembler(feuilles: &[Feuille], principal: Option<&Path>, dst: &Path) -> Res<()> {
    if feuilles.is_empty() {
        return Err("il ne resterait aucune page".into());
    }
    let mut a = match principal {
        Some(p) => args![ch(p)],
        None => args!["--empty"],
    };
    a.push("--pages".into());
    for bloc in feuilles.chunk_by(|x, y| x.fichier == y.fichier) {
        a.push(ch(&bloc[0].fichier));
        a.push(bloc.iter().map(|f| (f.page + 1).to_string()).collect::<Vec<_>>().join(","));
    }
    a.push("--".into());
    for tour in [90, 180, 270] {
        let pages: Vec<String> = feuilles.iter().enumerate().filter(|(_, f)| f.tour.rem_euclid(360) == tour).map(|(i, _)| (i + 1).to_string()).collect();
        if !pages.is_empty() {
            a.push(format!("--rotate=+{tour}:{}", pages.join(",")));
        }
    }
    a.push(ch(dst));
    qpdf(a).map(drop)
}

fn toutes(p: &Path, n: usize) -> Vec<Feuille> {
    (0..n).map(|page| Feuille { fichier: p.to_path_buf(), page, tour: 0 }).collect()
}

pub fn lire_pages(saisie: &str, n: usize) -> Result<Vec<Vec<usize>>, String> {
    let mut v = Vec::new();
    for morceau in saisie.split([',', ';']).map(str::trim).filter(|m| !m.is_empty()) {
        let nombre = |s: &str| s.trim().parse::<usize>().ok().filter(|x| (1..=n).contains(x)).ok_or(format!("« {morceau} » : il faut des pages entre 1 et {n}"));
        v.push(match morceau.split_once('-') {
            Some((a, b)) => {
                let (a, b) = (nombre(a)?, nombre(b)?);
                if a <= b {
                    (a - 1..b).collect()
                } else {
                    (b - 1..a).rev().collect()
                }
            }
            None => vec![nombre(morceau)? - 1],
        });
    }
    if v.is_empty() {
        Err("Écrivez des pages, par exemple 1-3, 5".into())
    } else {
        Ok(v)
    }
}

pub fn diviser(src: &Path, parts: &[Vec<usize>], dossier: &Path, nom: &str, cb: Avance) -> Res<Vec<PathBuf>> {
    let mut faits = Vec::new();
    for (i, pages) in parts.iter().enumerate() {
        cb(i as f32 / parts.len() as f32);
        let suite = pages.windows(2).all(|w| w[1] == w[0] + 1);
        let titre = match pages[..] {
            [p] => format!("page {}", p + 1),
            _ if suite => format!("pages {}-{}", pages[0] + 1, pages[pages.len() - 1] + 1),
            _ => format!("partie {}", i + 1),
        };
        let dst = libre(&dossier.join(format!("{nom} {titre}.pdf")));
        let f: Vec<Feuille> = pages.iter().map(|p| Feuille { fichier: src.to_path_buf(), page: *p, tour: 0 }).collect();
        assembler(&f, Some(src), &dst)?;
        faits.push(dst);
    }
    Ok(faits)
}

pub fn fusionner(fichiers: &[PathBuf], a4: bool, dst: &Path, cb: Avance) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let mut feuilles = Vec::new();
    for (i, f) in fichiers.iter().enumerate() {
        stop()?;
        cb(i as f32 / fichiers.len() as f32 * 0.8);
        let local = tmp.f(&format!("{i}.pdf"));
        let source = if ext(f) == "pdf" {
            f.clone()
        } else if convert::genre(f) == Some(convert::Genre::Image) {
            images_en_pdf(&[f.clone()], a4, &local, &|_| {})?;
            local
        } else {
            crate::bureau::convertir(f, &local, &|_| {})?
        };
        let d = Doc::ouvrir(&source, "").map_err(|e| match e {
            Erreur::Annule => Erreur::Annule,
            e => msg(format!("« {} » : {e}", moteur::nom(f))),
        })?;
        feuilles.extend(toutes(&source, d.tailles.len()));
    }
    assembler(&feuilles, None, dst)
}

fn ecrire_calque(c: &Calque, p: &Path) -> Res<()> {
    std::fs::write(p, c.octets()).map_err(|e| msg(format!("écriture impossible : {e}")))
}

fn sans_trimbox(src: &Path, tmp: &Tmp) -> Res<PathBuf> {
    let o = Objets::lire(src)?;
    let mut c = Changements::default();
    for r in o.pages() {
        let mut p = o.obj(&r);
        if p.as_object_mut().is_some_and(|m| m.remove("/TrimBox").is_some()) {
            c.valeur(&r, p);
        }
    }
    if c.0.is_empty() {
        return Ok(src.to_path_buf());
    }
    let net = tmp.f("sans_trimbox.pdf");
    c.appliquer(src, &net)?;
    Ok(net)
}

fn superposer_calques(src: &Path, dessous: Option<&Calque>, dessus: Option<&Calque>, dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let mut a = args![ch(&sans_trimbox(src, &tmp)?)];
    for (c, option, nom) in [(dessous, "--underlay", "dessous.pdf"), (dessus, "--overlay", "dessus.pdf")] {
        if let Some(c) = c {
            ecrire_calque(c, &tmp.f(nom))?;
            a.extend(args![option, ch(&tmp.f(nom)), "--"]);
        }
    }
    a.push(ch(dst));
    qpdf(a).map(drop)
}

pub fn superposer(src: &Path, autre: &Path, dessous: bool, repeter: bool, dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let mut a = args![ch(&sans_trimbox(src, &tmp)?), if dessous { "--underlay" } else { "--overlay" }, ch(autre)];
    if repeter {
        a.extend(args!["--from=1", "--repeat=1"]);
    }
    a.extend(args!["--", ch(dst)]);
    qpdf(a).map(drop)
}

fn annotations_fondues(src: &Path, tmp: &Tmp) -> Res<PathBuf> {
    let f = tmp.f("fondu.pdf");
    qpdf(args!["--generate-appearances", "--flatten-annotations=all", ch(src), ch(&f)])?;
    Ok(f)
}

pub fn par_feuille(src: &Path, par: usize, dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let (colonnes, rangees, couchee) = match par {
        2 => (2, 1, true),
        4 => (2, 2, false),
        6 => (3, 2, true),
        8 => (4, 2, true),
        9 => (3, 3, false),
        _ => (4, 4, false),
    };
    let d = Doc::ouvrir(&annotations_fondues(src, &tmp)?, "")?;
    let paysage = d.tailles[0].0 > d.tailles[0].1;
    let (l, h) = if couchee != paysage { (A4.1, A4.0) } else { A4 };
    let (colonnes, rangees) = if paysage { (rangees, colonnes) } else { (colonnes, rangees) };
    d.tuiler(l, h, colonnes, rangees, dst)
}

pub fn ordre_livret(n: usize) -> Vec<Option<usize>> {
    let total = n.div_ceil(4) * 4;
    let p = |i: usize| (i < n).then_some(i);
    (0..total / 2).flat_map(|f| if f % 2 == 0 { [p(total - 1 - f), p(f)] } else { [p(f), p(total - 1 - f)] }).collect()
}

fn avec_blanches(src: &Path, ordre: &[Option<usize>], tmp: &Tmp) -> Res<Doc> {
    let (blanc, ordonne) = (tmp.f("blanc.pdf"), tmp.f("ordre.pdf"));
    let mut vide = Calque::default();
    vide.page(A4.0, A4.1);
    ecrire_calque(&vide, &blanc)?;
    let f: Vec<Feuille> = ordre.iter().map(|p| Feuille { fichier: if p.is_some() { src.to_path_buf() } else { blanc.clone() }, page: p.unwrap_or(0), tour: 0 }).collect();
    assembler(&f, None, &ordonne)?;
    Doc::ouvrir(&ordonne, "")
}

pub fn livret(src: &Path, dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let fondu = annotations_fondues(src, &tmp)?;
    let n = Doc::ouvrir(&fondu, "")?.tailles.len();
    avec_blanches(&fondu, &ordre_livret(n), &tmp)?.tuiler(A4.1, A4.0, 2, 1, dst)
}

fn mettre_a_la_taille(src: &Path, (l, h): (f32, f32), dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let n = Doc::ouvrir(src, "")?.tailles.len();
    let ordre: Vec<Option<usize>> = (0..n).flat_map(|i| [Some(i), None]).collect();
    let double = tmp.f("double.pdf");
    avec_blanches(src, &ordre, &tmp)?.tuiler(l, h * 2.0, 1, 2, &double)?;
    boites(&double, dst, true, |_, _| [0.0, h, l, h * 2.0])
}

fn boites(src: &Path, dst: &Path, media: bool, boite: impl Fn(usize, [f32; 4]) -> [f32; 4]) -> Res<()> {
    let o = Objets::lire(src)?;
    let mut c = Changements::default();
    for (i, r) in o.pages().iter().enumerate() {
        let mut p = o.obj(r);
        let b = json!(boite(i, o.boite(&p)));
        let d = p.as_object_mut().ok_or("page illisible")?;
        for cle in ["/TrimBox", "/ArtBox", "/BleedBox"] {
            d.remove(cle);
        }
        if media {
            d.insert("/MediaBox".into(), b.clone());
        }
        d.insert("/CropBox".into(), b);
        c.valeur(r, p);
    }
    c.appliquer(src, dst)
}

pub fn affiche(src: &Path, colonnes: usize, rangees: usize, dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let fondu = annotations_fondues(src, &tmp)?;
    let d = Doc::ouvrir(&fondu, "")?;
    let (l, h) = if d.tailles[0].0 > d.tailles[0].1 { (A4.1, A4.0) } else { A4 };
    let (grand, copies) = (tmp.f("grand.pdf"), tmp.f("copies.pdf"));
    mettre_a_la_taille(&fondu, (l * colonnes as f32, h * rangees as f32), &grand)?;
    let par_page = colonnes * rangees;
    let f: Vec<Feuille> = (0..d.tailles.len() * par_page).map(|i| Feuille { fichier: grand.clone(), page: i / par_page, tour: 0 }).collect();
    assembler(&f, None, &copies)?;
    boites(&copies, dst, true, |i, _| {
        let (c, r) = ((i % par_page % colonnes) as f32, (rangees - 1 - i % par_page / colonnes) as f32);
        let bas = h * rangees as f32;
        [c * l, bas + r * h, (c + 1.0) * l, bas + (r + 1.0) * h]
    })
}

fn rotation_fondue(src: &Path, tmp: &Tmp) -> Res<PathBuf> {
    let f = tmp.f("droit.pdf");
    qpdf(args!["--flatten-rotation", ch(src), ch(&f)])?;
    Ok(f)
}

pub fn couper_en_deux(src: &Path, vertical: bool, dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let droit = rotation_fondue(src, &tmp)?;
    let n = Doc::ouvrir(&droit, "")?.tailles.len();
    let double = tmp.f("double.pdf");
    let f: Vec<Feuille> = (0..n * 2).map(|i| Feuille { fichier: droit.clone(), page: i / 2, tour: 0 }).collect();
    assembler(&f, None, &double)?;
    boites(&double, dst, false, |i, [x0, y0, x1, y1]| {
        let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        match (vertical, i % 2 == 0) {
            (true, true) => [x0, y0, mx, y1],
            (true, false) => [mx, y0, x1, y1],
            (false, true) => [x0, my, x1, y1],
            (false, false) => [x0, y0, x1, my],
        }
    })
}

pub fn recadrer(src: &Path, marges: &[[f32; 4]], dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    boites(&rotation_fondue(src, &tmp)?, dst, false, |i, [x0, y0, x1, y1]| {
        let [g, h, d, b] = marges[i.min(marges.len() - 1)];
        let (g, d) = if g + d < (x1 - x0) - 10.0 { (g, d) } else { (0.0, 0.0) };
        let (h, b) = if h + b < (y1 - y0) - 10.0 { (h, b) } else { (0.0, 0.0) };
        [x0 + g, y0 + b, x1 - d, y1 - h]
    })
}

pub fn marges_blanches(d: &Doc, page: usize) -> Res<[f32; 4]> {
    let im = d.rendre(page, 1.0)?;
    let (l, h) = d.tailles[page];
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in im.enumerate_pixels() {
        if p.0[..3].iter().any(|v| *v < 245) {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
        }
    }
    if x0 == u32::MAX {
        return Ok([0.0; 4]);
    }
    Ok([x0 as f32 - 8.0, y0 as f32 - 8.0, l - x1 as f32 - 8.0, h - y1 as f32 - 8.0].map(|m| m.max(0.0)))
}

pub fn format_de_page(src: &Path, (l, h): (f32, f32), dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let fondu = annotations_fondues(src, &tmp)?;
    let d = Doc::ouvrir(&fondu, "")?;
    let (debout, couche) = (tmp.f("debout.pdf"), tmp.f("couche.pdf"));
    mettre_a_la_taille(&fondu, (l, h), &debout)?;
    mettre_a_la_taille(&fondu, (h, l), &couche)?;
    let f: Vec<Feuille> = d.tailles.iter().enumerate().map(|(i, t)| Feuille { fichier: if t.0 > t.1 { couche.clone() } else { debout.clone() }, page: i, tour: 0 }).collect();
    assembler(&f, None, dst)
}

#[derive(Clone)]
pub enum Marque {
    Texte(String),
    Image(Arc<RgbaImage>),
}
#[derive(Clone)]
pub struct Filigrane {
    pub marque: Marque,
    pub angle: f32,
    pub taille: f32,
    pub opacite: f32,
    pub couleur: Rvb,
    pub dessous: bool,
}

pub fn filigrane(src: &Path, f: &Filigrane, dst: &Path) -> Res<()> {
    let d = Doc::ouvrir(src, "")?;
    let mut c = Calque::default();
    let (image, rapport) = match &f.marque {
        Marque::Image(im) => {
            let mut pale = (**im).clone();
            pale.pixels_mut().for_each(|p| p[3] = (p[3] as f32 * f.opacite) as u8);
            (Some(c.image_rvba(&pale)), im.height() as f32 / im.width() as f32)
        }
        Marque::Texte(_) => (None, 0.0),
    };
    for (l, h) in &d.tailles {
        c.page(*l, *h);
        let voulue = l.min(*h) * f.taille;
        match (&f.marque, image) {
            (Marque::Texte(s), _) => {
                let corps = voulue / calque::largeur(s, 1.0).max(0.1);
                let (sin, cos) = f.angle.to_radians().sin_cos();
                let (dx, dy) = (voulue / 2.0, corps * 0.35);
                let (x, y) = (l / 2.0 - dx * cos + dy * sin, h / 2.0 + dx * sin + dy * cos);
                c.texte(x, y, corps, f.angle, Encre { couleur: f.couleur, opacite: f.opacite, fusion: Fusion::Normale }, true, s);
            }
            (_, Some(im)) => c.poser(im, (l - voulue) / 2.0, (h - voulue * rapport) / 2.0, voulue, voulue * rapport),
            _ => {}
        }
    }
    if f.dessous {
        superposer_calques(src, Some(&c), None, dst)
    } else {
        superposer_calques(src, None, Some(&c), dst)
    }
}

#[derive(Clone)]
pub struct Bandeau {
    pub cases: [String; 6],
    pub corps: f32,
    pub couleur: Rvb,
    pub debut: i32,
    pub sauter_premiere: bool,
    pub total: Option<i32>,
}

pub fn remplir_modele(s: &str, page: i32, total: i32, nom: &str) -> String {
    s.replace("{page}", &page.to_string()).replace("{total}", &total.to_string()).replace("{date}", &chrono::Local::now().format("%d/%m/%Y").to_string()).replace("{nom}", nom)
}

pub fn bandeau(src: &Path, b: &Bandeau, nom: &str, dst: &Path) -> Res<()> {
    let d = Doc::ouvrir(src, "")?;
    let mut c = Calque::default();
    let total = b.total.unwrap_or(d.tailles.len() as i32) + b.debut - 1;
    for (i, (l, h)) in d.tailles.iter().enumerate() {
        c.page(*l, *h);
        if i == 0 && b.sauter_premiere {
            continue;
        }
        for (k, modele) in b.cases.iter().enumerate().filter(|(_, m)| !m.trim().is_empty()) {
            let s = remplir_modele(modele, i as i32 + b.debut, total, nom);
            let large = calque::largeur(&s, b.corps);
            let x = [34.0, (l - large) / 2.0, l - 34.0 - large][k % 3];
            let y = if k < 3 { 22.0 + b.corps * 0.7 } else { h - 22.0 };
            c.texte(x, y, b.corps, 0.0, Encre::pleine(b.couleur), false, &s);
        }
    }
    superposer_calques(src, None, Some(&c), dst)
}

#[derive(Clone)]
pub enum Forme {
    Texte(String, f32),
    Traits(Vec<Vec<(f32, f32)>>),
    Surligne,
    Cadre,
    Fleche,
    Image(Arc<RgbaImage>),
    Cache,
}
#[derive(Clone)]
pub struct Objet {
    pub page: usize,
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub forme: Forme,
    pub couleur: Rvb,
    pub epaisseur: f32,
}
impl Objet {
    pub fn cadre(&self) -> [f32; 4] {
        match &self.forme {
            Forme::Texte(s, corps) => {
                let l = s.lines().map(|l| calque::largeur(l, *corps)).fold(corps * 0.5, f32::max);
                [self.a.0, self.a.1, self.a.0 + l, self.a.1 + s.lines().count().max(1) as f32 * corps * 1.25]
            }
            Forme::Traits(p) => p.iter().flatten().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |r, (x, y)| [r[0].min(*x), r[1].min(*y), r[2].max(*x), r[3].max(*y)]),
            _ => [self.a.0.min(self.b.0), self.a.1.min(self.b.1), self.a.0.max(self.b.0), self.a.1.max(self.b.1)],
        }
    }
    pub fn deplacer(&mut self, dx: f32, dy: f32) {
        for p in [&mut self.a, &mut self.b] {
            *p = (p.0 + dx, p.1 + dy);
        }
        if let Forme::Traits(traits) = &mut self.forme {
            traits.iter_mut().flatten().for_each(|p| *p = (p.0 + dx, p.1 + dy));
        }
    }
    pub fn tirer(&mut self, (x, y): (f32, f32)) {
        let [x0, y0, x1, y1] = self.cadre();
        let k = ((x - x0) / (x1 - x0).max(1.0)).max((y - y0) / (y1 - y0).max(1.0)).max(0.05).max(8.0 / (x1 - x0).max(1.0));
        match &mut self.forme {
            Forme::Traits(traits) => traits.iter_mut().flatten().for_each(|p| *p = (x0 + (p.0 - x0) * k, y0 + (p.1 - y0) * k)),
            Forme::Image(_) => (self.a, self.b) = ((x0, y0), (x0 + (x1 - x0) * k, y0 + (y1 - y0) * k)),
            Forme::Texte(_, corps) => *corps = (*corps * k).clamp(6.0, 120.0),
            Forme::Fleche => self.b = (x, y),
            _ => (self.a, self.b) = ((x0, y0), (x.max(x0 + 4.0), y.max(y0 + 4.0))),
        }
    }
    pub fn pointe(&self) -> [(f32, f32); 3] {
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        let (angle, t) = (dy.atan2(dx), 5.0 + self.epaisseur * 3.0);
        let aile = |a: f32| (self.b.0 - t * (angle + a).cos(), self.b.1 - t * (angle + a).sin());
        [aile(0.45), self.b, aile(-0.45)]
    }
}

pub fn dessiner(src: &Path, objets: &[Objet], dst: &Path) -> Res<()> {
    let d = Doc::ouvrir(src, "")?;
    let mut c = Calque::default();
    for (i, (l, h)) in d.tailles.iter().enumerate() {
        c.page(*l, *h);
        for o in objets.iter().filter(|o| o.page == i) {
            let [x0, y0, x1, y1] = o.cadre();
            let e = Encre::pleine(o.couleur);
            match &o.forme {
                Forme::Texte(s, corps) => {
                    for (k, ligne) in s.lines().enumerate() {
                        c.texte(o.a.0, o.a.1 + corps * (0.95 + 1.25 * k as f32), *corps, 0.0, e, false, ligne);
                    }
                }
                Forme::Traits(p) => p.iter().for_each(|p| c.trait_(p, o.epaisseur, false, e)),
                Forme::Surligne => c.rectangle(x0, y0, x1 - x0, y1 - y0, Encre { fusion: Fusion::Multiplier, ..e }),
                Forme::Cadre => c.trait_(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], o.epaisseur, true, e),
                Forme::Fleche => {
                    c.trait_(&[o.a, o.b], o.epaisseur, false, e);
                    c.trait_(&o.pointe(), o.epaisseur, false, e);
                }
                Forme::Image(im) => {
                    let n = c.image_rvba(im);
                    c.poser(n, x0, y0, x1 - x0, y1 - y0);
                }
                Forme::Cache => return Err("un cache se traite avec Noircir".into()),
            }
        }
    }
    superposer_calques(src, None, Some(&c), dst)
}

fn jpeg(im: &RgbaImage, qualite: u8, gris: bool) -> Res<Vec<u8>> {
    let mut v = Vec::new();
    let e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, qualite);
    let vue = image::DynamicImage::ImageRgba8(im.clone());
    if gris { vue.to_luma8().write_with_encoder(e) } else { vue.to_rgb8().write_with_encoder(e) }.map_err(msg)?;
    Ok(v)
}

fn page_en_image(c: &mut Calque, (l, h): (f32, f32), im: &RgbaImage, qualite: u8, gris: bool) -> Res<()> {
    c.page(l, h);
    let n = c.image_jpeg(im.width(), im.height(), gris, jpeg(im, qualite, gris)?);
    c.poser(n, 0.0, 0.0, l, h);
    Ok(())
}

fn ecrire_mots<'a>(c: &mut Calque, mots: impl Iterator<Item = &'a Mot>) {
    for m in mots {
        c.texte_invisible(m.x0, m.y1, m.x1 - m.x0, m.y1 - m.y0, &m.texte);
    }
}

pub fn noircir(src: &Path, objets: &[Objet], dst: &Path, cb: Avance) -> Res<()> {
    const DPI: f32 = 200.0;
    let caches: Vec<(usize, [f32; 4])> = objets.iter().filter(|o| matches!(o.forme, Forme::Cache)).map(|o| (o.page, o.cadre())).collect();
    if caches.is_empty() {
        return Err("Tracez d'abord au moins un rectangle noir.".into());
    }
    let d = Doc::ouvrir(src, "")?;
    let tmp = Tmp::nouveau()?;
    let mut c = Calque::default();
    let mut remplacees = Vec::new();
    for (i, taille) in d.tailles.iter().enumerate() {
        stop()?;
        cb(i as f32 / d.tailles.len() as f32);
        let ici: Vec<[f32; 4]> = caches.iter().filter(|x| x.0 == i).map(|x| x.1).collect();
        if ici.is_empty() {
            continue;
        }
        let mut im = d.rendre(i, DPI / 72.0)?;
        let k = im.width() as f32 / taille.0;
        for r in &ici {
            let bas = |v: f32, max: u32| (v * k).floor().clamp(0.0, max as f32) as u32;
            let haut = |v: f32, max: u32| (v * k).ceil().clamp(0.0, max as f32) as u32;
            for y in bas(r[1], im.height())..haut(r[3], im.height()) {
                for x in bas(r[0], im.width())..haut(r[2], im.width()) {
                    im.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
                }
            }
        }
        page_en_image(&mut c, *taille, &im, 88, false)?;
        let mots = d.mots(i)?;
        let touche = |m: &&Mot| ici.iter().any(|r| m.x0 - 1.0 < r[2] && m.x1 + 1.0 > r[0] && m.y0 - 1.0 < r[3] && m.y1 + 1.0 > r[1]);
        ecrire_mots(&mut c, mots.iter().filter(|m| !touche(m)));
        remplacees.push(i);
    }
    let images = tmp.f("images.pdf");
    ecrire_calque(&c, &images)?;
    let f: Vec<Feuille> = (0..d.tailles.len())
        .map(|i| match remplacees.iter().position(|r| *r == i) {
            Some(k) => Feuille { fichier: images.clone(), page: k, tour: 0 },
            None => Feuille { fichier: src.to_path_buf(), page: i, tour: 0 },
        })
        .collect();
    assembler(&f, None, dst)
}

pub fn changer_couleurs(src: &Path, inverser: bool, dst: &Path) -> Res<()> {
    let d = Doc::ouvrir(src, "")?;
    let (mut fond, mut filtre) = (Calque::default(), Calque::default());
    for (l, h) in &d.tailles {
        fond.page(*l, *h);
        fond.rectangle(0.0, 0.0, *l, *h, Encre::pleine(BLANC));
        filtre.page(*l, *h);
        let (couleur, fusion) = if inverser { (BLANC, Fusion::Difference) } else { ([128; 3], Fusion::Saturation) };
        filtre.rectangle(0.0, 0.0, *l, *h, Encre { couleur, opacite: 1.0, fusion });
    }
    superposer_calques(src, Some(&fond), Some(&filtre), dst)
}

pub fn pixelliser(src: &Path, dpi: f32, gris: bool, dst: &Path, cb: Avance) -> Res<()> {
    let d = Doc::ouvrir(src, "")?;
    let mut c = Calque::default();
    for (i, taille) in d.tailles.iter().enumerate() {
        stop()?;
        cb(i as f32 / d.tailles.len() as f32);
        page_en_image(&mut c, *taille, &d.rendre(i, dpi / 72.0)?, 85, gris)?;
    }
    ecrire_calque(&c, dst)
}

pub const DEJA_PETIT: &str = "Ce PDF est déjà au plus petit avec ce réglage : aucune copie n'a été écrite.";

pub fn compresser(src: &Path, niveau: usize, dst: &Path, cb: Avance) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let (dpi, qualite) = [(0.0, 0), (150.0, 72), (100.0, 50)][niveau.min(2)];
    let mut source = src.to_path_buf();
    cb(0.1);
    if niveau > 0 {
        let leger = tmp.f("jpeg.pdf");
        qpdf(args!["--optimize-images", format!("--jpeg-quality={qualite}"), ch(src), ch(&leger)])?;
        cb(0.35);
        let plus_grand = Doc::ouvrir(&leger, "")?.tailles.iter().map(|t| t.0.max(t.1)).fold(0.0, f32::max);
        let max = (plus_grand / 72.0 * dpi).max(600.0) as u32;
        source = reduire_images(&leger, max, qualite, &tmp, cb)?;
    }
    qpdf(args!["--object-streams=generate", "--recompress-flate", "--compression-level=9", "--remove-unreferenced-resources=yes", ch(&source), ch(dst)])?;
    let poids = |p: &Path| p.metadata().map_or(0, |m| m.len());
    if poids(dst) >= poids(src) {
        let _ = std::fs::remove_file(dst);
        return Err(DEJA_PETIT.into());
    }
    Ok(())
}

fn reduire_images(src: &Path, max: u32, qualite: u8, tmp: &Tmp, cb: Avance) -> Res<PathBuf> {
    let o = Objets::lire(src)?;
    let est_jpeg = |f: &Value| f == "/DCTDecode" || f.as_array().is_some_and(|a| a.len() == 1 && a[0] == "/DCTDecode");
    let trop_grande = |v: &Value| {
        let d = &v["stream"]["dict"];
        let cote = |cle: &str| o.de(&d[cle]).as_u64().unwrap_or(0);
        d["/Subtype"] == "/Image" && est_jpeg(o.de(&d["/Filter"])) && cote("/Width").max(cote("/Height")) > max as u64
    };
    let grandes: Vec<String> = o.table.iter().filter(|(_, v)| trop_grande(v)).filter_map(|(k, _)| k.strip_prefix("obj:").map(|r| r.trim_end_matches(" R").replace(' ', ","))).collect();
    let mut c = Changements::default();
    for (i, r) in grandes.iter().enumerate() {
        stop()?;
        cb(0.4 + 0.5 * i as f32 / grandes.len() as f32);
        let prefixe = tmp.f(&format!("im{i}"));
        let j = qpdf(args!["--json=2", "--json-key=qpdf", "--decode-level=none", "--json-stream-data=file", format!("--json-stream-prefix={}", ch(&prefixe)), format!("--json-object={r}"), ch(src)])?;
        let j: Value = serde_json::from_slice(&j).map_err(msg)?;
        let Some((cle, flux)) = j["qpdf"][1].as_object().and_then(|t| t.iter().next()) else { continue };
        let Some(brut) = flux["stream"]["datafile"].as_str().and_then(|f| std::fs::read(f).ok()) else { continue };
        let Ok(im) = image::load_from_memory_with_format(&brut, image::ImageFormat::Jpeg) else { continue };
        let espace = o.de(&flux["stream"]["dict"]["/ColorSpace"]);
        let canaux = im.color().channel_count() as u64;
        let attendus = match espace.as_str().or_else(|| espace[0].as_str()) {
            Some("/DeviceGray" | "/CalGray") => 1,
            Some("/DeviceRGB" | "/CalRGB") => 3,
            Some("/ICCBased") => o.de(&espace[1])["/N"].as_u64().unwrap_or(0),
            _ => 0,
        };
        if canaux != attendus {
            continue;
        }
        let petite = im.resize(max, max, image::imageops::FilterType::Lanczos3);
        let mut v = Vec::new();
        petite.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, qualite)).map_err(msg)?;
        if v.len() >= brut.len() {
            continue;
        }
        let f = tmp.f(&format!("petite{i}.jpg"));
        std::fs::write(&f, v).map_err(msg)?;
        let mut dico = flux["stream"]["dict"].clone();
        dico["/Width"] = json!(petite.width());
        dico["/Height"] = json!(petite.height());
        dico.as_object_mut().unwrap().remove("/Length");
        c.0.insert(cle.clone(), json!({ "stream": { "dict": dico, "datafile": ch(&f) } }));
    }
    if c.0.is_empty() {
        return Ok(src.to_path_buf());
    }
    let dst = tmp.f("reduites.pdf");
    c.appliquer(src, &dst)?;
    Ok(dst)
}

pub fn inclinaison(im: &RgbaImage) -> f32 {
    let mut points: Vec<(f32, f32)> = im.enumerate_pixels().filter(|(_, _, p)| (p[0] as u32 + p[1] as u32 + p[2] as u32) < 380).map(|(x, y, _)| (x as f32, y as f32)).collect();
    if points.len() < 200 {
        return 0.0;
    }
    let saut = points.len().div_ceil(40_000);
    points = points.into_iter().step_by(saut).collect();
    let note = |degres: f32| {
        let (s, c) = degres.to_radians().sin_cos();
        let mut histo = std::collections::HashMap::<i32, f64>::new();
        points.iter().for_each(|(x, y)| *histo.entry((y * c - x * s).round() as i32).or_default() += 1.0);
        histo.values().map(|v| v * v).sum::<f64>()
    };
    let meilleur = |angles: Vec<f32>| angles.into_iter().map(|a| (a, note(a))).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0.0, |a| a.0);
    let gros = meilleur((-20..=20).map(|i| i as f32 * 0.5).collect());
    let fin = meilleur((-5..=5).map(|i| gros + i as f32 * 0.1).collect());
    if note(fin) < note(0.0) * 1.03 {
        0.0
    } else {
        fin
    }
}

pub fn redresser(src: &Path, dst: &Path, cb: Avance) -> Res<()> {
    let d = Doc::ouvrir(src, "")?;
    let mut o = Objets::lire(src)?;
    let tmp = Tmp::nouveau()?;
    let mut c = Changements::default();
    for (i, r) in o.pages().iter().enumerate() {
        stop()?;
        cb(i as f32 / d.tailles.len() as f32);
        let angle = inclinaison(&d.rendre(i, 100.0 / 72.0)?);
        let mut p = o.obj(r);
        if angle.abs() < 0.15 || p["/Contents"].is_null() {
            continue;
        }
        let [x0, y0, x1, y1] = o.boite(&p);
        let (cx, cy, (s, k)) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, angle.to_radians().sin_cos());
        let matrice = format!("q {k:.6} {s:.6} {:.6} {k:.6} {:.3} {:.3} cm\n", -s, cx - k * cx + s * cy, cy - s * cx - k * cy);
        let mut contenu = match o.de(&p["/Contents"]).as_array() {
            Some(a) => a.clone(),
            None => vec![p["/Contents"].clone()],
        };
        for (nom, texte) in [("avant", matrice), ("apres", "\nQ\n".to_string())] {
            let f = tmp.f(&format!("{nom}{i}"));
            std::fs::write(&f, texte).map_err(msg)?;
            let n = o.neuf();
            c.0.insert(format!("obj:{n}"), json!({ "stream": { "dict": {}, "datafile": ch(&f) } }));
            contenu.insert(if nom == "avant" { 0 } else { contenu.len() }, json!(n));
        }
        p["/Contents"] = json!(contenu);
        c.valeur(r, p);
    }
    if c.0.is_empty() {
        return Err("Toutes les pages sont déjà droites.".into());
    }
    c.appliquer(src, dst)
}

pub fn reparer(src: &Path, dst: &Path) -> Res<()> {
    match qpdf(args![ch(src), ch(dst)]) {
        Ok(_) if Doc::ouvrir(dst, "").is_ok_and(|d| !d.tailles.is_empty()) => Ok(()),
        Err(Erreur::Annule) => Err(Erreur::Annule),
        _ => {
            let _ = std::fs::remove_file(dst);
            let d = Doc::ouvrir(src, "").ok().filter(|d| !d.tailles.is_empty());
            d.ok_or("Ce fichier est trop abîmé : aucune page n'a pu être récupérée.")?.recopier(dst)
        }
    }
}

pub fn aplatir(src: &Path, dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let fondu = annotations_fondues(src, &tmp)?;
    let (r, mut cat) = Objets::lire(&fondu)?.catalogue();
    if !cat.as_object_mut().is_some_and(|m| m.remove("/AcroForm").is_some()) {
        return std::fs::copy(&fondu, dst).map(drop).map_err(msg);
    }
    let mut c = Changements::default();
    c.valeur(&r, cat);
    c.appliquer(&fondu, dst)
}

pub fn pour_le_web(src: &Path, dst: &Path) -> Res<()> {
    qpdf(args!["--linearize", "--object-streams=generate", ch(src), ch(dst)]).map(drop)
}

#[derive(Clone)]
pub struct Protection {
    pub mdp: String,
    pub imprimer: bool,
    pub copier: bool,
    pub modifier: bool,
}

pub fn proteger(src: &Path, p: &Protection, dst: &Path) -> Res<()> {
    if p.mdp.is_empty() {
        return Err("Écrivez un mot de passe.".into());
    }
    let limite = !(p.imprimer && p.copier && p.modifier);
    let proprietaire = if limite { crate::outils::secret()? } else { p.mdp.clone() };
    let mut a = args!["--encrypt", format!("--user-password={}", p.mdp), format!("--owner-password={proprietaire}"), "--bits=256"];
    for (permis, refus) in [(p.imprimer, "--print=none"), (p.copier, "--extract=n"), (p.modifier, "--modify=none")] {
        if !permis {
            a.push(refus.into());
        }
    }
    a.extend(args!["--", ch(src), ch(dst)]);
    qpdf(a).map(drop)
}

pub fn dechiffrer(src: &Path, mdp: &str, dst: &Path) -> Res<()> {
    qpdf(args!["--decrypt", format!("--password={mdp}"), ch(src), ch(dst)]).map(drop)
}

pub fn chiffre(p: &Path) -> bool {
    moteur::lancer(Command::new(pdfium::dossier().join("qpdf.exe")).arg("--is-encrypted").arg(p), Duration::from_secs(60), |_| {}).is_ok_and(|r| r.code == Some(0))
}

pub const CHAMPS_INFO: [(&str, &str); 4] = [("/Title", "Titre"), ("/Author", "Auteur"), ("/Subject", "Sujet"), ("/Keywords", "Mots-clés")];

fn chaine(v: &Value) -> String {
    let s = v.as_str().unwrap_or_default();
    let latin = |h: &str| (0..h.len() / 2).filter_map(|i| u8::from_str_radix(h.get(2 * i..2 * i + 2)?, 16).ok()).map(char::from).collect();
    s.strip_prefix("b:").map_or_else(|| s.strip_prefix("u:").unwrap_or(s).to_string(), latin).trim_end().to_string()
}

pub fn infos(src: &Path) -> Res<[String; 4]> {
    let o = Objets::lire(src)?;
    let i = o.de(&o.trailer()["/Info"]);
    Ok(CHAMPS_INFO.map(|(cle, _)| chaine(&i[cle])))
}

pub fn ecrire_infos(src: &Path, valeurs: &[String; 4], dst: &Path) -> Res<()> {
    let mut o = Objets::lire(src)?;
    let mut c = Changements::default();
    let mut i = match o.de(&o.trailer()["/Info"]) {
        Value::Object(m) => m.clone(),
        _ => Map::new(),
    };
    for ((cle, _), v) in CHAMPS_INFO.iter().zip(valeurs) {
        if v.trim().is_empty() {
            i.remove(*cle);
        } else {
            i.insert(cle.to_string(), json!(format!("u:{}", v.trim())));
        }
    }
    let n = o.neuf();
    c.valeur(&n, Value::Object(i));
    let mut t = o.trailer().clone();
    t["/Info"] = json!(n);
    c.0.insert("trailer".into(), json!({ "value": t }));
    let (r, mut cat) = o.catalogue();
    if cat.as_object_mut().is_some_and(|m| m.remove("/Metadata").is_some()) {
        c.valeur(&r, cat);
    }
    c.appliquer(src, dst)
}

pub fn effacer_infos(src: &Path, dst: &Path) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let net = tmp.f("net.pdf");
    qpdf(args!["--remove-info", "--remove-metadata", ch(src), ch(&net)])?;
    let mut t = Objets::lire(&net)?.trailer().clone();
    if t.as_object_mut().is_some_and(|m| m.remove("/Info").is_some()) {
        let mut c = Changements::default();
        c.0.insert("trailer".into(), json!({ "value": t }));
        return c.appliquer(&net, dst);
    }
    std::fs::copy(&net, dst).map(drop).map_err(msg)
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Signet {
    pub titre: String,
    pub page: usize,
    pub niveau: usize,
}

pub fn signets(src: &Path) -> Res<Vec<Signet>> {
    fn descendre(v: &Value, niveau: usize, sortie: &mut Vec<Signet>) {
        for s in v.as_array().into_iter().flatten() {
            sortie.push(Signet { titre: s["title"].as_str().unwrap_or_default().trim().to_string(), page: s["destpageposfrom1"].as_u64().unwrap_or(1).max(1) as usize - 1, niveau });
            descendre(&s["kids"], niveau + 1, sortie);
        }
    }
    let mut v = Vec::new();
    descendre(&Objets::lire(src)?.racine["outlines"], 0, &mut v);
    Ok(v)
}

pub fn ecrire_signets(src: &Path, liste: &[Signet], dst: &Path) -> Res<()> {
    let mut o = Objets::lire(src)?;
    let pages = o.pages();
    let mut c = Changements::default();
    let (r, mut cat) = o.catalogue();
    let m = cat.as_object_mut().ok_or("structure illisible")?;
    if liste.is_empty() {
        m.remove("/Outlines");
        c.valeur(&r, cat);
        return c.appliquer(src, dst);
    }
    let racine = o.neuf();
    m.insert("/Outlines".into(), json!(racine));
    m.insert("/PageMode".into(), json!("/UseOutlines"));
    c.valeur(&r, cat);
    let refs: Vec<String> = liste.iter().map(|_| o.neuf()).collect();
    let mut parents: Vec<Option<usize>> = Vec::new();
    let mut pile: Vec<usize> = Vec::new();
    for (i, s) in liste.iter().enumerate() {
        pile.truncate(s.niveau);
        parents.push(pile.last().copied());
        pile.push(i);
    }
    let enfants = |p: Option<usize>| -> Vec<usize> { (0..liste.len()).filter(|i| parents[*i] == p).collect() };
    let bornes = |v: &mut Value, p: Option<usize>| {
        let e = enfants(p);
        if let (Some(a), Some(b)) = (e.first(), e.last()) {
            v["/First"] = json!(refs[*a]);
            v["/Last"] = json!(refs[*b]);
            v["/Count"] = json!(e.len());
        }
    };
    let mut tete = json!({ "/Type": "/Outlines" });
    bornes(&mut tete, None);
    c.valeur(&racine, tete);
    for (i, s) in liste.iter().enumerate() {
        let freres = enfants(parents[i]);
        let k = freres.iter().position(|f| *f == i).unwrap();
        let mut v = json!({ "/Title": format!("u:{}", s.titre), "/Parent": parents[i].map_or(&racine, |p| &refs[p]), "/Dest": [pages[s.page.min(pages.len() - 1)], "/Fit"] });
        if k > 0 {
            v["/Prev"] = json!(refs[freres[k - 1]]);
        }
        if let Some(f) = freres.get(k + 1) {
            v["/Next"] = json!(refs[*f]);
        }
        bornes(&mut v, Some(i));
        c.valeur(&refs[i], v);
    }
    c.appliquer(src, dst)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Saisie {
    Texte(String),
    Case(bool),
    Choix(Vec<String>, String),
}
#[derive(Clone, Debug)]
pub struct Champ {
    pub nom: String,
    pub libelle: String,
    pub page: usize,
    pub saisie: Saisie,
    porteur: String,
    etats: Vec<(String, String)>,
}

pub fn champs(src: &Path) -> Res<Vec<Champ>> {
    let o = Objets::lire(src)?;
    let mut v: Vec<Champ> = Vec::new();
    for f in o.racine["acroform"]["fields"].as_array().into_iter().flatten() {
        if f["fieldflags"].as_u64().unwrap_or(0) & 1 == 1 {
            continue;
        }
        let nom = f["fullname"].as_str().unwrap_or_default().to_string();
        let mut porteur = f["object"].as_str().unwrap_or_default().to_string();
        for _ in 0..20 {
            let p = o.obj(&porteur);
            match p["/Parent"].as_str() {
                Some(parent) if p["/T"].is_null() => porteur = parent.to_string(),
                _ => break,
            }
        }
        let annotation = f["annotation"]["object"].as_str().unwrap_or_default().to_string();
        let allume = o.de(&o.de(&o.obj(&annotation)["/AP"])["/N"]).as_object().and_then(|m| m.keys().find(|k| *k != "/Off").cloned()).unwrap_or_else(|| "/Yes".into());
        let actuelle = f["value"].as_str().unwrap_or_default().to_string();
        let lisible = |s: &str| s.trim_start_matches('/').to_string();
        let saisie = if f["ischeckbox"] == true {
            Saisie::Case(!actuelle.is_empty() && actuelle != "/Off")
        } else if f["isradiobutton"] == true {
            if let Some(c) = v.iter_mut().find(|c| c.nom == nom) {
                if let Saisie::Choix(options, _) = &mut c.saisie {
                    options.push(lisible(&allume));
                }
                c.etats.push((annotation, allume));
                continue;
            }
            Saisie::Choix(vec![lisible(&allume)], if actuelle == "/Off" { String::new() } else { lisible(&actuelle) })
        } else if f["ischoice"] == true {
            Saisie::Choix(f["choices"].as_array().into_iter().flatten().map(chaine).filter(|s| !s.is_empty()).collect(), chaine(&f["value"]))
        } else if f["istext"] == true {
            Saisie::Texte(chaine(&f["value"]))
        } else {
            continue;
        };
        let libelle = f["alternativename"].as_str().filter(|s| !s.is_empty()).unwrap_or(&nom).to_string();
        v.push(Champ { nom, libelle, page: f["pageposfrom1"].as_u64().unwrap_or(1).max(1) as usize - 1, saisie, porteur, etats: vec![(annotation, allume)] });
    }
    Ok(v)
}

pub fn remplir(src: &Path, champs: &[Champ], dst: &Path) -> Res<()> {
    let o = Objets::lire(src)?;
    let mut objets: std::collections::BTreeMap<String, Value> = Default::default();
    let poser = |objets: &mut std::collections::BTreeMap<String, Value>, r: &str, cle: &str, v: Value| {
        objets.entry(r.to_string()).or_insert_with(|| o.obj(r))[cle] = v;
    };
    for c in champs {
        match &c.saisie {
            Saisie::Texte(s) => poser(&mut objets, &c.porteur, "/V", json!(format!("u:{s}"))),
            Saisie::Case(oui) => {
                let etat = if *oui { c.etats[0].1.as_str() } else { "/Off" };
                poser(&mut objets, &c.porteur, "/V", json!(etat));
                poser(&mut objets, &c.etats[0].0, "/AS", json!(etat));
            }
            Saisie::Choix(_, s) if c.etats.len() > 1 => {
                let choisi = format!("/{s}");
                poser(&mut objets, &c.porteur, "/V", json!(if s.is_empty() { "/Off" } else { &choisi }));
                for (a, etat) in &c.etats {
                    poser(&mut objets, a, "/AS", json!(if *etat == choisi { &choisi } else { "/Off" }));
                }
            }
            Saisie::Choix(_, s) => poser(&mut objets, &c.porteur, "/V", json!(format!("u:{s}"))),
        }
    }
    let (r, mut cat) = o.catalogue();
    match cat["/AcroForm"].as_str().map(String::from) {
        Some(f) => poser(&mut objets, &f, "/NeedAppearances", json!(true)),
        None => {
            cat["/AcroForm"]["/NeedAppearances"] = json!(true);
            objets.insert(r, cat);
        }
    }
    let mut c = Changements::default();
    objets.into_iter().for_each(|(r, v)| c.valeur(&r, v));
    let tmp = Tmp::nouveau()?;
    let rempli = tmp.f("rempli.pdf");
    c.appliquer(src, &rempli)?;
    qpdf(args!["--generate-appearances", ch(&rempli), ch(dst)]).map(drop)
}

pub fn reconnaitre(src: &Path, langue: &str, tout: bool, dst: &Path, cb: Avance) -> Res<usize> {
    let d = Doc::ouvrir(src, "")?;
    let mut c = Calque::default();
    let mut lus = 0;
    for (i, (l, h)) in d.tailles.iter().copied().enumerate() {
        stop()?;
        cb(i as f32 / d.tailles.len() as f32);
        c.page(l, h);
        if !tout && !d.mots(i)?.is_empty() {
            continue;
        }
        let im = d.rendre(i, (300.0 / 72.0f32).min(ocr::cote_max() as f32 / l.max(h)))?;
        let mots = ocr::lire(&im, langue, im.width() as f32 / l)?;
        lus += mots.len();
        ecrire_mots(&mut c, mots.iter());
    }
    if lus == 0 {
        return Err("Aucun texte à ajouter : ces pages en contiennent déjà, ou rien n'y est lisible.".into());
    }
    superposer_calques(src, None, Some(&c), dst)?;
    Ok(lus)
}

pub fn vers_images(src: &Path, png: bool, dpi: f32, dossier: &Path, nom: &str, cb: Avance) -> Res<Vec<PathBuf>> {
    let d = Doc::ouvrir(src, "")?;
    let n = d.tailles.len();
    let dossier = if n > 1 { libre(&dossier.join(format!("{nom} images"))) } else { dossier.to_path_buf() };
    std::fs::create_dir_all(&dossier).map_err(|e| msg(format!("dossier impossible à créer : {e}")))?;
    let chiffres = n.to_string().len();
    let mut faits = Vec::new();
    for i in 0..n {
        stop()?;
        cb(i as f32 / n as f32);
        let im = d.rendre(i, dpi / 72.0)?;
        let dst = libre(&dossier.join(format!("{nom} {:0chiffres$}.{}", i + 1, if png { "png" } else { "jpg" })));
        if png {
            im.save(&dst).map_err(msg)?;
        } else {
            std::fs::write(&dst, jpeg(&im, 90, false)?).map_err(msg)?;
        }
        faits.push(dst);
    }
    Ok(faits)
}

pub const SANS_TEXTE: &str = "Ce PDF ne contient pas de texte : c'est sans doute un scan. Passez-le d'abord dans « Reconnaître le texte ».";

pub fn vers_texte(src: &Path, dst: &Path) -> Res<()> {
    let d = Doc::ouvrir(src, "")?;
    let pages: Vec<String> = (0..d.tailles.len()).map(|i| d.texte(i)).collect::<Res<_>>()?;
    if pages.iter().all(|p| p.trim().is_empty()) {
        return Err(SANS_TEXTE.into());
    }
    std::fs::write(dst, pages.join("\r\n\r\n")).map_err(msg)
}

pub fn images_en_pdf(images: &[PathBuf], a4: bool, dst: &Path, cb: Avance) -> Res<()> {
    let tmp = Tmp::nouveau()?;
    let mut c = Calque::default();
    for (i, p) in images.iter().enumerate() {
        stop()?;
        cb(i as f32 / images.len() as f32);
        let png = convert::vignette(p, &tmp.f(&format!("{i}.png")), 3500, None)?;
        let im = image::open(&png).map_err(|e| msg(format!("{} : {e}", moteur::nom(p))))?.to_rgba8();
        let (li, hi) = (im.width() as f32, im.height() as f32);
        let (l, h, r) = if a4 {
            let (l, h) = if li > hi { (A4.1, A4.0) } else { A4 };
            let k = ((l - 40.0) / li).min((h - 40.0) / hi);
            (l, h, [(l - li * k) / 2.0, (h - hi * k) / 2.0, li * k, hi * k])
        } else {
            let k = 72.0 / 150.0;
            (li * k, hi * k, [0.0, 0.0, li * k, hi * k])
        };
        c.page(l, h);
        let opaque = im.pixels().all(|p| p[3] == 255);
        let n = if opaque { c.image_jpeg(im.width(), im.height(), false, jpeg(&im, 90, false)?) } else { c.image_rvba(&im) };
        c.poser(n, r[0], r[1], r[2], r[3]);
    }
    let brut = tmp.f("brut.pdf");
    ecrire_calque(&c, &brut)?;
    qpdf(args![ch(&brut), ch(dst)]).map(drop)
}

pub fn analyser(src: &Path) -> Res<Vec<(String, String)>> {
    let o = Objets::lire(src)?;
    let d = Doc::ouvrir(src, "")?;
    let mut v: Vec<(String, String)> = Vec::new();
    let mut ligne = |a: &str, b: String| v.push((a.into(), b));
    ligne("Version", format!("PDF {}", o.racine["qpdf"][0]["pdfversion"].as_str().unwrap_or("?")));
    ligne("Pages", d.tailles.len().to_string());
    let mut formats: Vec<(String, usize)> = Vec::new();
    for (l, h) in &d.tailles {
        let f = nom_format(*l, *h);
        match formats.iter_mut().find(|x| x.0 == f) {
            Some(x) => x.1 += 1,
            None => formats.push((f, 1)),
        }
    }
    ligne("Format", if formats.len() == 1 { formats[0].0.clone() } else { formats.iter().map(|(f, n)| format!("{f} ({n} p.)")).collect::<Vec<_>>().join(", ") });
    let i = o.de(&o.trailer()["/Info"]);
    for (cle, nom) in CHAMPS_INFO.iter().copied().chain([("/Creator", "Créé avec"), ("/Producer", "Écrit par"), ("/CreationDate", "Créé le"), ("/ModDate", "Modifié le")]) {
        let s = chaine(&i[cle]);
        if !s.is_empty() {
            ligne(nom, if cle.ends_with("Date") { date(&s) } else { s });
        }
    }
    let dicos: Vec<&Value> = o.table.values().map(|x| x.get("value").unwrap_or(&x["stream"]["dict"])).collect();
    let court = |s: &str| {
        let s = s.trim_start_matches('/');
        s.split_once('+').map_or(s, |x| x.1).to_string()
    };
    let mut polices: Vec<String> = dicos.iter().filter(|x| x["/Type"] == "/Font").filter_map(|x| x["/BaseFont"].as_str()).map(court).collect();
    polices.sort();
    polices.dedup();
    ligne("Polices", if polices.is_empty() { "aucune".into() } else { polices.join(", ") });
    ligne("Images", dicos.iter().filter(|x| x["/Subtype"] == "/Image").count().to_string());
    let texte = (0..d.tailles.len().min(20)).any(|i| d.mots(i).is_ok_and(|m| !m.is_empty()));
    ligne("Texte", if texte { "sélectionnable" } else { "aucun : pages scannées ou images" }.into());
    ligne("Signets", compter(&o.racine["outlines"]).to_string());
    ligne("Champs à remplir", o.racine["acroform"]["fields"].as_array().map_or(0, Vec::len).to_string());
    ligne(
        "Signatures",
        match d.signatures() {
            0 => "aucune".into(),
            n => format!("{n}, validité non contrôlée"),
        },
    );
    Ok(v)
}
fn compter(v: &Value) -> usize {
    v.as_array().into_iter().flatten().map(|s| 1 + compter(&s["kids"])).sum()
}
fn date(s: &str) -> String {
    let n = s.trim_start_matches("D:");
    match (n.get(0..4), n.get(4..6), n.get(6..8)) {
        (Some(a), Some(m), Some(j)) => format!("{j}/{m}/{a}"),
        _ => s.to_string(),
    }
}
pub fn nom_format(l: f32, h: f32) -> String {
    let (a, b) = (l.min(h), l.max(h));
    let connu = [("A3", A4.1, 1190.55), ("A4", A4.0, A4.1), ("A5", 419.53, A4.0), ("Lettre US", 612.0, 792.0)].into_iter().find(|f| (f.1 - a).abs() < 3.0 && (f.2 - b).abs() < 3.0);
    let sens = if l > h { " paysage" } else { "" };
    connu.map_or_else(|| format!("{:.0} × {:.0} mm", l / MM, h / MM), |f| format!("{}{sens}", f.0))
}

pub fn differences(a: &[Mot], b: &[Mot]) -> (Vec<bool>, Vec<bool>) {
    let (mut da, mut db) = (vec![false; a.len()], vec![false; b.len()]);
    let egal = |i: usize, j: usize| a[i].texte == b[j].texte;
    let court = a.len().min(b.len());
    let debut = (0..court).take_while(|i| egal(*i, *i)).count();
    let fin = (0..court - debut).take_while(|i| egal(a.len() - 1 - i, b.len() - 1 - i)).count();
    let (n, m) = (a.len() - debut - fin, b.len() - debut - fin);
    if n * m > 25_000_000 {
        da[debut..debut + n].fill(true);
        db[debut..debut + m].fill(true);
        return (da, db);
    }
    let l = m + 1;
    let mut t = vec![0u32; (n + 1) * l];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * l + j] = if egal(debut + i, debut + j) { t[(i + 1) * l + j + 1] + 1 } else { t[(i + 1) * l + j].max(t[i * l + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && egal(debut + i, debut + j) {
            (i, j) = (i + 1, j + 1);
        } else if j == m || (i < n && t[(i + 1) * l + j] >= t[i * l + j + 1]) {
            da[debut + i] = true;
            i += 1;
        } else {
            db[debut + j] = true;
            j += 1;
        }
    }
    (da, db)
}

pub struct Ecart {
    pub page: usize,
    pub avant: Vec<Mot>,
    pub apres: Vec<Mot>,
}

pub fn comparer(a: &Path, b: &Path, cb: Avance) -> Res<Vec<Ecart>> {
    let (da, db) = (Doc::ouvrir(a, "")?, Doc::ouvrir(b, "")?);
    let n = da.tailles.len().max(db.tailles.len());
    let mut v = Vec::new();
    for i in 0..n {
        stop()?;
        cb(i as f32 / n as f32);
        let lire = |d: &Doc| if i < d.tailles.len() { d.mots(i) } else { Ok(vec![]) };
        let (ma, mb) = (lire(&da)?, lire(&db)?);
        let (fa, fb) = differences(&ma, &mb);
        let garder = |m: Vec<Mot>, f: Vec<bool>| m.into_iter().zip(f).filter(|x| x.1).map(|x| x.0).collect::<Vec<_>>();
        let e = Ecart { page: i, avant: garder(ma, fa), apres: garder(mb, fb) };
        if !e.avant.is_empty() || !e.apres.is_empty() || i >= da.tailles.len() || i >= db.tailles.len() {
            v.push(e);
        }
    }
    Ok(v)
}

#[derive(Clone)]
pub struct Trouvaille {
    pub fichier: PathBuf,
    pub page: usize,
    pub extrait: String,
}

fn simple(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'à' | 'â' | 'ä' | 'á' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' => 'i',
        'ô' | 'ö' | 'ó' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'ç' => 'c',
        '’' => '\'',
        c => c,
    }
}
pub fn contient(texte: &str, cherche: &str) -> bool {
    let plat = |s: &str| s.chars().map(simple).collect::<String>();
    let t = plat(texte);
    plat(cherche).split_whitespace().all(|m| t.contains(m))
}

pub fn chercher(fichiers: &[PathBuf], mots: &str, cb: Avance) -> Res<(Vec<Trouvaille>, Vec<String>)> {
    let cible: Vec<char> = mots.split_whitespace().collect::<Vec<_>>().join(" ").chars().map(simple).collect();
    if cible.is_empty() {
        return Err("Écrivez un mot à chercher.".into());
    }
    let (mut v, mut illisibles) = (Vec::new(), Vec::new());
    for (k, f) in fichiers.iter().enumerate() {
        let Ok(d) = Doc::ouvrir(f, "") else {
            illisibles.push(moteur::nom(f));
            continue;
        };
        for i in 0..d.tailles.len() {
            stop()?;
            cb((k as f32 + i as f32 / d.tailles.len() as f32) / fichiers.len() as f32);
            let original: Vec<char> = d.texte(i)?.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
            let plat: Vec<char> = original.iter().copied().map(simple).collect();
            let mut p = 0;
            while p + cible.len() <= plat.len() && v.len() < 2000 {
                if plat[p..p + cible.len()] != cible[..] {
                    p += 1;
                    continue;
                }
                let (a, z) = (p.saturating_sub(40), (p + cible.len() + 60).min(original.len()));
                v.push(Trouvaille { fichier: f.clone(), page: i, extrait: format!("{}{}{}", if a > 0 { "…" } else { "" }, original[a..z].iter().collect::<String>(), if z < original.len() { "…" } else { "" }) });
                p += cible.len();
            }
        }
    }
    Ok((v, illisibles))
}

#[cfg(test)]
#[path = "pdf_tests.rs"]
mod tests;

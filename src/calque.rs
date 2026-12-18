use std::fmt::Write;

const LARGEURS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667,
    944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn winansi(c: char) -> u8 {
    match c {
        ' '..='~' | '\u{a0}'..='ÿ' => c as u32 as u8,
        '\u{202f}' | '\u{2009}' => 0xA0,
        '€' => 0x80,
        '…' => 0x85,
        'Š' => 0x8A,
        'Œ' => 0x8C,
        'Ž' => 0x8E,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '™' => 0x99,
        'š' => 0x9A,
        'œ' => 0x9C,
        'ž' => 0x9E,
        'Ÿ' => 0x9F,
        _ => b'?',
    }
}

pub fn illisibles(s: &str) -> bool {
    s.chars().any(|c| c != '?' && !c.is_control() && winansi(c) == b'?')
}

fn largeur_car(c: char) -> u16 {
    let base = match c {
        ' '..='~' => c,
        'à'..='å' | 'ç'..='ï' | 'ñ'..='ö' | 'ù'..='ÿ' | 'À'..='Å' | 'Ç'..='Ï' | 'Ñ'..='Ö' | 'Ù'..='Ý' => match c {
            'à'..='å' => 'a',
            'ç' => 'c',
            'è'..='ë' => 'e',
            'ì'..='ï' => 'i',
            'ñ' => 'n',
            'ò'..='ö' => 'o',
            'ù'..='ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'À'..='Å' => 'A',
            'Ç' => 'C',
            'È'..='Ë' => 'E',
            'Ì'..='Ï' => 'I',
            'Ñ' => 'N',
            'Ò'..='Ö' => 'O',
            'Ù'..='Ü' => 'U',
            _ => 'Y',
        },
        '\u{a0}' | '\u{202f}' | '\u{2009}' => ' ',
        '’' | '‘' => return 222,
        '“' | '”' => return 333,
        '…' | 'Œ' | '—' | '™' => return 1000,
        'œ' => return 944,
        '•' => return 350,
        _ => return 556,
    };
    LARGEURS[base as usize - 32]
}

pub fn largeur(s: &str, corps: f32) -> f32 {
    s.chars().map(|c| largeur_car(c) as f32).sum::<f32>() * corps / 1000.0
}

pub type Rvb = [u8; 3];

#[derive(Clone, Copy, PartialEq)]
pub enum Fusion {
    Normale,
    Multiplier,
    Difference,
    Saturation,
}
impl Fusion {
    fn nom(self) -> &'static str {
        match self {
            Fusion::Normale => "Normal",
            Fusion::Multiplier => "Multiply",
            Fusion::Difference => "Difference",
            Fusion::Saturation => "Saturation",
        }
    }
}

struct Image {
    l: u32,
    h: u32,
    gris: bool,
    jpeg: bool,
    octets: Vec<u8>,
    masque: Option<Vec<u8>>,
}

#[derive(Clone, Copy)]
pub struct Encre {
    pub couleur: Rvb,
    pub opacite: f32,
    pub fusion: Fusion,
}
impl Encre {
    pub fn pleine(couleur: Rvb) -> Self {
        Encre { couleur, opacite: 1.0, fusion: Fusion::Normale }
    }
}

struct Page {
    l: f32,
    h: f32,
    dessin: String,
}

#[derive(Default)]
pub struct Calque {
    pages: Vec<Page>,
    images: Vec<Image>,
    etats: Vec<(u32, Fusion)>,
}

impl Calque {
    pub fn page(&mut self, l: f32, h: f32) {
        self.pages.push(Page { l, h, dessin: String::new() });
    }
    fn hauteur(&self) -> f32 {
        self.pages.last().expect("une page d'abord").h
    }
    fn ecrire(&mut self, s: &str) {
        let d = &mut self.pages.last_mut().expect("une page d'abord").dessin;
        d.push_str(s);
        d.push('\n');
    }
    fn etat(&mut self, e: Encre) -> usize {
        let cle = ((e.opacite.clamp(0.0, 1.0) * 100.0).round() as u32, e.fusion);
        self.etats.iter().position(|x| *x == cle).unwrap_or_else(|| {
            self.etats.push(cle);
            self.etats.len() - 1
        })
    }
    fn rvb(c: Rvb) -> String {
        c.map(|v| format!("{:.4}", v as f32 / 255.0)).join(" ")
    }
    fn code(s: &str) -> String {
        s.chars().fold(String::new(), |mut h, c| {
            let _ = write!(h, "{:02X}", winansi(c));
            h
        })
    }

    pub fn texte(&mut self, x: f32, y: f32, corps: f32, angle: f32, e: Encre, gras: bool, s: &str) {
        let (g, h, (sin, cos)) = (self.etat(e), self.hauteur(), angle.to_radians().sin_cos());
        self.ecrire(&format!("q /G{g} gs {} rg BT /{} {corps:.2} Tf {cos:.5} {sin:.5} {:.5} {cos:.5} {x:.2} {:.2} Tm <{}> Tj ET Q", Self::rvb(e.couleur), if gras { "FB" } else { "F" }, -sin, h - y, Self::code(s)));
    }

    pub fn texte_invisible(&mut self, x0: f32, y1: f32, l: f32, hauteur: f32, s: &str) {
        let corps = hauteur.max(1.0);
        let naturelle = largeur(s, corps);
        if naturelle <= 0.0 {
            return;
        }
        let h = self.hauteur();
        self.ecrire(&format!("BT 3 Tr /F {corps:.2} Tf {:.2} Tz 1 0 0 1 {x0:.2} {:.2} Tm <{}> Tj ET", l / naturelle * 100.0, h - y1 + corps * 0.2, Self::code(&format!("{s} "))));
    }

    pub fn rectangle(&mut self, x: f32, y: f32, l: f32, h: f32, e: Encre) {
        let (g, hp) = (self.etat(e), self.hauteur());
        self.ecrire(&format!("q /G{g} gs {} rg {x:.2} {:.2} {l:.2} {h:.2} re f Q", Self::rvb(e.couleur), hp - y - h));
    }

    pub fn trait_(&mut self, points: &[(f32, f32)], epaisseur: f32, ferme: bool, e: Encre) {
        let (g, hp) = (self.etat(e), self.hauteur());
        let mut s = format!("q /G{g} gs {} RG {epaisseur:.2} w 1 J 1 j ", Self::rvb(e.couleur));
        for (i, (x, y)) in points.iter().enumerate() {
            let _ = write!(s, "{x:.2} {:.2} {} ", hp - y, if i == 0 { "m" } else { "l" });
        }
        s.push_str(if ferme { "s Q" } else { "S Q" });
        self.ecrire(&s);
    }

    pub fn image_jpeg(&mut self, l: u32, h: u32, gris: bool, octets: Vec<u8>) -> usize {
        self.images.push(Image { l, h, gris, jpeg: true, octets, masque: None });
        self.images.len() - 1
    }
    pub fn image_rvba(&mut self, im: &image::RgbaImage) -> usize {
        let octets = im.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
        let masque = im.pixels().any(|p| p[3] < 255).then(|| im.pixels().map(|p| p[3]).collect());
        self.images.push(Image { l: im.width(), h: im.height(), gris: false, jpeg: false, octets, masque });
        self.images.len() - 1
    }
    pub fn poser(&mut self, image: usize, x: f32, y: f32, l: f32, h: f32) {
        let hp = self.hauteur();
        self.ecrire(&format!("q {l:.3} 0 0 {h:.3} {x:.3} {:.3} cm /I{image} Do Q", hp - y - h));
    }

    pub fn octets(&self) -> Vec<u8> {
        let mut objets: Vec<Vec<u8>> = Vec::new();
        let flux = |dico: String, corps: &[u8]| {
            let mut v = format!("<< {dico} /Length {} >>\nstream\n", corps.len()).into_bytes();
            v.extend_from_slice(corps);
            v.extend_from_slice(b"\nendstream");
            v
        };
        let debut_images = 5;
        let total_images: usize = self.images.iter().map(|i| 1 + i.masque.is_some() as usize).sum();
        let debut_pages = debut_images + total_images;
        let enfants: String = (0..self.pages.len()).map(|i| format!("{} 0 R ", debut_pages + 2 * i)).collect();
        objets.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        objets.push(format!("<< /Type /Pages /Count {} /Kids [ {enfants}] >>", self.pages.len()).into_bytes());
        objets.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec());
        objets.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec());
        let mut numeros = Vec::new();
        for im in &self.images {
            let n = debut_images + objets.len() - 4;
            numeros.push(n);
            let masque = if im.masque.is_some() { format!("/SMask {} 0 R", n + 1) } else { String::new() };
            let commun = format!("/Type /XObject /Subtype /Image /Width {} /Height {} /BitsPerComponent 8", im.l, im.h);
            objets.push(flux(format!("{commun} /ColorSpace /Device{} {masque} {}", if im.gris { "Gray" } else { "RGB" }, if im.jpeg { "/Filter /DCTDecode" } else { "" }), &im.octets));
            if let Some(m) = &im.masque {
                objets.push(flux(format!("{commun} /ColorSpace /DeviceGray"), m));
            }
        }
        let etats: String = self.etats.iter().enumerate().map(|(i, (a, f))| format!("/G{i} << /ca {0:.2} /CA {0:.2} /BM /{1} >> ", *a as f32 / 100.0, f.nom())).collect();
        for p in &self.pages {
            let images: String = numeros.iter().enumerate().filter(|(i, _)| p.dessin.contains(&format!("/I{i} Do"))).map(|(i, n)| format!("/I{i} {n} 0 R ")).collect();
            let n = objets.len() + 1;
            objets.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [ 0 0 {:.3} {:.3} ] /Contents {} 0 R /Resources << /Font << /F 3 0 R /FB 4 0 R >> /ExtGState << {etats}>> /XObject << {images}>> >> >>", p.l, p.h, n + 1).into_bytes());
            objets.push(flux(String::new(), p.dessin.as_bytes()));
        }
        let mut pdf = b"%PDF-1.6\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut positions = Vec::new();
        for (i, o) in objets.iter().enumerate() {
            positions.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            pdf.extend_from_slice(o);
            pdf.extend_from_slice(b"\nendobj\n");
        }
        let table = pdf.len();
        let mut fin = format!("xref\n0 {}\n0000000000 65535 f \n", objets.len() + 1);
        for p in positions {
            let _ = write!(fin, "{p:010} 00000 n \n");
        }
        let _ = write!(fin, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", objets.len() + 1);
        pdf.extend_from_slice(fin.as_bytes());
        pdf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn largeurs_et_caracteres() {
        assert_eq!(largeur("été", 10.0), largeur("ete", 10.0));
        assert!((largeur("Hello", 10.0) - 22.78).abs() < 0.01);
        assert!(!illisibles("Œuvre à 5 € – « fini » ?"));
        assert!(illisibles("日本"));
    }
}

use crate::convert::{self, Genre};
use crate::{bureau, moteur, pdf};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum P {
    Reorganiser,
    Fusionner,
    Diviser,
    Recadrer,
    Extraire,
    Supprimer,
    Pivoter,
    Couper,
    Planche,
    Livret,
    Affiche,
    Format,
    Annoter,
    Signer,
    Noircir,
    Filigrane,
    Numeroter,
    Entete,
    Remplir,
    Superposer,
    Signets,
    Redresser,
    Gris,
    Inverser,
    Pixelliser,
    Aplatir,
    Compresser,
    Proteger,
    Lire,
    EnWord,
    EnImages,
    Deverrouiller,
    EnTexte,
    EnHtml,
    EnEpub,
    Infos,
    Effacer,
    Reparer,
    Web,
    Comparer,
    Chercher,
    Analyser,
    Creer,
}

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
    PageWeb,
    Pdf(P),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Groupe {
    Pages,
    Contenu,
    Fichier,
    Autre,
    Seul,
}
pub const GROUPES: [(Groupe, &str); 5] = [(Groupe::Autre, "Pour ce fichier"), (Groupe::Pages, "Pages"), (Groupe::Contenu, "Contenu"), (Groupe::Fichier, "Fichier"), (Groupe::Seul, "Sans fichier")];

pub struct DefOutil {
    pub cle: Outil,
    pub titre: &'static str,
    pub sous: &'static str,
    pub icone: &'static str,
    pub groupe: Groupe,
    pub principal: bool,
    pub refus: &'static str,
}

const PDF: &str = "un PDF";
const fn o(cle: Outil, titre: &'static str, sous: &'static str, icone: &'static str, refus: &'static str) -> DefOutil {
    DefOutil { cle, titre, sous, icone, groupe: Groupe::Autre, principal: true, refus }
}
const fn s(cle: Outil, titre: &'static str, sous: &'static str, icone: &'static str) -> DefOutil {
    DefOutil { cle, titre, sous, icone, groupe: Groupe::Seul, principal: true, refus: "" }
}
const fn p(groupe: Groupe, principal: bool, cle: P, titre: &'static str, sous: &'static str, icone: &'static str) -> DefOutil {
    DefOutil { cle: Outil::Pdf(cle), titre, sous, icone, groupe, principal, refus: PDF }
}
use Groupe::{Contenu, Fichier, Pages};

pub const OUTILS: [DefOutil; 53] = [
    o(Outil::Convertir, "Convertir", "Changer le format d'une image, d'une vidéo ou d'un son", FLECHES, "une image, une vidéo ou un son"),
    o(Outil::Fond, "Enlever le fond", "Garder le sujet d'une photo, sans son fond", CISEAUX, "une image"),
    o(Outil::Taille, "Redimensionner", "Agrandir ou réduire une image ou une vidéo", AGRANDIR, "une image ou une vidéo"),
    o(Outil::Couper, "Couper un passage", "Garder un morceau d'une vidéo ou d'un son", COUPE, "une vidéo ou un son"),
    o(Outil::Pdf(P::Creer), "Convertir en PDF", "Word, Excel, PowerPoint, texte et images vers un PDF", DOC, "un document ou une image"),
    o(Outil::Archives, "Archives zip", "Extraire un zip, ou en créer un", CARTON, "un fichier ou un dossier"),
    o(Outil::Securite, "Vérifier un dossier", "Chercher des fichiers dangereux avec Windows Defender", BOUCLIER, "un dossier"),
    o(Outil::Empreintes, "Empreintes", "Vérifier qu'un fichier téléchargé est le bon (SHA-256)", DIESE, "un fichier"),
    s(Outil::Qr, "Créer un QR code", "Un lien, un texte ou un Wi-Fi à scanner", QR),
    s(Outil::Mdp, "Tirer un mot de passe", "Un mot de passe solide, au hasard", CADENAS),
    s(Outil::PageWeb, "Page web vers PDF", "Enregistrer une page internet à partir de son adresse", GLOBE),
    p(Pages, true, P::Reorganiser, "Réorganiser", "Déplacer, tourner, supprimer des pages", DEPLACER),
    p(Pages, true, P::Fusionner, "Fusionner", "Réunir plusieurs PDF, documents ou images en un seul", REUNIR),
    p(Pages, true, P::Diviser, "Diviser", "Faire plusieurs fichiers à partir d'un seul", SEPARER),
    p(Pages, true, P::Recadrer, "Recadrer", "Enlever les marges autour des pages", CADRE),
    p(Pages, false, P::Extraire, "Extraire des pages", "Garder seulement certaines pages", SORTIR),
    p(Pages, false, P::Supprimer, "Supprimer des pages", "Enlever certaines pages", CROIX),
    p(Pages, false, P::Pivoter, "Pivoter", "Tourner des pages d'un quart de tour", TOURNER),
    p(Pages, false, P::Couper, "Couper en deux", "Séparer les doubles pages d'un livre scanné", MOITIE),
    p(Pages, false, P::Planche, "Pages par feuille", "Imprimer 2, 4, 6, 8, 9 ou 16 pages par feuille", GRILLE),
    p(Pages, false, P::Livret, "Livret", "Ranger les pages pour imprimer et plier une brochure", LIVRE),
    p(Pages, false, P::Affiche, "Affiche", "Agrandir une page sur plusieurs feuilles A4", CARREAUX),
    p(Pages, false, P::Format, "Format de page", "Passer les pages en A4, A3, A5 ou Lettre", FORMAT),
    p(Contenu, true, P::Annoter, "Annoter", "Écrire, surligner, dessiner, ajouter une image", CRAYON),
    p(Contenu, true, P::Signer, "Signer", "Dessiner sa signature ou en poser une photo", SIGNATURE),
    p(Contenu, true, P::Noircir, "Noircir", "Cacher pour de bon un nom, un numéro, une adresse", CACHE),
    p(Contenu, true, P::Filigrane, "Filigrane", "Un texte ou un logo en travers des pages", ETIQUETTE),
    p(Contenu, true, P::Numeroter, "Numéroter", "Écrire le numéro sur chaque page", NUMERO),
    p(Contenu, false, P::Entete, "En-tête et pied de page", "Nom, date, titre en haut et en bas des pages", ENTETE),
    p(Contenu, false, P::Remplir, "Remplir un formulaire", "Compléter les cases d'un PDF à remplir", CHAMPS),
    p(Contenu, false, P::Superposer, "Superposer", "Poser un PDF sur un autre, papier à en-tête par exemple", CALQUES),
    p(Contenu, false, P::Signets, "Signets", "La table des matières affichée à gauche du PDF", MARQUE),
    p(Contenu, false, P::Redresser, "Redresser", "Remettre droites des pages scannées de travers", PENCHE),
    p(Contenu, false, P::Gris, "Niveaux de gris", "Enlever les couleurs, par exemple avant d'imprimer", CONTRASTE),
    p(Contenu, false, P::Inverser, "Inverser les couleurs", "Fond noir et texte clair, pour lire le soir", CONTRASTE),
    p(Contenu, false, P::Pixelliser, "Transformer en images", "Pages figées en images : texte ni copiable, ni modifiable", PIXELS),
    p(Contenu, false, P::Aplatir, "Aplatir", "Fixer les annotations et les cases remplies dans la page", APLATIR),
    p(Fichier, true, P::Compresser, "Compresser", "Alléger le fichier pour l'envoyer", COMPRESSER),
    p(Fichier, true, P::Proteger, "Mot de passe", "Demander un mot de passe à l'ouverture", CADENAS),
    p(Fichier, true, P::Lire, "Reconnaître le texte", "Rendre un scan copiable et cherchable (OCR)", LECTURE),
    p(Fichier, true, P::EnWord, "PDF vers Word", "Un fichier .docx à modifier", FLECHES),
    p(Fichier, true, P::EnImages, "PDF vers images", "Une image PNG ou JPG par page", IMAGE),
    p(Fichier, false, P::Deverrouiller, "Déverrouiller", "Enlever le mot de passe que vous connaissez", OUVERT),
    p(Fichier, false, P::EnTexte, "PDF vers texte", "Récupérer le texte seul, en .txt", TEXTE),
    p(Fichier, false, P::EnHtml, "PDF vers HTML", "Une page web", FLECHES),
    p(Fichier, false, P::EnEpub, "PDF vers EPUB", "Un livre numérique pour liseuse", LIVRE),
    p(Fichier, false, P::Infos, "Titre et auteur", "Modifier les informations du fichier", INFO),
    p(Fichier, false, P::Effacer, "Effacer les métadonnées", "Enlever auteur, dates, logiciel utilisé", GOMME),
    p(Fichier, false, P::Reparer, "Réparer", "Récupérer un PDF qui ne s'ouvre plus", CLE),
    p(Fichier, false, P::Web, "Optimiser pour le web", "La première page s'affiche avant la fin du téléchargement", GLOBE),
    p(Fichier, false, P::Comparer, "Comparer", "Voir les mots qui changent entre deux PDF", COMPARER),
    p(Fichier, false, P::Chercher, "Chercher dans des PDF", "Trouver un mot dans plusieurs PDF ou un dossier", LOUPE),
    p(Fichier, false, P::Analyser, "Analyser", "Pages, format, polices, images, signatures", INFO),
];

pub fn definition(cle: Outil) -> Option<&'static DefOutil> {
    OUTILS.iter().find(|o| o.cle == cle)
}
pub fn depuis_nom(nom: &str) -> Option<Outil> {
    let n = nom.to_lowercase();
    OUTILS.iter().map(|o| o.cle).find(|c| format!("{c:?}").to_lowercase() == n || matches!(c, Outil::Pdf(p) if format!("{p:?}").to_lowercase() == n))
}
pub fn correspond(o: &DefOutil, cherche: &str) -> bool {
    pdf::contient(&format!("{} {}", o.titre, o.sous), cherche)
}

pub struct Depose {
    pub chemin: PathBuf,
    pub dossier: bool,
    pub fichier: bool,
    pub zip: bool,
    pub pdf: bool,
    pub document: bool,
    pub genre: Option<Genre>,
}
impl Depose {
    pub fn nouveau(chemin: PathBuf) -> Self {
        let (dossier, fichier, ext) = (chemin.is_dir(), chemin.is_file(), moteur::ext(&chemin));
        Depose { dossier, fichier, zip: fichier && ext == "zip", pdf: fichier && ext == "pdf", document: fichier && bureau::DOCUMENTS.contains(&ext.as_str()), genre: if fichier { convert::genre(&chemin) } else { None }, chemin }
    }
    pub fn nature(&self) -> &'static str {
        match self.genre {
            _ if self.dossier => "dossier",
            _ if self.pdf => "PDF",
            _ if self.zip => "zip",
            _ if self.document => "document",
            Some(Genre::Image) => "image",
            Some(Genre::Video) => "vidéo",
            Some(Genre::Son) => "son",
            None => "fichier",
        }
    }
    pub fn icone(&self) -> &'static str {
        match self.genre {
            _ if self.dossier || self.zip => CARTON,
            Some(Genre::Image) => IMAGE,
            Some(Genre::Video) => COUPE,
            Some(Genre::Son) => SON,
            None => DOC,
        }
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
        Outil::Pdf(P::Creer) => d.document || d.genre == Some(Genre::Image),
        Outil::Pdf(P::Fusionner) => d.pdf || d.document || d.genre == Some(Genre::Image),
        Outil::Pdf(P::Chercher) => d.pdf || d.dossier,
        Outil::Pdf(_) => d.pdf,
        Outil::Qr | Outil::Mdp | Outil::PageWeb | Outil::Accueil => false,
    }
}

pub const DOC: &str = "M6 3h8l4 4v14H6z M14 3v4h4";
const REUNIR: &str = "M4 5h6l3 7-3 7H4 M20 12h-7 M17 9l3 3-3 3";
const SEPARER: &str = "M20 5h-6l-3 7 3 7h6 M11 12H4";
const DEPLACER: &str = "M4 4h6v7H4z M14 13h6v7h-6z M14 6h4v4 M10 18H6v-4";
const TOURNER: &str = "M19 12c0 3.9-3.1 7-7 7s-7-3.1-7-7 3.1-7 7-7c2 0 3.7.8 5 2l2 2 M19 4v5h-5";
pub const CADENAS: &str = "M5 10h14v11H5z M8 10V7c0-2.2 1.8-4 4-4s4 1.8 4 4v3";
const OUVERT: &str = "M5 10h14v11H5z M8 10V7c0-2.2 1.8-4 4-4 1.9 0 3.4 1.3 3.9 3";
const SIGNATURE: &str = "M3 17c4-10 7-12 8-9s-5 9-2 9 4-5 6-5 0 4 6 3 M3 21h18";
const CACHE: &str = "M4 6h16 M4 18h10 M4 11h12 M4 12h12 M4 13h12";
const COMPRESSER: &str = "M12 3v6 M9 6l3 3 3-3 M12 21v-6 M9 18l3-3 3 3 M4 12h16";
const LECTURE: &str = "M4 8V4h4 M20 8V4h-4 M4 16v4h4 M20 16v4h-4 M8 9h8 M12 9v7";
const FLECHES: &str = "M4 8h14l-3-3 M20 16H6l3 3";
pub const IMAGE: &str = "M3 5h18v14H3z M4 17l5-5 4 4 3-3 4 4";
const ETIQUETTE: &str = "M4 4h8l8 8-8 8-8-8z M8.2 8.2h.6";
pub const LOUPE: &str = "M10.5 4.5c3.3 0 6 2.7 6 6s-2.7 6-6 6-6-2.7-6-6 2.7-6 6-6z M15 15l5 5";
const CRAYON: &str = "M4 20l1-5L16 4l4 4L9 19z";
const CADRE: &str = "M7 3v14h14 M3 7h14v14";
const MOITIE: &str = "M5 4h14v16H5z M12 2v20";
const GRILLE: &str = "M4 4h7v7H4z M13 4h7v7h-7z M4 13h7v7H4z M13 13h7v7h-7z";
const LIVRE: &str = "M12 6c-2-1.5-5-2-8-2v14c3 0 6 .5 8 2 2-1.5 5-2 8-2V4c-3 0-6 .5-8 2z M12 6v14";
const CARREAUX: &str = "M3 5h18v14H3z M9 5v14 M15 5v14 M3 12h18";
const FORMAT: &str = "M5 3h14v18H5z M9 9l6 6 M9 12V9h3 M15 12v3h-3";
const CHAMPS: &str = "M4 5h16v5H4z M4 14h16v5H4z M7 7.5h5";
const NUMERO: &str = "M6 3h12v18H6z M10 17h4";
const ENTETE: &str = "M5 3h14v18H5z M8 7h8 M8 17h8";
const CALQUES: &str = "M4 4h11v11H4z M9 15v5h11V9h-5";
const MARQUE: &str = "M7 3h10v18l-5-4-5 4z";
const PENCHE: &str = "M6 5l12-2 2 16-12 2z";
const CONTRASTE: &str = "M12 4c4.400 0 8 3.600 8 8s-3.600 8-8 8-8-3.600-8-8 3.600-8 8-8z M12 4v16 M15 5v14 M18 7.200v9.600";
const INFO: &str = "M12 4c4.400 0 8 3.600 8 8s-3.600 8-8 8-8-3.600-8-8 3.600-8 8-8z M12 11v5 M12 7.800v.4";
const GOMME: &str = "M9 20l-5-5L14 5l6 6-9 9z M9 10l6 6 M9 20h11";
const TEXTE: &str = "M6 3h8l4 4v14H6z M9 10h6 M9 13.500h6 M9 17h4";
const CLE: &str = "M20 7l-3.500 3.500-3-3L17 4c-3-1-6 1-6 4 0 .7.1 1.300.4 2L4 17.500 6.500 20l7.500-7.400c3.500 1.500 7-1.600 6-5.600z";
const APLATIR: &str = "M4 17h16 M4 21h16 M12 3v10 M8 9l4 4 4-4";
const PIXELS: &str = "M4 4h16v16H4z M12 4v16 M4 12h16";
pub const GLOBE: &str = "M12 4c4.400 0 8 3.600 8 8s-3.600 8-8 8-8-3.600-8-8 3.600-8 8-8z M4 12h16 M12 4c3.500 3 3.500 13 0 16 M12 4c-3.500 3-3.500 13 0 16";
const COMPARER: &str = "M4 4h7v16H4z M13 4h7v16h-7z";
pub const BOUCLIER: &str = "M12 3l8 3v6c0 4-3 7-8 9-5-2-8-5-8-9V6z";
const CISEAUX: &str = "M6 4.500c1.400 0 2.500 1.100 2.500 2.500S7.400 9.500 6 9.500 3.500 8.400 3.500 7 4.600 4.500 6 4.500z M6 14.500c1.400 0 2.500 1.100 2.500 2.500S7.400 19.500 6 19.500 3.500 18.400 3.500 17s1.100-2.500 2.500-2.500z M8 8.500l12 9 M8 15.500l12-9";
const AGRANDIR: &str = "M4 9v11h16V4h-5 M4 4h6 M4 4v5 M4 4l9 9";
const COUPE: &str = "M6 4v16 M18 4v16 M6 12h12 M3 4h3 M3 20h3 M18 4h3 M18 20h3";
pub const CARTON: &str = "M4 5h16v4H4z M5 9v11h14V9 M10 13h4";
const QR: &str = "M4 4h6v6H4z M14 4h6v6h-6z M4 14h6v6H4z M14 14h3v3 M20 14v6h-6";
pub const DIESE: &str = "M9 4L7 20 M17 4l-2 16 M4 9h16 M4 15h16";
const SON: &str = "M9 18V5l10-2v13 M9 18c0 1.400-1.100 2.500-2.500 2.500S4 19.400 4 18s1.100-2.500 2.500-2.500S9 16.600 9 18z M19 16c0 1.400-1.100 2.500-2.500 2.500S14 17.400 14 16s1.100-2.500 2.500-2.500S19 14.600 19 16z";
const SORTIR: &str = "M12 3H5v18h14v-8 M11 13l9-9 M14 4h6v6";
const CROIX: &str = "M6 3h12v18H6z M9.500 9.500l5 5 M14.500 9.500l-5 5";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_complet() {
        for (i, o) in OUTILS.iter().enumerate() {
            assert!(OUTILS[..i].iter().all(|x| x.cle != o.cle && x.titre != o.titre), "{} en double", o.titre);
            assert_eq!(depuis_nom(&format!("{:?}", o.cle)), Some(o.cle));
            assert!(!crate::dessin::trace(o.icone).is_empty(), "{}", o.titre);
        }
        assert_eq!(OUTILS.iter().filter(|o| matches!(o.cle, Outil::Pdf(_))).count(), 43);
        let trouve = |q: &str| OUTILS.iter().filter(|o| correspond(o, q)).map(|o| o.cle).collect::<Vec<_>>();
        assert_eq!(trouve("ocr"), [Outil::Pdf(P::Lire)]);
        assert!(trouve("word").contains(&Outil::Pdf(P::EnWord)) && trouve("numeroter") == [Outil::Pdf(P::Numeroter)]);
    }
}

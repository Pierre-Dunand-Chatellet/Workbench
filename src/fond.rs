//! Enlever le fond d'une image : modèle u2net (176 Mo) exécuté par ONNX Runtime.
//! `onnxruntime.dll` est livrée à côté du .exe et chargée à l'exécution seulement.
use crate::convert;
use crate::moteur::{self, stop, Erreur, Res, SANS_FENETRE};
use image::{imageops, DynamicImage, GrayImage, ImageDecoder, ImageEncoder, RgbaImage};
use ort::session::Session;
use ort::value::Tensor;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Le modèle fin. Le petit (u2netp, 4,7 Mo) a été essayé et rejeté : découpe trop grossière.
const MODELE: &str = "u2net";
const URL: &str = "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net.onnx";
/// Mo, vérifié sur l'URL : c'est ce chiffre que l'interface annonce.
pub const TAILLE_MODELE: u64 = 176;
const TAILLE_MINI: u64 = 100 << 20;
const TAILLE_EXACTE: u64 = 175_997_641;
/// Normalisation attendue par u2net, et son côté de travail : 320 × 320 quelle que soit la photo.
const MOYENNE: [f32; 3] = [0.485, 0.456, 0.406];
const ECART: [f32; 3] = [0.229, 0.224, 0.225];
const COTE: u32 = 320;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fond {
    Transparent,
    Blanc,
    Creme,
}

// l'environnement doit vivre aussi longtemps que la session
static SESSION: Mutex<Option<(ort::environment::Environment, Session)>> = Mutex::new(None);

fn maison() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
}

/// Un .onnx tronqué par une coupure réseau fait planter onnxruntime avec un message
/// incompréhensible : on refuse tout fichier trop petit.
fn entier(p: &Path) -> bool {
    p.metadata().is_ok_and(|m| m.len() >= TAILLE_MINI)
}

/// Où est le .onnx ? On reprend les emplacements de rembg, qui l'a peut-être déjà téléchargé.
fn fichier_modele() -> PathBuf {
    let dossier = std::env::var_os("U2NET_HOME").map(PathBuf::from).unwrap_or_else(|| maison().join(".u2net"));
    let ici = dossier.join(format!("{MODELE}.onnx"));
    let rembg = maison().join(".rembg").join("models").join(MODELE).join(format!("{MODELE}.onnx"));
    if !entier(&ici) && entier(&rembg) {
        rembg
    } else {
        ici
    }
}

/// Le modèle est-il déjà sur le disque, et entier ? Sinon le premier détourage le télécharge.
pub fn modele_pret() -> bool {
    entier(&fichier_modele())
}
pub fn modele_charge() -> bool {
    SESSION.lock().is_ok_and(|s| s.is_some())
}

/// Télécharge le modèle avec curl.exe (livré avec Windows 10 et 11). On écrit dans un .part,
/// renommé seulement une fois complet : une coupure ne laisse jamais un .onnx tronqué.
fn telecharger(dst: &Path, progress: &dyn Fn(f32)) -> Res<()> {
    if let Some(d) = dst.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("dossier du modèle impossible à créer : {e}"))?;
    }
    let tmp = dst.with_extension("part");
    let mut enfant = std::process::Command::new("curl.exe")
        .args(["-L", "-f", "-s", "--connect-timeout", "30", "-o"])
        .arg(&tmp)
        .arg(URL)
        .creation_flags(SANS_FENETRE)
        .spawn()
        .map_err(|e| format!("téléchargement impossible (curl.exe) : {e}"))?;
    let etat = loop {
        if let Ok(Some(e)) = enfant.try_wait() {
            break e;
        }
        if moteur::annule() {
            let _ = enfant.kill();
            let _ = enfant.wait();
            let _ = std::fs::remove_file(&tmp);
            return Err(Erreur::Annule);
        }
        progress((tmp.metadata().map_or(0, |m| m.len()) as f32 / TAILLE_EXACTE as f32).min(1.0));
        std::thread::sleep(std::time::Duration::from_millis(250));
    };
    let recu = tmp.metadata().map_or(0, |m| m.len());
    if !etat.success() || recu < TAILLE_MINI {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("téléchargement du modèle interrompu ({} Mo reçus sur {TAILLE_MODELE}). Vérifiez la connexion et réessayez.", recu >> 20).into());
    }
    std::fs::rename(&tmp, dst).map_err(|e| format!("modèle impossible à enregistrer : {e}"))?;
    Ok(())
}

/// Charge le modèle (et le télécharge s'il manque). Le verrou évite deux chargements en
/// parallèle quand on clique pendant le préchauffage.
pub fn precharger(progress: &dyn Fn(f32)) -> Res<()> {
    let mut s = SESSION.lock().map_err(|_| "le chargement du modèle a planté, relancez Workbench")?;
    if s.is_some() {
        return Ok(());
    }
    let fichier = fichier_modele();
    if !entier(&fichier) {
        telecharger(&fichier, progress)?;
    }
    let dll = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("onnxruntime.dll"))).filter(|p| p.is_file());
    let Some(dll) = dll else {
        return Err("onnxruntime.dll est introuvable à côté de Workbench.exe : le détourage en a besoin.".into());
    };
    let env = ort::init_from(&dll).map_err(|e| format!("onnxruntime.dll illisible : {e}"))?.build().map_err(|e| format!("ONNX Runtime ne démarre pas : {e}"))?;
    let session = Session::builder(&env)
        .and_then(|mut b| b.commit_from_file(&fichier))
        .map_err(|e| format!("modèle de détourage illisible ({}) : {e}", fichier.display()))?;
    *s = Some((env, session));
    Ok(())
}

/// Ouvre une image redressée (orientation EXIF appliquée) avec son profil de couleurs.
/// Ce que la crate `image` ne lit pas (avif, heic) passe d'abord par ffmpeg.
fn ouvrir(src: &Path) -> Res<(DynamicImage, Option<Vec<u8>>)> {
    let direct = || -> image::ImageResult<(DynamicImage, Option<Vec<u8>>)> {
        let mut d = image::ImageReader::open(src)?.with_guessed_format()?.into_decoder()?;
        let icc = d.icc_profile().ok().flatten();
        let orientation = d.orientation().ok();
        let mut im = DynamicImage::from_decoder(d)?;
        if let Some(o) = orientation {
            im.apply_orientation(o);
        }
        Ok((im, icc))
    };
    if let Ok(r) = direct() {
        return Ok(r);
    }
    let tmp = std::env::temp_dir().join(format!("workbench_fond_{}.png", std::process::id()));
    convert::vignette(src, &tmp, u32::MAX >> 4, None).map_err(|e| match e {
        Erreur::Msg(m) => Erreur::Msg(format!("image illisible : {m}")),
        a => a,
    })?;
    let r = (|| {
        let mut d = image::ImageReader::open(&tmp)?.into_decoder()?;
        let icc = d.icc_profile().ok().flatten();
        Ok((DynamicImage::from_decoder(d)?, icc))
    })();
    let _ = std::fs::remove_file(&tmp);
    r.map_err(|e: image::ImageError| format!("image illisible : {e}").into())
}

/// Silhouette du sujet, en niveaux de gris à la taille de l'image (même calcul que rembg).
fn masque(img: &RgbaImage) -> Res<GrayImage> {
    let petite = imageops::resize(img, COTE, COTE, imageops::FilterType::Lanczos3);
    let maxi = petite.pixels().flat_map(|p| [p[0], p[1], p[2]]).max().unwrap_or(1).max(1) as f32;
    let n = (COTE * COTE) as usize;
    let mut entree = vec![0f32; 3 * n];
    for (i, px) in petite.pixels().enumerate() {
        for c in 0..3 {
            entree[c * n + i] = (px[c] as f32 / maxi - MOYENNE[c]) / ECART[c];
        }
    }
    let mut s = SESSION.lock().map_err(|_| "le modèle a planté, relancez Workbench")?;
    let (_, session) = s.as_mut().ok_or("modèle non chargé")?;
    let erreur = |e: ort::Error| Erreur::Msg(format!("détourage impossible : {e}"));
    let tenseur = Tensor::from_array(([1usize, 3, COTE as usize, COTE as usize], entree)).map_err(erreur)?;
    let sorties = session.run(ort::inputs![tenseur]).map_err(erreur)?;
    let (_, brut) = sorties[0].try_extract_tensor::<f32>().map_err(erreur)?;
    let brut = brut.get(..n).ok_or("détourage impossible : sortie du modèle trop courte")?;
    let (mini, maxi) = brut.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let echelle = 255.0 / (maxi - mini).max(1e-6);
    let gris = GrayImage::from_raw(COTE, COTE, brut.iter().map(|v| ((v - mini) * echelle) as u8).collect()).unwrap();
    Ok(imageops::resize(&gris, img.width(), img.height(), imageops::FilterType::Lanczos3))
}

pub fn detourer(src: &Path, dst_png: &Path, fond: Fond, adoucir: u32, progress: &dyn Fn(f32)) -> Res<PathBuf> {
    stop()?;
    progress(0.05);
    precharger(&|_| {})?; // déjà fait à l'ouverture du panneau, sauf si on va trop vite
    progress(0.3);
    stop()?;
    let (img, icc) = ouvrir(src)?;
    let mut rgba: RgbaImage = img.to_rgba8();
    progress(0.45);
    let mut alpha = masque(&rgba)?;
    progress(0.8);
    stop()?;
    // le masque multiplie la transparence d'origine ; les couleurs ne sont pas touchées
    // (les assombrir aussi, comme le fait rembg, laisse un liseré sombre sur fond clair)
    for (a, px) in alpha.pixels_mut().zip(rgba.pixels()) {
        a[0] = (a[0] as u16 * px[3] as u16 / 255) as u8;
    }
    if adoucir > 0 {
        alpha = imageops::blur(&alpha, adoucir as f32 / 5.0);
    }
    let couleur = match fond {
        Fond::Transparent => None,
        Fond::Blanc => Some([255u8, 255, 255]),
        Fond::Creme => Some([0xFA, 0xF3, 0xE8]),
    };
    for (px, a) in rgba.pixels_mut().zip(alpha.pixels()) {
        match couleur {
            None => px[3] = a[0],
            Some(f) => {
                let t = a[0] as u32;
                for c in 0..3 {
                    px[c] = ((px[c] as u32 * t + f[c] as u32 * (255 - t) + 127) / 255) as u8;
                }
                px[3] = 255;
            }
        }
    }
    let sortie = if couleur.is_some() { DynamicImage::ImageRgba8(rgba).to_rgb8().into() } else { DynamicImage::ImageRgba8(rgba) };
    if let Some(d) = dst_png.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("dossier de sortie impossible à créer : {e}"))?;
    }
    let ecrire = || -> image::ImageResult<()> {
        let f = std::io::BufWriter::new(std::fs::File::create_new(dst_png)?);
        let mut enc = image::codecs::png::PngEncoder::new(f);
        if let Some(p) = icc {
            // sans le profil, une photo prise en Display P3 (iPhone) est relue comme du sRGB
            // et les couleurs se décalent
            let _ = enc.set_icc_profile(p);
        }
        enc.write_image(sortie.as_bytes(), sortie.width(), sortie.height(), sortie.color().into())
    };
    if let Err(e) = ecrire() {
        let _ = std::fs::remove_file(dst_png);
        return Err(format!("écriture impossible : {e}").into());
    }
    progress(1.0);
    Ok(dst_png.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::tests::{dossier, fabriquer};

    /// A besoin du modèle déjà téléchargé et de onnxruntime.dll à côté de l'exécutable de test :
    /// sans eux le test le dit et passe (il ne télécharge pas 176 Mo tout seul).
    #[test]
    fn detoure_un_disque_sur_fond_uni() {
        let dll = std::env::current_exe().unwrap().parent().unwrap().join("onnxruntime.dll");
        if !modele_pret() || !dll.is_file() {
            eprintln!("détourage NON TESTÉ : modèle ou {dll:?} absent");
            return;
        }
        let d = dossier("fond");
        let src = d.join("disque.png");
        // un disque rouge net au centre d'un fond gris : le sujet évident
        fabriquer(&src, &["-f", "lavfi", "-i", "color=c=gray:s=400x300", "-vf", "geq=r='if(lt(hypot(X-200,Y-150),90),220,128)':g='if(lt(hypot(X-200,Y-150),90),30,128)':b='if(lt(hypot(X-200,Y-150),90),30,128)'", "-frames:v", "1"]);
        let sortie = detourer(&src, &d.join("s.png"), Fond::Transparent, 0, &|_| {}).unwrap();
        let im = image::open(&sortie).unwrap().to_rgba8();
        assert_eq!(im.dimensions(), (400, 300));
        assert!(im.get_pixel(200, 150)[3] > 200, "le centre du sujet doit rester opaque");
        assert!(im.get_pixel(5, 5)[3] < 60, "le coin du fond doit devenir transparent");
        assert_eq!(im.get_pixel(200, 150)[0], 220, "les couleurs du sujet ne bougent pas");
        // fond blanc : image opaque, coin blanc ; et jamais d'écrasement
        let blanc = detourer(&src, &d.join("b.png"), Fond::Blanc, 3, &|_| {}).unwrap();
        let im = image::open(&blanc).unwrap();
        assert!(!im.color().has_alpha() && im.to_rgb8().get_pixel(5, 5)[0] > 230);
        assert!(detourer(&src, &d.join("b.png"), Fond::Blanc, 0, &|_| {}).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}

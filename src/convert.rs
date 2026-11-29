use crate::moteur::{self, ext, fin_de, Erreur, Res, SANS_FENETRE};
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

pub const IMAGES: [&str; 8] = ["png", "jpg", "jpeg", "webp", "avif", "gif", "bmp", "tiff"];
pub const IMAGES_LUES: [&str; 2] = ["heic", "heif"];
pub const VIDEOS: [&str; 6] = ["mp4", "webm", "mkv", "mov", "avi", "gif"];
pub const SONS: [&str; 7] = ["mp3", "wav", "flac", "ogg", "m4a", "aac", "opus"];
const FIXES: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "tiff"];

const DELAI: Duration = Duration::from_secs(3600);
pub const MAX_COTE: u32 = 65500;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Genre {
    Image,
    Video,
    Son,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Qualite {
    Rapide,
    Normale,
    Haute,
}

#[derive(Clone, Default, Debug)]
pub struct Info {
    pub l: Option<u32>,
    pub h: Option<u32>,
    pub duree: Option<f64>,
    pub son: bool,
}

fn outil(nom: &str) -> PathBuf {
    let local = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("ffmpeg").join(format!("{nom}.exe"))));
    match local {
        Some(p) if p.is_file() => p,
        _ => PathBuf::from(nom),
    }
}
pub fn ffmpeg() -> &'static Path {
    static F: OnceLock<PathBuf> = OnceLock::new();
    F.get_or_init(|| outil("ffmpeg"))
}
fn ffprobe() -> &'static Path {
    static F: OnceLock<PathBuf> = OnceLock::new();
    F.get_or_init(|| outil("ffprobe"))
}
pub fn ffmpeg_present() -> bool {
    static P: OnceLock<bool> = OnceLock::new();
    *P.get_or_init(|| Command::new(ffmpeg()).arg("-version").creation_flags(SANS_FENETRE).output().is_ok_and(|o| o.status.success()))
}

pub fn anime(p: &Path) -> bool {
    use image::AnimationDecoder;
    if ext(p) != "gif" {
        return false;
    }
    let Ok(f) = std::fs::File::open(p) else { return false };
    image::codecs::gif::GifDecoder::new(std::io::BufReader::new(f)).is_ok_and(|d| d.into_frames().take(2).filter(|f| f.is_ok()).count() == 2)
}

pub fn genre(p: &Path) -> Option<Genre> {
    let e = ext(p);
    let e = e.as_str();
    if e == "gif" {
        return Some(if anime(p) { Genre::Video } else { Genre::Image });
    }
    if IMAGES.contains(&e) || IMAGES_LUES.contains(&e) {
        Some(Genre::Image)
    } else if VIDEOS.contains(&e) {
        Some(Genre::Video)
    } else if SONS.contains(&e) {
        Some(Genre::Son)
    } else {
        None
    }
}

pub fn est_media(nom: &str) -> bool {
    let e = ext(Path::new(nom));
    let e = e.as_str();
    IMAGES.contains(&e) || IMAGES_LUES.contains(&e) || VIDEOS.contains(&e) || SONS.contains(&e)
}

fn grille_heif(p: &Path) -> Option<(u32, u32)> {
    if !IMAGES_LUES.contains(&ext(p).as_str()) {
        return None;
    }
    let sortie = Command::new(ffprobe()).args(["-v", "error", "-show_stream_groups", "-of", "json"]).arg(p).creation_flags(SANS_FENETRE).output().ok()?;
    let j: serde_json::Value = serde_json::from_slice(&sortie.stdout).ok()?;
    let c = &j["stream_groups"][0]["components"][0];
    let (l, h) = (c["width"].as_u64()? as u32, c["height"].as_u64()? as u32);
    let rot = c["side_data_list"].as_array().and_then(|s| s.iter().find_map(|d| d["rotation"].as_f64())).unwrap_or(0.0);
    Some(if (rot.round() as i64).rem_euclid(180) == 90 { (h, l) } else { (l, h) })
}

fn filtrer(src: &Path, filtre: &str) -> Vec<OsString> {
    if grille_heif(src).is_some() {
        s(&["-filter_complex", &format!("[0:g:0]{filtre}[v]"), "-map", "[v]"])
    } else {
        s(&["-vf", filtre])
    }
}

pub fn sonder(p: &Path, g: Genre) -> Info {
    let mut info = Info { son: true, ..Default::default() };
    let sortie = Command::new(ffprobe())
        .args(["-v", "error", "-show_entries", "stream=codec_type,width,height:stream_side_data=rotation:format=duration:frame_side_data=rotation"])
        .args(["-show_frames", "-read_intervals", "%+#1", "-of", "json"])
        .arg(p)
        .creation_flags(SANS_FENETRE)
        .output();
    let Ok(sortie) = sortie else { return info };
    let Ok(j) = serde_json::from_slice::<serde_json::Value>(&sortie.stdout) else { return info };
    if !sortie.status.success() {
        return info;
    }
    let vide = Vec::new();
    let pistes = j["streams"].as_array().unwrap_or(&vide);
    info.son = pistes.iter().any(|s| s["codec_type"] == "audio");
    let rotation = |v: &serde_json::Value| v["side_data_list"].as_array().and_then(|l| l.iter().find_map(|d| d["rotation"].as_f64()));
    if let Some(v) = pistes.iter().find(|s| s["codec_type"] == "video" && s["width"].is_u64()) {
        let (mut l, mut h) = (v["width"].as_u64().unwrap_or(0) as u32, v["height"].as_u64().unwrap_or(0) as u32);
        let rot = rotation(v).or_else(|| j["frames"].as_array().and_then(|f| f.first()).and_then(rotation)).unwrap_or(0.0);
        if (rot.round() as i64).rem_euclid(180) == 90 {
            std::mem::swap(&mut l, &mut h);
        }
        if l > 0 && h > 0 {
            (info.l, info.h) = (Some(l), Some(h));
        }
    }
    if let Some((l, h)) = grille_heif(p) {
        (info.l, info.h) = (Some(l), Some(h));
    }
    if g != Genre::Image {
        info.duree = j["format"]["duration"].as_str().and_then(|d| d.parse().ok()).filter(|d: &f64| *d > 0.0);
    }
    info
}

pub fn cibles(p: &Path, g: Genre, son: bool) -> Vec<&'static str> {
    let source = ext(p).replace("jpeg", "jpg");
    let mut v: Vec<&'static str> = match g {
        Genre::Image if IMAGES_LUES.contains(&source.as_str()) => ["jpg"].iter().chain(IMAGES.iter()).copied().collect(),
        Genre::Image => IMAGES.to_vec(),
        Genre::Video if source == "gif" => IMAGES.iter().chain(VIDEOS.iter()).copied().collect(),
        Genre::Video => VIDEOS.iter().chain(if son { SONS.iter() } else { [].iter() }).copied().collect(),
        Genre::Son => SONS.to_vec(),
    };
    let mut vus = Vec::new();
    v.retain(|e| *e != "jpeg" && *e != source && !vus.contains(e) && {
        vus.push(*e);
        true
    });
    v
}

fn s(v: &[&str]) -> Vec<OsString> {
    v.iter().map(OsString::from).collect()
}

fn q_img(q: Qualite) -> &'static str {
    match q {
        Qualite::Rapide => "12",
        Qualite::Normale => "5",
        Qualite::Haute => "2",
    }
}
fn q_webp(q: Qualite) -> &'static str {
    match q {
        Qualite::Rapide => "65",
        Qualite::Normale => "82",
        Qualite::Haute => "95",
    }
}
fn q_vid(q: Qualite) -> &'static str {
    match q {
        Qualite::Rapide => "32",
        Qualite::Normale => "23",
        Qualite::Haute => "18",
    }
}
fn q_son(q: Qualite) -> &'static str {
    match q {
        Qualite::Rapide => "96k",
        Qualite::Normale => "192k",
        Qualite::Haute => "320k",
    }
}

fn args_image(cible: &str, q: Qualite) -> Vec<OsString> {
    match cible {
        "jpg" | "jpeg" => s(&["-q:v", q_img(q)]),
        "webp" => s(&["-quality", q_webp(q)]),
        "avif" => s(&["-crf", q_img(q)]),
        _ => vec![],
    }
}

const PAIR: &str = "scale=trunc(iw/2)*2:trunc(ih/2)*2";

fn args_video(cible: &str, q: Qualite, filtre: Option<&str>) -> Vec<OsString> {
    match cible {
        "mp4" | "mkv" | "mov" | "avi" | "webm" => {
            let mut a = s(&["-vf", filtre.unwrap_or(PAIR), "-pix_fmt", "yuv420p"]);
            if cible == "webm" {
                a.extend(s(&["-c:v", "libvpx-vp9", "-crf", q_vid(q), "-b:v", "0", "-c:a", "libopus"]));
                return a;
            }
            a.extend(s(&["-c:v", "libx264", "-preset", "veryfast", "-crf", q_vid(q), "-c:a", if cible == "avi" { "libmp3lame" } else { "aac" }]));
            if cible == "mp4" || cible == "mov" {
                a.extend(s(&["-movflags", "+faststart"]));
            }
            a
        }
        "gif" => s(&["-vf", filtre.unwrap_or("fps=12,scale=480:-1:flags=lanczos"), "-an"]),
        _ => vec![],
    }
}

fn args_son(cible: &str, q: Qualite) -> Vec<OsString> {
    match cible {
        "mp3" => s(&["-c:a", "libmp3lame", "-b:a", q_son(q)]),
        "aac" | "m4a" => s(&["-c:a", "aac", "-b:a", q_son(q)]),
        "ogg" => s(&["-c:a", "libvorbis", "-b:a", q_son(q)]),
        "opus" => s(&["-c:a", "libopus", "-b:a", q_son(q)]),
        "wav" => s(&["-c:a", "pcm_s16le"]),
        "flac" => s(&["-c:a", "flac"]),
        _ => vec![],
    }
}

fn executer(mut args: Vec<OsString>, dst: &Path, duree: Option<f64>, progress: &dyn Fn(f32)) -> Res<PathBuf> {
    if !ffmpeg_present() {
        return Err("ffmpeg est introuvable : il doit être dans le dossier « ffmpeg » à côté de Workbench.exe, ou dans le PATH.".into());
    }
    if let Some(d) = dst.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("dossier de sortie impossible à créer : {e}"))?;
    }
    if duree.is_some() {
        args.extend(s(&["-progress", "pipe:1", "-nostats"]));
    }
    let mut cmd = Command::new(ffmpeg());
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-nostdin"]).args(args).arg(dst);
    let sortie = moteur::lancer(&mut cmd, DELAI, |ligne| {
        if let (Some(d), Some(v)) = (duree, ligne.strip_prefix("out_time_us=").or_else(|| ligne.strip_prefix("out_time_ms="))) {
            if let Ok(us) = v.parse::<f64>() {
                progress((us / (d * 1e6)).clamp(0.0, 1.0) as f32);
            }
        }
    });
    let sortie = match sortie {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_file(dst);
            return Err(e);
        }
    };
    let echec = |m: String| {
        let _ = std::fs::remove_file(dst);
        Err(Erreur::Msg(m))
    };
    if sortie.expire {
        return echec(format!("opération trop longue (> {} s)", DELAI.as_secs()));
    }
    if sortie.code != Some(0) {
        return echec(format!("ffmpeg a échoué (code {}) : {}", sortie.code.map_or("?".into(), |c| c.to_string()), fin_de(&sortie.stderr)));
    }
    if !dst.metadata().is_ok_and(|m| m.len() > 0) {
        return echec(format!("fichier de sortie absent ou vide : {}", fin_de(&sortie.stderr)));
    }
    progress(1.0);
    Ok(dst.to_path_buf())
}

pub fn convertir(src: &Path, dst: &Path, g: Genre, info: &Info, q: Qualite, progress: &dyn Fn(f32)) -> Res<PathBuf> {
    let cible = ext(dst);
    let cible = cible.as_str();
    if !cibles(src, g, info.son).contains(&cible) {
        if g == Genre::Video && SONS.contains(&cible) {
            return Err("cette vidéo n'a pas de piste son à extraire".into());
        }
        return Err(format!("format cible « .{cible} » non géré pour ce fichier").into());
    }
    let mut a = vec!["-i".into(), src.as_os_str().to_os_string()];
    if SONS.contains(&cible) {
        if g == Genre::Video {
            a.push("-vn".into());
        }
        a.extend(args_son(cible, q));
    } else if FIXES.contains(&cible) {
        a.extend(s(&["-update", "1", "-frames:v", "1"]));
        a.extend(args_image(cible, q));
    } else if g == Genre::Video && VIDEOS.contains(&cible) {
        a.extend(args_video(cible, q, None));
    } else {
        a.extend(args_image(cible, q));
    }
    if info.duree.is_none() {
        progress(0.5);
    }
    executer(a, dst, info.duree, progress)
}

pub fn ext_sortie(src: &Path) -> String {
    let e = ext(src);
    if IMAGES_LUES.contains(&e.as_str()) {
        "jpg".into()
    } else {
        e
    }
}

pub fn redimensionner(src: &Path, dst: &Path, g: Genre, l: u32, h: u32, duree: Option<f64>, progress: &dyn Fn(f32)) -> Res<PathBuf> {
    let cible = ext(dst);
    let cible = cible.as_str();
    let (mut l, mut h) = (l.max(1), h.max(1));
    let mut a = vec!["-i".into(), src.as_os_str().to_os_string()];
    if g == Genre::Video && VIDEOS.contains(&cible) {
        if cible != "gif" {
            (l, h) = ((l - l % 2).max(2), (h - h % 2).max(2));
        }
        a.extend(args_video(cible, Qualite::Normale, Some(&format!("scale={l}:{h}:flags=lanczos"))));
        return executer(a, dst, duree, progress);
    }
    if matches!(cible, "jpg" | "jpeg") && l.max(h) > MAX_COTE {
        return Err(format!("un JPEG ne peut pas dépasser 65 500 pixels de côté (vous demandez {}). Réduisez l'agrandissement.", l.max(h)).into());
    }
    progress(0.3);
    a.extend(s(&["-update", "1", "-frames:v", "1"]));
    a.extend(filtrer(src, &format!("scale={l}:{h}:flags=lanczos")));
    a.extend(args_image(cible, Qualite::Haute));
    executer(a, dst, None, progress)
}

pub fn couper(src: &Path, dst: &Path, g: Genre, debut: f64, fin: f64, precis: bool, progress: &dyn Fn(f32)) -> Res<PathBuf> {
    if fin - debut < 0.05 {
        return Err("le passage à garder est vide : la fin doit venir après le début".into());
    }
    let cible = ext(dst);
    let mut a = s(&["-ss", &format!("{debut:.3}"), "-t", &format!("{:.3}", fin - debut), "-i"]);
    a.push(src.as_os_str().to_os_string());
    if !precis {
        a.extend(s(&["-c", "copy", "-avoid_negative_ts", "make_zero"]));
    } else if g == Genre::Video {
        a.extend(args_video(&cible, Qualite::Haute, None));
    } else {
        a.extend(args_son(&cible, Qualite::Haute));
    }
    executer(a, dst, Some(fin - debut), progress)
}

pub fn vignette(src: &Path, dst_png: &Path, max: u32, a: Option<f64>) -> Res<PathBuf> {
    let mut args = Vec::new();
    if let Some(t) = a {
        args.extend(s(&["-ss", &format!("{t:.3}")]));
    }
    args.push("-i".into());
    args.push(src.as_os_str().to_os_string());
    args.extend(s(&["-update", "1", "-frames:v", "1"]));
    args.extend(filtrer(src, &format!("scale=w='min(iw,{max})':h='min(ih,{max})':force_original_aspect_ratio=decrease")));
    executer(args, dst_png, None, &|_| {})
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wb_test_{nom}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    pub fn fabriquer(dst: &Path, args: &[&str]) {
        let ok = Command::new(ffmpeg()).args(["-y", "-hide_banner", "-loglevel", "error"]).args(args).arg(dst).status().unwrap().success();
        assert!(ok, "ffmpeg n'a pas fabriqué {dst:?}");
    }
    fn rien(_: f32) {}

    #[test]
    fn familles_et_cibles() {
        let d = dossier("familles");
        assert_eq!(genre(Path::new("a.PNG")), Some(Genre::Image));
        assert_eq!(genre(Path::new("a.heic")), Some(Genre::Image));
        assert_eq!(genre(Path::new("a.mkv")), Some(Genre::Video));
        assert_eq!(genre(Path::new("a.opus")), Some(Genre::Son));
        assert_eq!(genre(Path::new("a.txt")), None);
        let c = cibles(Path::new("a.jpeg"), Genre::Image, false);
        assert!(!c.contains(&"jpg") && !c.contains(&"jpeg") && c.contains(&"png"));
        assert_eq!(cibles(Path::new("a.HEIC"), Genre::Image, false)[..2], ["jpg", "png"]);
        assert!(!cibles(Path::new("a.mp4"), Genre::Video, false).contains(&"mp3"));
        assert!(cibles(Path::new("a.mp4"), Genre::Video, true).contains(&"mp3"));
        let g = d.join("anim.gif");
        fabriquer(&g, &["-f", "lavfi", "-i", "testsrc=duration=1:size=65x33:rate=5"]);
        assert_eq!(genre(&g), Some(Genre::Video));
        let c = cibles(&g, Genre::Video, false);
        assert!(c.contains(&"png") && c.contains(&"mp4") && !c.contains(&"gif"));
        let fixe = d.join("fixe.gif");
        fabriquer(&fixe, &["-f", "lavfi", "-i", "testsrc=size=64x32", "-frames:v", "1"]);
        assert_eq!(genre(&fixe), Some(Genre::Image));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn convertit_redimensionne_coupe() {
        let d = dossier("convert");
        let video = d.join("v.mp4");
        fabriquer(&video, &["-f", "lavfi", "-i", "testsrc=duration=3:size=320x240:rate=10", "-f", "lavfi", "-i", "sine=frequency=440:duration=3", "-shortest"]);
        let iv = sonder(&video, Genre::Video);
        assert_eq!((iv.l, iv.h, iv.son), (Some(320), Some(240), true));
        assert!((iv.duree.unwrap() - 3.0).abs() < 0.3);

        let vu = std::cell::Cell::new(0.0f32);
        let mp3 = convertir(&video, &d.join("v.mp3"), Genre::Video, &iv, Qualite::Normale, &|f| vu.set(vu.get().max(f))).unwrap();
        assert!(sonder(&mp3, Genre::Son).duree.unwrap() > 2.5 && vu.get() == 1.0);
        let gif = d.join("impair.gif");
        fabriquer(&gif, &["-f", "lavfi", "-i", "testsrc=duration=1:size=65x33:rate=5"]);
        let ig = sonder(&gif, Genre::Video);
        let mp4 = convertir(&gif, &d.join("impair.mp4"), Genre::Video, &ig, Qualite::Rapide, &rien).unwrap();
        assert_eq!(sonder(&mp4, Genre::Video).l, Some(64));
        let png = convertir(&gif, &d.join("v.png"), Genre::Video, &ig, Qualite::Normale, &rien).unwrap();
        let ip = sonder(&png, Genre::Image);
        assert_eq!((ip.l, ip.h, ip.duree), (Some(65), Some(33), None));
        assert!(convertir(&png, &d.join("x.mp3"), Genre::Image, &ip, Qualite::Normale, &rien).is_err());

        for e in ["jpg", "webp", "png"] {
            let r = redimensionner(&png, &d.join(format!("r.{e}")), Genre::Image, 151, 77, None, &rien).unwrap();
            let i = sonder(&r, Genre::Image);
            assert_eq!((i.l, i.h), (Some(151), Some(77)), "{e}");
        }
        assert!(redimensionner(&png, &d.join("trop.jpg"), Genre::Image, 70000, 10, None, &rien).is_err());
        let r = redimensionner(&video, &d.join("petit.mp4"), Genre::Video, 161, 121, iv.duree, &rien).unwrap();
        let i = sonder(&r, Genre::Video);
        assert_eq!((i.l, i.h), (Some(160), Some(120)));

        let c = couper(&video, &d.join("c.mp4"), Genre::Video, 1.0, 2.0, true, &rien).unwrap();
        assert!((sonder(&c, Genre::Video).duree.unwrap() - 1.0).abs() < 0.25);
        let c = couper(&mp3, &d.join("c.mp3"), Genre::Son, 0.5, 2.0, false, &rien).unwrap();
        assert!((sonder(&c, Genre::Son).duree.unwrap() - 1.5).abs() < 0.3);
        assert!(couper(&video, &d.join("vide.mp4"), Genre::Video, 2.0, 2.0, true, &rien).is_err());

        let v = vignette(&video, &d.join("vig.png"), 100, Some(1.0)).unwrap();
        let i = sonder(&v, Genre::Image);
        assert_eq!((i.l, i.h), (Some(100), Some(75)));
        let v = vignette(&png, &d.join("vig2.png"), 900, None).unwrap();
        assert_eq!(sonder(&v, Genre::Image).l, Some(65));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn annulation_ne_laisse_pas_de_fichier() {
        let d = dossier("annule");
        let src = d.join("long.mp4");
        fabriquer(&src, &["-f", "lavfi", "-i", "testsrc=duration=1:size=64x64:rate=5"]);
        moteur::annuler();
        let r = convertir(&src, &d.join("s.webm"), Genre::Video, &Info { duree: Some(1.0), ..Default::default() }, Qualite::Haute, &rien);
        moteur::reprendre();
        assert!(matches!(r, Err(Erreur::Annule)));
        assert!(!d.join("s.webm").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}

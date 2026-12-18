use crate::moteur::{stop, Erreur, Res};
use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void, CString};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

type Ptr = *mut c_void;

macro_rules! fonctions {
    ($($nom:ident = $symbole:literal ( $($t:ty),* ) $(-> $r:ty)?;)*) => {
        struct Lib { $($nom: unsafe extern "C" fn($($t),*) $(-> $r)?,)* _dll: libloading::Library }
        impl Lib {
            unsafe fn charger(p: &Path) -> Result<Lib, libloading::Error> {
                let dll = libloading::Library::new(p)?;
                Ok(Lib { $($nom: *dll.get($symbole)?,)* _dll: dll })
            }
        }
    };
}

fonctions! {
    init = b"FPDF_InitLibrary\0" ();
    ouvrir = b"FPDF_LoadMemDocument64\0" (*const c_void, usize, *const c_char) -> Ptr;
    fermer = b"FPDF_CloseDocument\0" (Ptr);
    erreur = b"FPDF_GetLastError\0" () -> c_ulong;
    nb_pages = b"FPDF_GetPageCount\0" (Ptr) -> c_int;
    taille = b"FPDF_GetPageSizeByIndexF\0" (Ptr, c_int, *mut [f32; 2]) -> c_int;
    page = b"FPDF_LoadPage\0" (Ptr, c_int) -> Ptr;
    fermer_page = b"FPDF_ClosePage\0" (Ptr);
    bitmap = b"FPDFBitmap_CreateEx\0" (c_int, c_int, c_int, *mut c_void, c_int) -> Ptr;
    fermer_bitmap = b"FPDFBitmap_Destroy\0" (Ptr);
    peindre = b"FPDF_RenderPageBitmap\0" (Ptr, Ptr, c_int, c_int, c_int, c_int, c_int, c_int);
    vers_ecran = b"FPDF_PageToDevice\0" (Ptr, c_int, c_int, c_int, c_int, c_int, f64, f64, *mut c_int, *mut c_int) -> c_int;
    texte = b"FPDFText_LoadPage\0" (Ptr) -> Ptr;
    fermer_texte = b"FPDFText_ClosePage\0" (Ptr);
    nb_car = b"FPDFText_CountChars\0" (Ptr) -> c_int;
    car = b"FPDFText_GetUnicode\0" (Ptr, c_int) -> c_uint;
    boite = b"FPDFText_GetCharBox\0" (Ptr, c_int, *mut f64, *mut f64, *mut f64, *mut f64) -> c_int;
    tuiler = b"FPDF_ImportNPagesToOne\0" (Ptr, f32, f32, usize, usize) -> Ptr;
    ecrire = b"FPDF_SaveAsCopy\0" (Ptr, *mut Ecriture, c_ulong) -> c_int;
    signatures = b"FPDF_GetSignatureCount\0" (Ptr) -> c_int;
}
unsafe impl Send for Lib {}

pub fn dossier() -> &'static Path {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let local = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("pdf"))).filter(|d| d.join("pdfium.dll").is_file());
        local.or_else(|| std::env::var_os("WORKBENCH_PDF").map(PathBuf::from)).unwrap_or_default()
    })
}

fn lib() -> Res<MutexGuard<'static, Lib>> {
    static L: OnceLock<Result<Mutex<Lib>, String>> = OnceLock::new();
    let l = L.get_or_init(|| {
        let l = unsafe { Lib::charger(&dossier().join("pdfium.dll")) }.map_err(|_| "Le moteur PDF est introuvable : le dossier « pdf » doit rester à côté de Workbench.exe.".to_string())?;
        unsafe { (l.init)() };
        Ok(Mutex::new(l))
    });
    match l {
        Ok(m) => Ok(m.lock().unwrap_or_else(|e| e.into_inner())),
        Err(e) => Err(e.clone().into()),
    }
}

#[repr(C)]
struct Ecriture {
    version: c_int,
    bloc: unsafe extern "C" fn(*mut Ecriture, *const c_void, c_ulong) -> c_int,
    octets: Vec<u8>,
}
unsafe extern "C" fn bloc(e: *mut Ecriture, donnees: *const c_void, n: c_ulong) -> c_int {
    (*e).octets.extend_from_slice(std::slice::from_raw_parts(donnees as *const u8, n as usize));
    1
}

pub const MDP_REQUIS: &str = "Ce PDF est protégé par un mot de passe.";

#[derive(Clone, Debug, PartialEq)]
pub struct Mot {
    pub texte: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

pub struct Doc {
    ptr: Ptr,
    _octets: Vec<u8>,
    pub tailles: Vec<(f32, f32)>,
}
unsafe impl Send for Doc {}
impl Drop for Doc {
    fn drop(&mut self) {
        if let Ok(l) = lib() {
            unsafe { (l.fermer)(self.ptr) }
        }
    }
}

struct Page<'a> {
    l: &'a Lib,
    ptr: Ptr,
}
impl Drop for Page<'_> {
    fn drop(&mut self) {
        unsafe { (self.l.fermer_page)(self.ptr) }
    }
}
fn charger_page<'a>(l: &'a Lib, d: &Doc, i: usize) -> Res<Page<'a>> {
    let ptr = unsafe { (l.page)(d.ptr, i as c_int) };
    if ptr.is_null() {
        return Err(format!("la page {} est illisible", i + 1).into());
    }
    Ok(Page { l, ptr })
}

impl Doc {
    pub fn ouvrir(p: &Path, mdp: &str) -> Res<Doc> {
        let octets = std::fs::read(p).map_err(|e| format!("lecture impossible : {e}"))?;
        let mdp = CString::new(mdp).map_err(|_| "mot de passe invalide".to_string())?;
        let l = lib()?;
        unsafe {
            let ptr = (l.ouvrir)(octets.as_ptr().cast(), octets.len(), mdp.as_ptr());
            if ptr.is_null() {
                return Err(match (l.erreur)() {
                    4 => MDP_REQUIS.into(),
                    _ => Erreur::Msg("Ce fichier n'est pas un PDF lisible. L'outil « Réparer » peut essayer de le récupérer.".into()),
                });
            }
            let tailles = (0..(l.nb_pages)(ptr))
                .map(|i| {
                    let mut t = [595.0f32, 842.0];
                    (l.taille)(ptr, i, &mut t);
                    (t[0].max(1.0), t[1].max(1.0))
                })
                .collect();
            Ok(Doc { ptr, _octets: octets, tailles })
        }
    }

    pub fn signatures(&self) -> usize {
        lib().map_or(0, |l| unsafe { (l.signatures)(self.ptr) }.max(0) as usize)
    }

    pub fn rendre(&self, i: usize, echelle: f32) -> Res<image::RgbaImage> {
        let (lp, hp) = *self.tailles.get(i).ok_or("page absente")?;
        let echelle = echelle.min(12000.0 / lp.max(hp)).min((60e6 / (lp * hp)).sqrt());
        let (w, h) = (((lp * echelle).round() as u32).max(1), ((hp * echelle).round() as u32).max(1));
        let mut pixels = vec![255u8; w as usize * h as usize * 4];
        let l = lib()?;
        let page = charger_page(&l, self, i)?;
        const BGRA: c_int = 4;
        const ANNOTATIONS: c_int = 0x01;
        const ORDRE_RVB: c_int = 0x10;
        unsafe {
            let b = (l.bitmap)(w as c_int, h as c_int, BGRA, pixels.as_mut_ptr().cast(), w as c_int * 4);
            if b.is_null() {
                return Err("mémoire insuffisante pour afficher cette page".into());
            }
            (l.peindre)(b, page.ptr, 0, 0, w as c_int, h as c_int, 0, ANNOTATIONS | ORDRE_RVB);
            (l.fermer_bitmap)(b);
        }
        Ok(image::RgbaImage::from_raw(w, h, pixels).expect("taille du tampon"))
    }

    fn caracteres(&self, i: usize) -> Res<Vec<(char, [f32; 4])>> {
        let (lp, hp) = *self.tailles.get(i).ok_or("page absente")?;
        let l = lib()?;
        let page = charger_page(&l, self, i)?;
        const FIN: f32 = 100.0;
        let (w, h) = ((lp * FIN) as c_int, (hp * FIN) as c_int);
        let mut v = Vec::new();
        unsafe {
            let t = (l.texte)(page.ptr);
            if t.is_null() {
                return Ok(v);
            }
            for k in 0..(l.nb_car)(t) {
                let Some(c) = char::from_u32((l.car)(t, k)) else { continue };
                let (mut g, mut d, mut b, mut ha) = (0.0, 0.0, 0.0, 0.0);
                (l.boite)(t, k, &mut g, &mut d, &mut b, &mut ha);
                let point = |x: f64, y: f64| {
                    let (mut dx, mut dy) = (0, 0);
                    (l.vers_ecran)(page.ptr, 0, 0, w, h, 0, x, y, &mut dx, &mut dy);
                    (dx as f32 / FIN, dy as f32 / FIN)
                };
                let (a, z) = (point(g, b), point(d, ha));
                v.push((c, [a.0.min(z.0), a.1.min(z.1), a.0.max(z.0), a.1.max(z.1)]));
            }
            (l.fermer_texte)(t);
        }
        Ok(v)
    }

    pub fn mots(&self, i: usize) -> Res<Vec<Mot>> {
        let mut mots: Vec<Mot> = Vec::new();
        let mut neuf = true;
        for (c, [x0, y0, x1, y1]) in self.caracteres(i)? {
            if c.is_whitespace() || c.is_control() {
                neuf = true;
                continue;
            }
            match mots.last_mut().filter(|_| !neuf) {
                Some(m) => {
                    m.texte.push(c);
                    (m.x0, m.y0, m.x1, m.y1) = (m.x0.min(x0), m.y0.min(y0), m.x1.max(x1), m.y1.max(y1));
                }
                None => mots.push(Mot { texte: c.to_string(), x0, y0, x1, y1 }),
            }
            neuf = false;
        }
        Ok(mots)
    }

    pub fn texte(&self, i: usize) -> Res<String> {
        Ok(self.caracteres(i)?.into_iter().map(|c| c.0).filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t')).collect())
    }

    pub fn tuiler(&self, l_: f32, h: f32, colonnes: usize, rangees: usize, dst: &Path) -> Res<()> {
        stop()?;
        let l = lib()?;
        let mut e = Ecriture { version: 1, bloc, octets: Vec::new() };
        unsafe {
            let d = (l.tuiler)(self.ptr, l_, h, colonnes, rangees);
            if d.is_null() {
                return Err("la mise en page a échoué".into());
            }
            let ok = (l.ecrire)(d, &mut e, 0);
            (l.fermer)(d);
            if ok == 0 {
                return Err("l'écriture du PDF a échoué".into());
            }
        }
        std::fs::write(dst, e.octets).map_err(|e| format!("écriture impossible : {e}").into())
    }

    pub fn recopier(&self, dst: &Path) -> Res<()> {
        let l = lib()?;
        let mut e = Ecriture { version: 1, bloc, octets: Vec::new() };
        if unsafe { (l.ecrire)(self.ptr, &mut e, 0) } == 0 {
            return Err("ce PDF est trop abîmé pour être récupéré".into());
        }
        std::fs::write(dst, e.octets).map_err(|e| format!("écriture impossible : {e}").into())
    }
}

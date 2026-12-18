use crate::moteur::Res;
use crate::pdfium::Mot;
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

pub fn langues() -> Vec<(String, String)> {
    let lire = || -> windows::core::Result<Vec<(String, String)>> { OcrEngine::AvailableRecognizerLanguages()?.into_iter().map(|l| Ok((l.LanguageTag()?.to_string(), l.DisplayName()?.to_string()))).collect() };
    let mut v = lire().unwrap_or_default();
    v.sort_by_key(|l| !l.0.starts_with("fr"));
    v
}

pub fn cote_max() -> u32 {
    OcrEngine::MaxImageDimension().unwrap_or(2600)
}

pub fn lire(im: &image::RgbaImage, langue: &str, echelle: f32) -> Res<Vec<Mot>> {
    let essai = || -> windows::core::Result<Vec<Mot>> {
        let moteur = OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(langue))?)?;
        let ecrivain = DataWriter::new()?;
        ecrivain.WriteBytes(&im.pixels().flat_map(|p| [p[2], p[1], p[0], 255]).collect::<Vec<u8>>())?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&ecrivain.DetachBuffer()?, BitmapPixelFormat::Bgra8, im.width() as i32, im.height() as i32)?;
        let resultat = moteur.RecognizeAsync(&bitmap)?.join()?;
        let mut mots = Vec::new();
        for ligne in resultat.Lines()? {
            for mot in ligne.Words()? {
                let r = mot.BoundingRect()?;
                mots.push(Mot { texte: mot.Text()?.to_string(), x0: r.X / echelle, y0: r.Y / echelle, x1: (r.X + r.Width) / echelle, y1: (r.Y + r.Height) / echelle });
            }
        }
        Ok(mots)
    };
    essai().map_err(|e| format!("la lecture du texte a échoué : {}", e.message()).into())
}

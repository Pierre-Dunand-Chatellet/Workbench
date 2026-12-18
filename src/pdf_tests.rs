use super::*;

const RIEN: Avance<'static> = &|_| {};

fn exemple(t: &Tmp, nom: &str, pages: &[&str]) -> PathBuf {
    let mut c = Calque::default();
    for p in pages {
        c.page(A4.0, A4.1);
        for (i, ligne) in p.lines().enumerate() {
            c.texte(72.0, 100.0 + 30.0 * i as f32, 20.0, 0.0, Encre::pleine([200, 30, 30]), false, ligne);
        }
    }
    let f = t.f(nom);
    ecrire_calque(&c, &f).unwrap();
    f
}
fn textes(p: &Path) -> Vec<String> {
    let d = Doc::ouvrir(p, "").unwrap();
    (0..d.tailles.len()).map(|i| d.texte(i).unwrap().split_whitespace().collect::<Vec<_>>().join(" ")).collect()
}
fn tailles(p: &Path) -> Vec<(i32, i32)> {
    Doc::ouvrir(p, "").unwrap().tailles.iter().map(|t| (t.0.round() as i32, t.1.round() as i32)).collect()
}
fn cinq(t: &Tmp) -> PathBuf {
    exemple(t, "été à cinq.pdf", &["Un", "Deux", "Trois", "Quatre", "Cinq"])
}

#[test]
fn organiser() {
    let t = Tmp::nouveau().unwrap();
    let s = cinq(&t);
    let dst = t.f("ordre.pdf");
    let f = |page, tour| Feuille { fichier: s.clone(), page, tour };
    assembler(&[f(4, 0), f(0, 90), f(2, 270)], Some(&s), &dst).unwrap();
    assert_eq!(textes(&dst), ["Cinq", "Un", "Trois"]);
    assert_eq!(tailles(&dst), [(595, 842), (842, 595), (842, 595)]);
    assert!(assembler(&[], Some(&s), &dst).is_err());

    let parts = lire_pages("1-2; 5, 4-3", 5).unwrap();
    assert_eq!(parts, [vec![0, 1], vec![4], vec![3, 2]]);
    for faux in ["", "0", "6", "a", "2-9", "-3"] {
        assert!(lire_pages(faux, 5).is_err(), "{faux}");
    }
    let faits = diviser(&s, &parts, &t.0, "cours", RIEN).unwrap();
    assert_eq!(faits.iter().map(|p| moteur::nom(p)).collect::<Vec<_>>(), ["cours pages 1-2.pdf", "cours page 5.pdf", "cours partie 3.pdf"]);
    assert_eq!(textes(&faits[2]), ["Quatre", "Trois"]);

    let tout = t.f("tout.pdf");
    let image = t.f("photo.png");
    RgbaImage::from_pixel(300, 100, image::Rgba([10, 200, 10, 255])).save(&image).unwrap();
    fusionner(&[s.clone(), image.clone(), faits[1].clone()], true, &tout, RIEN).unwrap();
    assert_eq!(textes(&tout), ["Un", "Deux", "Trois", "Quatre", "Cinq", "", "Cinq"]);
    assert_eq!(tailles(&tout)[5], (842, 595));
}

#[test]
fn mises_en_page() {
    assert_eq!(ordre_livret(5), [None, Some(0), Some(1), None, None, Some(2), Some(3), Some(4)]);
    let t = Tmp::nouveau().unwrap();
    let s = cinq(&t);
    let dst = t.f("d.pdf");
    par_feuille(&s, 2, &dst).unwrap();
    assert_eq!((textes(&dst), tailles(&dst)[0]), (vec!["Un Deux".into(), "Trois Quatre".into(), "Cinq".into()], (842, 595)));
    par_feuille(&s, 4, &dst).unwrap();
    assert_eq!(tailles(&dst), [(595, 842); 2]);
    livret(&s, &dst).unwrap();
    assert_eq!(textes(&dst), ["Un", "Deux", "Trois", "Quatre Cinq"]);
    affiche(&s, 2, 2, &dst).unwrap();
    assert_eq!(tailles(&dst), [(595, 842); 20]);
    let d = Doc::ouvrir(&dst, "").unwrap();
    let rouge = |i| d.rendre(i, 0.5).unwrap().pixels().any(|p| p[0] > 150 && p[1] < 90);
    assert_eq!([0, 1, 2, 3, 4].map(rouge), [true, false, false, false, true]);
    drop(d);
    couper_en_deux(&s, true, &dst).unwrap();
    assert_eq!(tailles(&dst), [(298, 842); 10]);
    format_de_page(&s, (419.53, 595.28), &dst).unwrap();
    assert_eq!(tailles(&dst), [(420, 595); 5]);
    let x = |p: &Path| Doc::ouvrir(p, "").unwrap().mots(0).unwrap()[0].clone();
    assert!((x(&dst).x0 - x(&s).x0 * 0.7048).abs() < 1.0 && (x(&dst).y0 - x(&s).y0 * 0.7048).abs() < 1.0, "{:?}", x(&dst));
    recadrer(&s, &[[50.0, 60.0, 45.0, 82.0]], &dst).unwrap();
    assert_eq!(tailles(&dst), [(500, 700); 5]);
    let d = Doc::ouvrir(&s, "").unwrap();
    let m = marges_blanches(&d, 0).unwrap();
    assert!((m[0] - 65.0).abs() < 5.0 && m[1] > 70.0 && m[2] > 440.0 && m[3] > 700.0, "{m:?}");
}

#[test]
fn pages_tournees() {
    let t = Tmp::nouveau().unwrap();
    let s = cinq(&t);
    let tournee = t.f("tournee.pdf");
    assembler(&[Feuille { fichier: s.clone(), page: 0, tour: 90 }], Some(&s), &tournee).unwrap();
    let dst = t.f("d.pdf");
    let b = Bandeau { cases: ["Haut".into(), String::new(), String::new(), String::new(), "{page}/{total}".into(), String::new()], corps: 12.0, couleur: [0; 3], debut: 1, sauter_premiere: false, total: None };
    bandeau(&tournee, &b, "x", &dst).unwrap();
    let d = Doc::ouvrir(&dst, "").unwrap();
    assert_eq!(d.tailles[0].0.round(), 842.0);
    let mots = d.mots(0).unwrap();
    let haut = mots.iter().find(|m| m.texte == "Haut").expect("en-tête");
    assert!(haut.x0 < 40.0 && haut.y0 < 40.0, "{haut:?}");
    let pied = mots.iter().find(|m| m.texte == "1/1").expect("pied");
    assert!((pied.x0 - 415.0).abs() < 15.0 && pied.y0 > 550.0, "{pied:?}");
}

#[test]
fn ajouts() {
    let t = Tmp::nouveau().unwrap();
    let s = cinq(&t);
    let dst = t.f("d.pdf");
    let mut f = Filigrane { marque: Marque::Texte("BROUILLON".into()), angle: 45.0, taille: 0.7, opacite: 0.3, couleur: [0, 0, 255], dessous: false };
    filigrane(&s, &f, &dst).unwrap();
    assert!(textes(&dst).iter().all(|x| x.contains("BROUILLON")));
    let im = Doc::ouvrir(&dst, "").unwrap().rendre(0, 1.0).unwrap();
    let bleus: Vec<(f32, f32)> = im.enumerate_pixels().filter(|(_, _, p)| p[2] > 200 && p[0] < 220 && p[1] < 220).map(|(x, y, _)| (x as f32, y as f32)).collect();
    let n = bleus.len() as f32;
    let (cx, cy) = bleus.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n));
    assert!((cx - 297.6).abs() < 12.0 && (cy - 421.0).abs() < 12.0, "centre {cx} {cy}");
    f.marque = Marque::Image(Arc::new(RgbaImage::from_pixel(20, 10, image::Rgba([0, 255, 0, 255]))));
    f.dessous = true;
    filigrane(&s, &f, &dst).unwrap();
    let im = Doc::ouvrir(&dst, "").unwrap().rendre(0, 1.0).unwrap();
    let p = im.get_pixel(297, 421);
    assert!((p[0] as i32 - 178).abs() < 8 && p[1] > 250, "{p:?}");

    let o = |forme, a, b| Objet { page: 1, a, b, forme, couleur: [255, 230, 0], epaisseur: 3.0 };
    let photo = Arc::new(RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 255, 255])));
    let objets = [
        o(Forme::Texte("Bonjour à tous\nligne 2".into(), 14.0), (300.0, 300.0), (0.0, 0.0)),
        o(Forme::Surligne, (60.0, 80.0), (150.0, 110.0)),
        o(Forme::Cadre, (200.0, 200.0), (260.0, 240.0)),
        o(Forme::Fleche, (10.0, 10.0), (60.0, 60.0)),
        o(Forme::Traits(vec![vec![(5.0, 5.0), (9.0, 9.0), (20.0, 4.0)], vec![(30.0, 5.0), (31.0, 9.0)]]), (0.0, 0.0), (0.0, 0.0)),
        o(Forme::Image(photo), (400.0, 400.0), (440.0, 440.0)),
    ];
    let mut photo = objets[5].clone();
    photo.tirer((480.0, 430.0));
    assert_eq!(photo.cadre(), [400.0, 400.0, 480.0, 480.0]);
    dessiner(&s, &objets, &dst).unwrap();
    assert_eq!(textes(&dst)[1], "Deux Bonjour à tous ligne 2");
    let im = Doc::ouvrir(&dst, "").unwrap().rendre(1, 1.0).unwrap();
    assert_eq!(im.get_pixel(420, 420).0, [0, 0, 255, 255]);
    assert_eq!(im.get_pixel(64, 84).0, [255, 230, 0, 255]);
    assert_eq!(im.get_pixel(230, 220).0, [255, 255, 255, 255]);

    let tampon = exemple(&t, "tampon.pdf", &["TAMPON"]);
    superposer(&s, &tampon, false, true, &dst).unwrap();
    assert!(textes(&dst).iter().all(|x| x.contains("TAMPON")));
    superposer(&s, &tampon, true, false, &dst).unwrap();
    assert_eq!(textes(&dst).iter().filter(|x| x.contains("TAMPON")).count(), 1);
}

#[test]
fn noircir_ne_laisse_rien() {
    let t = Tmp::nouveau().unwrap();
    let s = exemple(&t, "secret.pdf", &["Public\nSecret 1234", "Suite"]);
    let dst = t.f("d.pdf");
    let cache = Objet { page: 0, a: (70.0, 112.0), b: (250.0, 138.0), forme: Forme::Cache, couleur: [0; 3], epaisseur: 0.0 };
    noircir(&s, &[cache], &dst, RIEN).unwrap();
    assert_eq!(textes(&dst), ["Public", "Suite"]);
    let a_nu = t.f("nu.pdf");
    qpdf(args!["--qdf", "--stream-data=uncompress", ch(&dst), ch(&a_nu)]).unwrap();
    let octets = std::fs::read(&a_nu).unwrap();
    for mot in ["Secret", "536563726574", "1234", "31323334"] {
        assert!(!octets.windows(mot.len()).any(|w| w == mot.as_bytes()), "{mot} se lit encore");
    }
    let im = Doc::ouvrir(&dst, "").unwrap().rendre(0, 1.0).unwrap();
    assert!(im.get_pixel(160, 125).0[0] < 10);
    assert!(noircir(&s, &[], &dst, RIEN).is_err());
}

#[test]
fn couleurs_et_images() {
    let t = Tmp::nouveau().unwrap();
    let s = cinq(&t);
    let dst = t.f("d.pdf");
    let moyenne = |p: &Path| {
        let im = Doc::ouvrir(p, "").unwrap().rendre(0, 1.0).unwrap();
        (im.get_pixel(5, 5).0, im.pixels().map(|p| p[0].abs_diff(p[1]).max(p[1].abs_diff(p[2]))).max().unwrap())
    };
    changer_couleurs(&s, false, &dst).unwrap();
    let (fond, ecart) = moyenne(&dst);
    assert!(fond[0] == 255 && ecart < 4, "gris : {fond:?} {ecart}");
    assert_eq!(textes(&dst)[0], "Un");
    changer_couleurs(&s, true, &dst).unwrap();
    assert_eq!(moyenne(&dst).0, [0, 0, 0, 255]);
    pixelliser(&s, 100.0, false, &dst, RIEN).unwrap();
    assert_eq!((textes(&dst)[0].as_str(), tailles(&dst).len()), ("", 5));
    assert!(vers_texte(&dst, &t.f("x.txt")).is_err());
    let images = vers_images(&s, true, 72.0, &t.0, "cinq", RIEN).unwrap();
    assert_eq!((images.len(), image::image_dimensions(&images[0]).unwrap()), (5, (595, 842)));
    vers_texte(&s, &t.f("x.txt")).unwrap();
    assert!(std::fs::read_to_string(t.f("x.txt")).unwrap().contains("Quatre"));
}

#[test]
fn compresser_reduit_vraiment() {
    let t = Tmp::nouveau().unwrap();
    let im = RgbaImage::from_fn(3000, 2000, |x, y| image::Rgba([(x * y % 251) as u8, (x / 12) as u8, (y / 8) as u8, 255]));
    let mut c = Calque::default();
    page_en_image(&mut c, (842.0, 595.0), &im, 95, false).unwrap();
    let s = t.f("photo.pdf");
    ecrire_calque(&c, &s).unwrap();
    let taille = |p: &Path| p.metadata().unwrap().len();
    let (a, b) = (t.f("a.pdf"), t.f("b.pdf"));
    compresser(&s, 1, &a, RIEN).unwrap();
    compresser(&s, 2, &b, RIEN).unwrap();
    assert!(taille(&a) < taille(&s) / 2 && taille(&b) < taille(&a), "{} {} {}", taille(&s), taille(&a), taille(&b));
    let rendu = Doc::ouvrir(&b, "").unwrap().rendre(0, 1.0).unwrap();
    assert!(rendu.get_pixel(800, 30).0[1] > 200 && rendu.get_pixel(30, 560).0[2] > 120);
    let c2 = t.f("c.pdf");
    let e = compresser(&b, 0, &c2, RIEN);
    assert!(e.is_err() && !c2.exists());
}

#[test]
fn redresser_un_scan() {
    let t = Tmp::nouveau().unwrap();
    let mut c = Calque::default();
    c.page(A4.0, A4.1);
    for i in 0..25 {
        c.texte(80.0, 150.0 + i as f32 * 22.0, 12.0, 3.0, Encre::pleine([0; 3]), false, "Une ligne de texte un peu penchée, comme sur un scan posé de travers.");
    }
    let (s, dst) = (t.f("s.pdf"), t.f("d.pdf"));
    ecrire_calque(&c, &s).unwrap();
    let angle = |p: &Path| inclinaison(&Doc::ouvrir(p, "").unwrap().rendre(0, 1.4).unwrap());
    let avant = angle(&s);
    assert!((avant.abs() - 3.0).abs() < 0.25, "{avant}");
    redresser(&s, &dst, RIEN).unwrap();
    assert!(angle(&dst).abs() < 0.25, "{}", angle(&dst));
    assert!(redresser(&cinq(&t), &dst, RIEN).is_err());
}

#[test]
fn proteger_puis_ouvrir() {
    let t = Tmp::nouveau().unwrap();
    let s = cinq(&t);
    let (p, d) = (t.f("p.pdf"), t.f("d.pdf"));
    proteger(&s, &Protection { mdp: "clé d'été".into(), imprimer: true, copier: false, modifier: false }, &p).unwrap();
    assert!(chiffre(&p) && !chiffre(&s));
    assert_eq!(Doc::ouvrir(&p, "").err().unwrap().to_string(), pdfium::MDP_REQUIS);
    assert_eq!(dechiffrer(&p, "faux", &d).unwrap_err().to_string(), pdfium::MDP_REQUIS);
    dechiffrer(&p, "clé d'été", &d).unwrap();
    assert_eq!(textes(&d)[1], "Deux");
    assert!(dechiffrer(&p, "a\n--help", &d).is_err());
}

#[test]
fn infos_signets_web() {
    let t = Tmp::nouveau().unwrap();
    let s = cinq(&t);
    let (a, b) = (t.f("a.pdf"), t.f("b.pdf"));
    let v = ["Été".to_string(), "Moi".into(), String::new(), "x, y".into()];
    ecrire_infos(&s, &v, &a).unwrap();
    assert_eq!(infos(&a).unwrap(), v);
    effacer_infos(&a, &b).unwrap();
    assert_eq!(infos(&b).unwrap(), <[String; 4]>::default());
    let l: Vec<Signet> = [("Début", 0, 0), ("Détail", 1, 1), ("Fin", 4, 0)].map(|(titre, page, niveau)| Signet { titre: titre.into(), page, niveau }).into();
    ecrire_signets(&s, &l, &a).unwrap();
    assert_eq!(signets(&a).unwrap(), l);
    ecrire_signets(&a, &[], &b).unwrap();
    assert!(signets(&b).unwrap().is_empty());
    pour_le_web(&a, &b).unwrap();
    assert!(std::fs::read(&b).unwrap().windows(11).take(1500).any(|w| w == b"/Linearized"));
    let lignes = analyser(&a).unwrap();
    let lire = |cle: &str| lignes.iter().find(|l| l.0 == cle).unwrap().1.clone();
    assert_eq!((lire("Pages"), lire("Format"), lire("Signets"), lire("Polices")), ("5".into(), "A4".into(), "3".into(), "Helvetica, Helvetica-Bold".into()));
}

#[test]
fn formulaire() {
    let t = Tmp::nouveau().unwrap();
    let s = t.f("form.pdf");
    let vide = |n: u8| format!("{n} 0 obj\n<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] /Length 0 >>\nstream\n\nendstream\nendobj\n");
    let brut = format!(
        "%PDF-1.6\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R] /DA (/F 12 Tf 0 g) /DR << /Font << /F 9 0 R >> >> >> >>\nendobj\n\
         2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n\
         3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F 9 0 R >> >> /Annots [4 0 R 5 0 R 7 0 R 8 0 R] >>\nendobj\n\
         4 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Tx /T (nom) /DA (/F 12 Tf 0 g) /Rect [100 700 300 720] /P 3 0 R /F 4 >>\nendobj\n\
         5 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Btn /T (accord) /Rect [100 660 112 672] /P 3 0 R /F 4 /V /Off /AS /Off /AP << /N << /Oui 10 0 R /Off 11 0 R >> >> >>\nendobj\n\
         6 0 obj\n<< /FT /Btn /Ff 49152 /T (choix) /V /Off /Kids [7 0 R 8 0 R] >>\nendobj\n\
         7 0 obj\n<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [100 600 112 612] /P 3 0 R /F 4 /AS /Off /AP << /N << /A 10 0 R /Off 11 0 R >> >> >>\nendobj\n\
         8 0 obj\n<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [130 600 142 612] /P 3 0 R /F 4 /AS /Off /AP << /N << /B 10 0 R /Off 11 0 R >> >> >>\nendobj\n\
         9 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>\nendobj\n{}{}trailer\n<< /Size 12 /Root 1 0 R >>\nstartxref\n0\n%%EOF\n",
        vide(10),
        vide(11)
    );
    std::fs::write(&s, brut).unwrap();
    let mut c = champs(&s).unwrap();
    assert_eq!(c.iter().map(|c| c.nom.as_str()).collect::<Vec<_>>(), ["nom", "accord", "choix"]);
    assert_eq!(c[2].saisie, Saisie::Choix(vec!["A".into(), "B".into()], String::new()));
    c[0].saisie = Saisie::Texte("Pierre".into());
    c[1].saisie = Saisie::Case(true);
    c[2].saisie = Saisie::Choix(vec!["A".into(), "B".into()], "B".into());
    let (r, plat) = (t.f("r.pdf"), t.f("plat.pdf"));
    remplir(&s, &c, &r).unwrap();
    let relu = champs(&r).unwrap();
    assert!(relu.iter().zip(&c).all(|(a, b)| a.saisie == b.saisie), "{relu:?}");
    aplatir(&r, &plat).unwrap();
    assert!(champs(&plat).unwrap().is_empty());
    assert!(textes(&plat)[0].contains("Pierre"), "{:?}", textes(&plat));
}

#[test]
fn comparer_et_chercher() {
    let t = Tmp::nouveau().unwrap();
    let a = exemple(&t, "a.pdf", &["le chat dort ici", "pareil"]);
    let b = exemple(&t, "b.pdf", &["le chien dort ici", "pareil", "Été ajoutée"]);
    let e = comparer(&a, &b, RIEN).unwrap();
    let mots = |m: &[Mot]| m.iter().map(|m| m.texte.clone()).collect::<Vec<_>>().join(" ");
    assert_eq!(e.iter().map(|e| (e.page, mots(&e.avant), mots(&e.apres))).collect::<Vec<_>>(), [(0, "chat".into(), "chien".into()), (2, String::new(), "Été ajoutée".into())]);
    let faux = t.f("faux.pdf");
    std::fs::write(&faux, "pas un pdf").unwrap();
    let (v, illisibles) = chercher(&[a, b, faux.clone()], "ete", RIEN).unwrap();
    assert_eq!((v.len(), v[0].page, v[0].extrait.as_str(), illisibles), (1, 2, "Été ajoutée", vec!["faux.pdf".to_string()]));
    assert!(reparer(&faux, &t.f("r.pdf")).is_err());
}

#[test]
fn reparer_un_pdf_abime() {
    let t = Tmp::nouveau().unwrap();
    let s = cinq(&t);
    let mut o = std::fs::read(&s).unwrap();
    o.truncate(o.len() - 250);
    let (casse, dst) = (t.f("casse.pdf"), t.f("d.pdf"));
    std::fs::write(&casse, o).unwrap();
    reparer(&casse, &dst).unwrap();
    assert_eq!(textes(&dst).len(), 5);
}

#[test]
fn reconnaitre_un_scan() {
    let Some((langue, _)) = ocr::langues().into_iter().next() else { return };
    let t = Tmp::nouveau().unwrap();
    let s = exemple(&t, "s.pdf", &["Compte rendu de la réunion\nLe bateau quitte le port demain"]);
    let (scan, dst) = (t.f("scan.pdf"), t.f("d.pdf"));
    pixelliser(&s, 200.0, false, &scan, RIEN).unwrap();
    assert!(reconnaitre(&scan, &langue, false, &dst, RIEN).unwrap() >= 10);
    let texte = &textes(&dst)[0];
    assert!(texte.contains("réunion") && texte.contains("bateau quitte le port"), "{texte}");
    let mots = Doc::ouvrir(&dst, "").unwrap().mots(0).unwrap();
    let vrais = Doc::ouvrir(&s, "").unwrap().mots(0).unwrap();
    let place = |m: &[Mot]| m.iter().find(|m| m.texte == "bateau").map(|m| (m.x0, m.x1, m.y1)).unwrap();
    let (a, b) = (place(&mots), place(&vrais));
    assert!((a.0 - b.0).abs() < 4.0 && (a.1 - b.1).abs() < 6.0 && (a.2 - b.2).abs() < 6.0, "{a:?} {b:?}");
    assert!(reconnaitre(&s, &langue, false, &dst, RIEN).is_err());
}

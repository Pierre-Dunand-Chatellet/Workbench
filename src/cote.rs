use crate::bureau::{self, OnlyOffice};
use crate::catalogue::{accepte, correspond, depuis_nom, DefOutil, Depose, Groupe, Outil, GROUPES, LOUPE, OUTILS};
use crate::dessin::*;
use crate::moteur::{self, nom};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Key, Modifiers, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use serde_json::json;
use std::path::PathBuf;

#[derive(Default)]
pub struct Recents {
    outils: Vec<Outil>,
    fichiers: Vec<Depose>,
}

impl Recents {
    fn chemin() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(r"Workbench\recents.json"))
    }
    pub fn lire() -> Recents {
        let v: serde_json::Value = Self::chemin().and_then(|p| std::fs::read(p).ok()).and_then(|o| serde_json::from_slice(&o).ok()).unwrap_or_default();
        let textes = |cle: &str| v[cle].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect::<Vec<_>>();
        Recents { outils: textes("outils").iter().filter_map(|n| depuis_nom(n)).collect(), fichiers: textes("fichiers").into_iter().map(|p| Depose::nouveau(p.into())).filter(|d| d.fichier || d.dossier).collect() }
    }
    fn ecrire(&self) {
        let Some(p) = Self::chemin() else { return };
        let _ = p.parent().map(std::fs::create_dir_all);
        let v = json!({ "outils": self.outils.iter().map(|o| format!("{o:?}")).collect::<Vec<_>>(), "fichiers": self.fichiers.iter().map(|f| f.chemin.display().to_string()).collect::<Vec<_>>() });
        let _ = std::fs::write(p, v.to_string());
    }
    pub fn outil(&mut self, o: Outil) {
        if o != Outil::Accueil && self.outils.first() != Some(&o) {
            self.outils.retain(|x| *x != o);
            self.outils.insert(0, o);
            self.outils.truncate(4);
            self.ecrire();
        }
    }
    pub fn fichier(&mut self, chemin: PathBuf) {
        self.fichiers.retain(|f| f.chemin != chemin);
        self.fichiers.insert(0, Depose::nouveau(chemin));
        self.fichiers.truncate(5);
        self.ecrire();
    }
}

fn ligne(ui: &mut Ui, icone: &str, texte: &str, droite: &str, actif: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let p = ui.painter();
    if actif || r.hovered() {
        p.rect_filled(rect, 7, if actif { BG } else { NUIT2 });
    }
    if r.has_focus() {
        p.rect_stroke(rect, 7, Stroke::new(2.0, CRAIE), StrokeKind::Inside);
    }
    picto(p, Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(19.0, 19.0)), icone, if actif { ACCENT } else { CRAIE2 });
    let encre = if actif { TXT } else { CRAIE };
    let police = if actif { police_gras(15.0) } else { FontId::proportional(15.0) };
    let reste = if droite.is_empty() { 0.0 } else { p.text(rect.right_center() - vec2(9.0, 0.0), Align2::RIGHT_CENTER, droite, FontId::proportional(13.0), CRAIE2).width() + 10.0 };
    let place = Rect::from_min_max(pos2(rect.left() + 38.0, rect.top()), pos2(rect.right() - 9.0 - reste, rect.bottom()));
    let mut mise = egui::text::LayoutJob::simple_singleline(texte.into(), police, encre);
    mise.wrap = egui::text::TextWrapping::truncate_at_width(place.width());
    let g = p.layout_job(mise);
    p.galley(pos2(place.left(), place.center().y - g.size().y / 2.0), g, encre);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn section(ui: &mut Ui, texte: &str) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(gras(texte, 13.5, CRAIE2));
    });
    ui.add_space(3.0);
}

impl App {
    fn outils(&self, ui: &mut Ui, liste: &[&DefOutil], clic: &mut Option<Outil>) {
        for o in liste {
            if ligne(ui, o.icone, o.titre, "", o.cle == self.outil).on_hover_text(o.sous).clicked() {
                *clic = Some(o.cle);
            }
        }
    }

    pub fn colonne_outils(&mut self, ui: &mut Ui) {
        sombre(ui);
        let mut clic = None;
        let id = egui::Id::unique("recherche");
        if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::K)) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let indice = match self.depot.first() {
            None => format!("Chercher parmi {} outils", OUTILS.len()),
            Some(d) if d.pdf => "Que faire de ce PDF ?".into(),
            Some(_) => "Que faire de ce fichier ?".into(),
        };
        let cadre = egui::Frame::new().fill(NUIT2).corner_radius(10).inner_margin(egui::Margin::symmetric(14, 11)).show(ui, |ui| {
            ui.horizontal(|ui| {
                icone(ui, LOUPE, CRAIE2, 18.0);
                let champ = egui::TextEdit::singleline(&mut self.cherche).align(egui::Align2::LEFT_CENTER).id(id).frame(egui::Frame::NONE).desired_width(f32::INFINITY).font(FontId::proportional(15.0)).hint_text(t(indice, 15.0, CRAIE2));
                ui.add(champ)
            })
            .inner
        });
        if cadre.inner.has_focus() {
            ui.painter().rect_stroke(cadre.response.rect, 10, Stroke::new(2.0, CRAIE), StrokeKind::Inside);
        } else {
            if self.cherche.is_empty() {
                ui.painter().text(cadre.response.rect.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, "Ctrl K", FontId::proportional(12.5), CRAIE2);
            }
        }
        let entree = cadre.inner.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if cadre.inner.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.cherche.clear();
        }

        let utiles: Vec<Outil> = OUTILS.iter().map(|o| o.cle).filter(|o| self.depot.iter().any(|d| accepte(*o, d))).collect();
        let utile = |o: &DefOutil| utiles.contains(&o.cle);
        let (vide, pdf) = (self.depot.is_empty(), self.depot.iter().any(|d| d.pdf));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let q = self.cherche.trim();
            if !q.is_empty() {
                let (ici, ailleurs): (Vec<&DefOutil>, Vec<&DefOutil>) = OUTILS.iter().filter(|o| correspond(o, q)).partition(|o| vide || utile(o) || o.groupe == Groupe::Seul);
                if entree {
                    clic = ici.first().or(ailleurs.first()).map(|o| o.cle);
                }
                if ici.is_empty() && ailleurs.is_empty() {
                    ui.add_space(14.0);
                    ui.label(t(format!("Aucun outil ne correspond à « {q} »."), 14.5, CRAIE2));
                }
                if !ici.is_empty() {
                    section(ui, "Outils trouvés");
                    self.outils(ui, &ici, &mut clic);
                }
                if !ailleurs.is_empty() {
                    section(ui, "Pour d'autres fichiers");
                    self.outils(ui, &ailleurs, &mut clic);
                }
                return;
            }
            if vide && !self.tout {
                let groupe = |g: Groupe| OUTILS.iter().filter(move |o| o.groupe == g).collect::<Vec<_>>();
                section(ui, "Commencer sans fichier");
                self.outils(ui, &groupe(Groupe::Seul), &mut clic);
                let derniers: Vec<&DefOutil> = self.recents.outils.iter().filter_map(|c| OUTILS.iter().find(|o| o.cle == *c && o.groupe != Groupe::Seul)).collect();
                if !derniers.is_empty() {
                    section(ui, "Derniers outils utilisés");
                    self.outils(ui, &derniers, &mut clic);
                }
                if !self.recents.fichiers.is_empty() {
                    section(ui, "Derniers fichiers");
                    let (mut ouvrir, mut effacer) = (None, false);
                    for f in &self.recents.fichiers {
                        if ligne(ui, f.icone(), &nom(&f.chemin), f.nature(), false).on_hover_text(f.chemin.display().to_string()).clicked() {
                            ouvrir = Some(f.chemin.clone());
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.add_space(38.0);
                        effacer = ui.add(egui::Button::new(t("Oublier ces fichiers", 13.0, CRAIE2).underline()).frame(false)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                    });
                    if effacer {
                        self.recents.fichiers.clear();
                        self.recents.ecrire();
                    }
                    if let Some(p) = ouvrir {
                        self.deposer(vec![p]);
                    }
                }
                ui.add_space(10.0);
                if ligne(ui, "M4 7h16 M4 12h16 M4 17h16", &format!("Voir les {} outils", OUTILS.len()), "", false).clicked() {
                    self.tout = true;
                }
                return;
            }
            let mut caches = 0;
            for (g, texte) in GROUPES.iter().copied().skip(pdf as usize).chain(pdf.then_some((Groupe::Autre, "Autres"))) {
                let liste: Vec<&DefOutil> = OUTILS
                    .iter()
                    .filter(|o| if vide { o.groupe == g } else if pdf { o.groupe == g && (utile(o) || g == Groupe::Seul) } else { (g == Groupe::Autre && utile(o)) || (g == Groupe::Seul && o.groupe == g) })
                    .filter(|o| {
                        let montre = self.tout || o.cle == self.outil || (o.principal && g != Groupe::Seul && !(pdf && g == Groupe::Autre));
                        caches += !montre as usize;
                        montre
                    })
                    .collect();
                if !liste.is_empty() {
                    section(ui, if vide && g == Groupe::Autre { "Images, sons, fichiers" } else { texte });
                    self.outils(ui, &liste, &mut clic);
                }
            }
            ui.add_space(10.0);
            if caches > 0 {
                if ligne(ui, "M4 7h16 M4 12h16 M4 17h16", &format!("Voir les {caches} autres"), "", false).clicked() {
                    self.tout = true;
                }
            } else if self.tout && ligne(ui, "M4 12h16", "Voir moins d'outils", "", false).clicked() {
                self.tout = false;
            }
            ui.add_space(14.0);
        });
        if let Some(o) = clic {
            self.cherche.clear();
            self.ouvrir_outil(o);
        }
    }

    pub fn pied_onlyoffice(&mut self, ui: &mut Ui) {
        sombre(ui);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            match &self.onlyoffice {
                OnlyOffice::Pret(..) => {
                    ui.label(t("Word et Excel : OnlyOffice est prêt", 13.0, CRAIE2));
                }
                OnlyOffice::JamaisOuvert => {
                    ui.label(t("Word et Excel : ouvrez OnlyOffice une première fois", 13.0, CRAIE2));
                }
                OnlyOffice::Absent => {
                    ui.label(t("Pour convertir Word et Excel :", 13.0, CRAIE2));
                    lien_onlyoffice(ui);
                }
            }
        });
    }
}

pub fn lien_onlyoffice(ui: &mut Ui) {
    let encre = if ui.visuals().dark_mode { CRAIE } else { ACCENT_DARK };
    let r = ui.add(egui::Button::new(gras("Installer OnlyOffice (gratuit)", 13.0, encre).underline()).frame(false)).on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.on_hover_text(bureau::LIEN_ONLYOFFICE).clicked() {
        moteur::ouvrir_lien(bureau::LIEN_ONLYOFFICE);
    }
}

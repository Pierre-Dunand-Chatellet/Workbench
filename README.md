# Workbench

Application de bureau Windows : 53 outils pour les PDF, les images, les vidéos, les sons et les
archives. On pose un fichier, les outils utiles s'affichent, le résultat est un nouveau fichier.
Tout se fait sur l'ordinateur : aucun fichier n'est envoyé sur internet.

Écrite en **Rust** (interface [egui](https://github.com/emilk/egui), moteurs ffmpeg, PDFium et qpdf). La version 1
était en Python / Tkinter : elle est rangée dans `ancien-python\` et n'évolue plus.

![Un PDF ouvert dans Workbench, avec l'outil Filigrane](docs/accueil.jpg)

## Télécharger

**[Workbench pour Windows (.zip)](https://github.com/Pierre-Dunand-Chatellet/Workbench/releases/latest/download/Workbench-windows.zip)** :
dézipper, puis lancer `Workbench.exe`. Les moteurs sont inclus : rien d'autre à installer. Le modèle
de détourage (176 Mo) se télécharge au premier détourage. Windows peut afficher « Windows a
protégé votre ordinateur » (exécutable non signé) : *Informations complémentaires → Exécuter
quand même*.

Le zip contient ffmpeg et ffprobe (build « full » de [gyan.dev](https://www.gyan.dev/ffmpeg/builds/)),
sous licence GPL v3 : texte joint dans `ffmpeg\LICENSE.txt`, sources sur
[ffmpeg.org](https://ffmpeg.org/download.html) et [github.com/FFmpeg/FFmpeg](https://github.com/FFmpeg/FFmpeg).
Il contient aussi `onnxruntime.dll` (ONNX Runtime de Microsoft, licence MIT jointe) et, dans
`pdf\`, [PDFium](https://github.com/bblanchon/pdfium-binaries) et
[qpdf](https://github.com/qpdf/qpdf) (licences dans `pdf\licences\`).

### OnlyOffice, seulement pour Word, Excel et PowerPoint

Passer un document en PDF, ou un PDF en Word, HTML ou EPUB, demande
[OnlyOffice](https://www.onlyoffice.com/fr/download-desktop), gratuit. S'il manque, l'appli le dit
et donne le lien. Après l'installation, l'ouvrir une fois. Tout le reste marche sans lui.

## Les 43 outils PDF

| Famille | Outils |
|---|---|
| Pages | réorganiser, fusionner, diviser, recadrer, extraire, supprimer, pivoter, couper en deux, plusieurs pages par feuille, livret, affiche, format de page |
| Contenu | annoter, signer, noircir, filigrane, numéroter, en-tête et pied de page, remplir un formulaire, superposer, signets, redresser, niveaux de gris, inverser les couleurs, transformer en images, aplatir |
| Fichier | compresser, mot de passe, déverrouiller, reconnaître le texte (OCR), vers Word, images, texte, HTML ou EPUB, titre et auteur, effacer les métadonnées, réparer, optimiser pour le web, comparer, chercher, analyser |
| Créer | Word, Excel, PowerPoint, texte et images vers PDF |

S'y ajoute « Page web vers PDF », qui passe par Edge (son moteur, livré avec Windows 11, suffit) ou Chrome.

À savoir :
- **Noircir** retire vraiment le texte caché : les pages touchées deviennent des images ;
- **Signer** pose une signature dessinée ou photographiée, pas un certificat électronique ;
- **Reconnaître le texte** utilise l'OCR de Windows, dans les langues installées sur l'ordinateur ;
- **Déverrouiller** demande le mot de passe : l'appli ne le devine pas ;
- **PDF vers Word** donne une mise en page approchée.

Pas prévus : PDF/A, factures électroniques, signature par certificat, création de formulaires,
PDF vers Excel ou PowerPoint, modification du texte existant.

## Les neuf autres outils

| Outil | Moteur | Remarques |
|---|---|---|
| Convertir | ffmpeg | image / vidéo / son. Les cibles proposées dépendent de la source : un GIF animé peut partir en mp4, une vidéo muette ne propose pas mp3. Les photos HEIC d'iPhone sont lues (et sortent en jpg, png...) |
| Enlever le fond | u2net via ONNX Runtime | 176 Mo téléchargés au premier usage, une seule fois. Fond transparent, blanc ou crème |
| Redimensionner | ffmpeg | images à la taille exacte ; vidéos arrondies au pixel pair (contrainte yuv420p). Le profil de couleurs est conservé |
| Couper | ffmpeg | garde un passage d'une vidéo ou d'un son. Rapide (sans réencoder, coupe sur l'image clé) ou précise (réencode) |
| Archives | crate `zip` | liste le contenu d'un .zip, extrait tout ou les lignes choisies, envoie les médias vers Convertir ; crée un zip à partir de fichiers et dossiers (jamais d'écrasement, annulable) |
| Analyse de sécurité | Windows Defender (`MpCmdRun.exe`) + signaux locaux | ne supprime, ne déplace, ne met en quarantaine **rien** |
| QR code | crate `qrcode` | texte, lien ou Wi-Fi ; PNG, SVG ou copie dans le presse-papiers |
| Mots de passe | générateur aléatoire du système | longueur et familles de caractères au choix ; rien n'est gardé |
| Empreintes | SHA-256, SHA-1, MD5 | compare avec l'empreinte donnée par un site de téléchargement |

Les originaux ne sont jamais modifiés : chaque outil écrit un nouveau fichier à côté
(`photo.jpg` déjà pris devient `photo (1).jpg`).

L'ancien outil « Améliorer la netteté » a été retiré dans la version 2.

### Un zip déposé dans un outil média

Ses images, vidéos et sons sont extraits dans `%TEMP%\workbench_zip\<nom>_<hash>\` puis ajoutés
à la liste. Les résultats ne sont **pas** écrits dans ce dossier temporaire (effacé à la
fermeture) mais dans `<dossier du zip>\<nom du zip>_workbench\`.

### Garde-fous des archives (`archives.rs`)

- chemins absolus, lecteurs (`C:`), `..`, `:` (flux NTFS), noms réservés (`CON`, `NUL`…)
  refusés et signalés ; le dossier résolu doit rester dans la destination (« zip slip ») ;
- 4 Go décompressés et 10 000 éléments au plus (bombe zip), avec un recomptage des octets
  réellement écrits ;
- membres chiffrés ignorés et signalés ; membres endommagés signalés, les autres sortent ;
- jamais d'écrasement.

### Analyse de sécurité (`securite.rs`)

1. **Windows Defender** : `MpCmdRun.exe -Scan -ScanType 3 -File <dossier> -DisableRemediation`
   (le plus récent de `ProgramData\Microsoft\Windows Defender\Platform\`, sinon celui de
   `Program Files`). Code 0 = rien, 2 = menaces (lignes `Threat` lues), autre code ou exe
   absent = « Defender indisponible, seule l'analyse locale a été faite ».
2. **Signaux locaux** (heuristiques, lecture des 4 premiers Ko seulement, liens et jonctions
   non suivis) : extension exécutable ou script → *À vérifier* ; double extension
   (`facture.pdf.exe`), caractère RLO, programme Windows (en-tête MZ/PE) sous une extension
   non exécutable → *Suspect* ; Office avec macros, zip contenant des programmes → *À vérifier*.

Les signaux locaux sont des indices, **pas un antivirus**.

## Le modèle de détourage

`u2net.onnx`, 176 Mo, cherché dans `%USERPROFILE%\.u2net\` puis `%USERPROFILE%\.rembg\models\u2net\`
(`U2NET_HOME` surcharge le premier). Téléchargé au premier détourage par `curl.exe` (livré avec
Windows), jamais au démarrage sans qu'on l'ait demandé. Il est chargé à l'ouverture du panneau
« Enlever le fond » s'il est déjà sur le disque.

## Construire

Il faut : Rust (toolchain `stable-x86_64-pc-windows-gnu`), MinGW
(`winget install BrechtSanders.WinLibs.POSIX.UCRT`), ffmpeg dans le `PATH`, et le paquet Python
`onnxruntime` (le script y prend `onnxruntime.dll`). Le script télécharge PDFium 8206 et qpdf 12.4.3
une seule fois, dans `%USERPROFILE%\workbench-target\moteurs`, et vérifie leur empreinte SHA-256.

```powershell
.\build.ps1                     # compile, assemble E:\04_Apps\Workbench\, vérifie (--smoke)
.\build.ps1 -SansTest           # sans la vérification
.\build.ps1 -Dossier <chemin>   # assemble ailleurs (dossier de test)
```

Le script range la compilation dans `%USERPROFILE%\workbench-target` (le disque du projet est en
exFAT, sans les liens physiques dont cargo a besoin). L'appli installée, `E:\04_Apps\Workbench\`,
contient `Workbench.exe` (7 Mo, polices comprises), `ffmpeg\` (~425 Mo), `pdf\` (17 Mo), `onnxruntime.dll` et les
licences. Un raccourci `Workbench.lnk` du menu Démarrer pointe sur `E:\04_Apps\Workbench\Workbench.exe`.

Pour lancer depuis les sources : `cargo run` (ffmpeg du `PATH` ; le détourage demande
`onnxruntime.dll` à côté de l'exécutable compilé ; les PDF demandent la variable `WORKBENCH_PDF`,
par exemple `E:\04_Apps\Workbench\pdf`, pour l'appli comme pour les tests).

## Tests

```powershell
cargo test -- --test-threads=1
```

Un seul fil : le test d'annulation lève le drapeau global d'arrêt, il ne doit pas croiser les
autres. Les tests fabriquent leurs médias avec ffmpeg (mire, sinusoïde) et couvrent : conversions
réelles, GIF animé, tailles impaires, coupe, annulation sans fichier laissé, zip slip, plafonds,
zip relu après création, chaque signal de sécurité, Defender absent / simulé / réel (dossier
sain), QR code, mots de passe, empreintes de référence, détourage (si le modèle et
`onnxruntime.dll` sont là ; sinon le test le dit et passe).

Aucun test ne crée de fichier malveillant ni le fichier EICAR : les signaux sont simulés avec des
fichiers anodins renommés, et la sortie « menaces » de Defender avec un faux `MpCmdRun` (.bat qui
imite sa sortie).

`Workbench.exe --smoke` vérifie un build (ffmpeg et PDF embarqués, détourage, zip, sécurité) et écrit
`%TEMP%\workbench_smoke.txt`.

## Interface

Une seule fenêtre, « la table lumineuse » : la feuille au centre sur un fond clair, les outils à
droite sur un fond sombre, les réglages et le bouton rouge en bas. Sans fichier, la colonne montre
les outils qui n'en demandent pas et les derniers utilisés ; avec un fichier, seulement ceux qui s'y
appliquent. `Ctrl K` cherche un outil. Les filigranes, numéros, en-têtes, recadrages et mises en
page s'affichent avec le vrai résultat avant d'enregistrer. Des fichiers glissés sur l'icône de
`Workbench.exe` arrivent comme s'ils avaient été posés sur la table.

La liste des derniers fichiers est dans `%APPDATA%\Workbench\recents.json` ; « Oublier ces
fichiers » la vide.

Palette (`src\dessin.rs`) : table `#F2F5F4`, nuit `#1B1E20`, rouge crayon `#D8321C`. Polices :
Schibsted Grotesk pour le texte et les titres, JetBrains Mono pour les dimensions et les durées.
Elles sont **dans le .exe** (`assets\fonts\`, licence SIL OFL) ; les symboles qui leur manquent
viennent de Segoe UI, présente sur tout Windows. Logo : un B fait de deux tiroirs (`assets\logo.svg`).

Choix assumés :
- une photo HEIC (iPhone, couleurs Display P3) ressort sans son profil de couleurs : les teintes très
  vives peuvent paraître un peu moins saturées. Les jpg, png et webp, eux, gardent le leur ;
- annuler (`Ctrl Z`) existe pour le rangement des pages et les annotations, pas ailleurs. Le bouton « Annuler » pendant un traitement existe ;
- Couper ne traite qu'un fichier à la fois (le premier de la liste) ;
- le QR code est toujours sur fond blanc (un code clair sur fond sombre se lit mal).

## Organisation

```
Workbench\
  README.md
  Cargo.toml, Cargo.lock, build.rs   le projet Rust (build.rs intègre l'icône au .exe)
  build.ps1              construction de l'appli installée (E:\04_Apps\Workbench\)
  src\
    main.rs              l'application : état, dépôt de fichiers, file de traitement, fenêtre
    catalogue.rs         la liste des 53 outils et ce que chacun accepte
    cote.rs              la colonne de droite : recherche, outils, derniers fichiers, OnlyOffice
    atelier.rs           les écrans PDF : pages, annotations, aperçu, réglages
    panneaux.rs          un panneau par outil hors PDF
    pdf.rs, pdf_tests.rs les opérations sur les PDF et leurs essais
    pdfium.rs, calque.rs lecture des PDF (pdfium.dll), écriture de texte et de dessins
    ocr.rs               reconnaissance de texte de Windows
    bureau.rs            OnlyOffice et page web
    dessin.rs            palette, polices, boutons, zone de dépôt, anneau de progression
    moteur.rs            annulation, erreurs, lancement d'un programme externe, chemins
    convert.rs           ffmpeg : convertir, redimensionner, couper, vignettes
    fond.rs              détourage (u2net, ONNX Runtime)
    archives.rs          zip : lister, extraire, créer, garde-fous
    securite.rs          Windows Defender + signaux locaux
    outils.rs            QR code, mots de passe, empreintes
  assets\                logo.svg, icon.ico, icon256.png, qpdf-LICENCE.txt, fonts\ (.ttf + LICENCES.txt)
  ancien-python\         la version 1 (Tkinter), telle qu'elle était ; plus maintenue
  dist\                  ancienne sortie de build.ps1 (avant le 2026-11-25), ignorée par git
```

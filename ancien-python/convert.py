import json
import os
import pathlib
import shutil
import subprocess
import threading
import time

from PIL import Image, ImageFilter, ImageOps

Image.MAX_IMAGE_PIXELS = 1_000_000_000

FORMATS: dict[str, list[str]] = {
    "image": ["png", "jpg", "jpeg", "webp", "avif", "gif", "bmp", "tiff"],
    "video": ["mp4", "webm", "mkv", "mov", "avi", "gif"],
    "audio": ["mp3", "wav", "flac", "ogg", "m4a", "aac", "opus"],
}

FIXES = ("png", "jpg", "jpeg", "bmp", "tiff")

TIMEOUT = 3600


class ConversionError(Exception):
    pass


class Annule(ConversionError):
    pass


_FFMPEG = ["ffmpeg", "-y", "-hide_banner", "-loglevel", "error", "-nostdin"]

_PROCS: set = set()
_ANNULE = threading.Event()


def annuler():
    _ANNULE.set()
    for p in list(_PROCS):
        try:
            p.kill()
        except Exception:
            pass


def reprendre():
    _ANNULE.clear()


def annulation_demandee() -> bool:
    return _ANNULE.is_set()


def _stop():
    if _ANNULE.is_set():
        raise Annule("annulé")


def anime(path) -> bool:
    try:
        with Image.open(path) as im:
            im.seek(1)
        return True
    except Exception:
        return False


def media_kind(path) -> str | None:
    ext = pathlib.Path(path).suffix.lower().lstrip(".")
    if ext == "gif" and anime(path):
        return "video"
    for kind, exts in FORMATS.items():
        if ext in exts:
            return kind
    return None


def a_du_son(path) -> bool:
    if shutil.which("ffprobe") is None:
        return True
    try:
        r = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries",
                            "stream=index", "-of", "csv=p=0", str(path)],
                           capture_output=True, text=True, timeout=30)
    except (subprocess.TimeoutExpired, OSError):
        return True
    return r.returncode != 0 or bool(r.stdout.strip())


def targets_for(path) -> list[str]:
    kind = media_kind(path)
    if kind == "image":
        return list(FORMATS["image"])
    if kind == "video":
        if pathlib.Path(path).suffix.lower() == ".gif":
            return list(dict.fromkeys(FORMATS["image"] + FORMATS["video"]))
        return FORMATS["video"] + (FORMATS["audio"] if a_du_son(path) else [])
    if kind == "audio":
        return list(FORMATS["audio"])
    return []


_Q_IMG = {"low": 12, "normal": 5, "high": 2}
_Q_WEBP = {"low": 65, "normal": 82, "high": 95}
_Q_VID = {"low": 32, "normal": 23, "high": 18}
_Q_AUD = {"low": "96k", "normal": "192k", "high": "320k"}


def _image_args(dst_ext, quality):
    if dst_ext in ("jpg", "jpeg"):
        return ["-q:v", str(_Q_IMG[quality])]
    if dst_ext == "webp":
        return ["-quality", str(_Q_WEBP[quality])]
    if dst_ext == "avif":
        return ["-crf", str(_Q_IMG[quality])]
    return []


_PAIR = "scale=trunc(iw/2)*2:trunc(ih/2)*2"


def _video_args(dst_ext, quality):
    q = str(_Q_VID[quality])
    if dst_ext in ("mp4", "mkv", "mov", "avi", "webm"):
        args = ["-vf", _PAIR, "-pix_fmt", "yuv420p"]
        if dst_ext == "webm":
            return args + ["-c:v", "libvpx-vp9", "-crf", q, "-b:v", "0", "-c:a", "libopus"]
        args += ["-c:v", "libx264", "-preset", "veryfast", "-crf", q,
                 "-c:a", "libmp3lame" if dst_ext == "avi" else "aac"]
        if dst_ext in ("mp4", "mov"):
            args += ["-movflags", "+faststart"]
        return args
    if dst_ext == "gif":
        return ["-vf", "fps=12,scale=480:-1:flags=lanczos", "-an"]
    return []


def _audio_args(dst_ext, quality):
    b = _Q_AUD[quality]
    if dst_ext == "mp3":
        return ["-c:a", "libmp3lame", "-b:a", b]
    if dst_ext in ("aac", "m4a"):
        return ["-c:a", "aac", "-b:a", b]
    if dst_ext == "ogg":
        return ["-c:a", "libvorbis", "-b:a", b]
    if dst_ext == "opus":
        return ["-c:a", "libopus", "-b:a", b]
    if dst_ext == "wav":
        return ["-c:a", "pcm_s16le"]
    if dst_ext == "flac":
        return ["-c:a", "flac"]
    return []


def _build_cmd(src, dst, src_kind, dst_ext, quality):
    args = _FFMPEG + ["-i", str(src)]
    if dst_ext in FORMATS["audio"]:
        if src_kind == "video":
            args.append("-vn")
        args += _audio_args(dst_ext, quality)
    elif dst_ext in FIXES:
        if src_kind == "video":
            args += ["-update", "1", "-frames:v", "1"]
        args += _image_args(dst_ext, quality)
    elif src_kind == "video" and dst_ext in FORMATS["video"]:
        args += _video_args(dst_ext, quality)
    else:
        args += _image_args(dst_ext, quality)
    args.append(str(dst))
    return args


def _tail(stderr) -> str:
    lines = [l for l in (stderr or "").strip().splitlines() if l.strip()]
    return "\n".join(lines[-10:])[-400:]


def _verifier(dst, returncode, stderr) -> pathlib.Path:
    dst = pathlib.Path(dst)
    if _ANNULE.is_set():
        dst.unlink(missing_ok=True)
        raise Annule("annulé")
    if returncode != 0:
        raise ConversionError(f"ffmpeg a échoué (code {returncode}): {_tail(stderr)}")
    if not dst.exists() or dst.stat().st_size == 0:
        raise ConversionError(f"fichier de sortie absent ou vide: {_tail(stderr)}")
    return dst


def _ffmpeg(cmd, dst, duration=None, progress=None) -> pathlib.Path:
    _stop()
    suivi = bool(duration and progress)
    if suivi:
        cmd = cmd[:-1] + ["-progress", "pipe:1", "-nostats"] + cmd[-1:]
    proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, text=True, errors="replace")
    _PROCS.add(proc)
    err, expire = [], []
    lecteur = threading.Thread(target=lambda: err.append(proc.stderr.read()), daemon=True)
    lecteur.start()
    alarme = threading.Timer(TIMEOUT, lambda: (expire.append(1), proc.kill()))
    alarme.start()
    try:
        for ligne in proc.stdout:
            if not suivi:
                continue
            ligne = ligne.strip()
            if ligne.startswith(("out_time_us=", "out_time_ms=")):
                val = ligne.split("=", 1)[1]
                if val not in ("N/A", ""):
                    progress(max(0.0, min(1.0, int(val) / (duration * 1_000_000))))
        code = proc.wait()
    finally:
        alarme.cancel()
        _PROCS.discard(proc)
        lecteur.join(timeout=5)
        proc.stdout.close()
        proc.stderr.close()
    if expire and not _ANNULE.is_set():
        pathlib.Path(dst).unlink(missing_ok=True)
        raise ConversionError(f"opération trop longue (> {TIMEOUT}s)")
    dst = _verifier(dst, code, err[0] if err else "")
    if progress:
        progress(1.0)
    return dst


def convert(src, dst, quality="normal", progress=None) -> pathlib.Path:
    if quality not in ("low", "normal", "high"):
        raise ConversionError(f"qualité inconnue: {quality}")
    if shutil.which("ffmpeg") is None:
        raise ConversionError("ffmpeg introuvable dans le PATH")

    src, dst = pathlib.Path(src), pathlib.Path(dst)
    src_kind = media_kind(src)
    dst_ext = dst.suffix.lower().lstrip(".")
    if dst_ext not in targets_for(src):
        if src_kind == "video" and dst_ext in FORMATS["audio"]:
            raise ConversionError("cette vidéo n'a pas de piste son à extraire")
        raise ConversionError(f"format cible '.{dst_ext}' non supporté pour une source {src_kind or 'inconnue'}")

    dst.parent.mkdir(parents=True, exist_ok=True)
    cmd = _build_cmd(src, dst, src_kind, dst_ext, quality)
    duration = probe(src).get("duration") if progress else None
    if progress and not duration:
        progress(0.5)
    return _ffmpeg(cmd, dst, duration, progress)


def probe(path) -> dict:
    info = {"width": None, "height": None, "duration": None}
    if media_kind(path) == "image":
        try:
            with Image.open(path) as im:
                info["width"], info["height"] = im.size
            return info
        except Exception:
            pass
    if shutil.which("ffprobe") is None:
        return info
    cmd = ["ffprobe", "-v", "error", "-show_entries", "stream=width,height:format=duration",
           "-of", "json", str(path)]
    try:
        result = subprocess.run(cmd, capture_output=True, text=True, errors="replace", timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        return info
    if result.returncode != 0:
        return info
    try:
        data = json.loads(result.stdout)
    except json.JSONDecodeError:
        return info
    for stream in data.get("streams", []):
        if "width" in stream and "height" in stream:
            info["width"], info["height"] = stream["width"], stream["height"]
            break
    duration = data.get("format", {}).get("duration")
    if duration is not None:
        try:
            info["duration"] = float(duration)
        except ValueError:
            pass
    return info


def _strip_vf(args):
    args = list(args)
    if "-vf" in args:
        i = args.index("-vf")
        del args[i:i + 2]
    return args


def resize(src, dst, width=None, height=None, keep_ratio=True, progress=None) -> pathlib.Path:
    if width is None and height is None:
        raise ConversionError("resize: indiquer au moins une largeur ou une hauteur")
    if not keep_ratio and (width is None or height is None):
        raise ConversionError("resize: keep_ratio=False nécessite largeur ET hauteur")

    src, dst = pathlib.Path(src), pathlib.Path(dst)
    dst.parent.mkdir(parents=True, exist_ok=True)
    _stop()

    if media_kind(src) == "image":
        if progress:
            progress(0.05)
        try:
            img = Image.open(src)
            if keep_ratio:
                if width is not None:
                    height = max(1, round(img.height * width / img.width))
                else:
                    width = max(1, round(img.width * height / img.height))
            width, height = max(1, int(width)), max(1, int(height))
            if dst.suffix.lower() in (".jpg", ".jpeg") and max(width, height) > 65500:
                raise ConversionError(
                    f"un JPEG ne peut pas dépasser 65 500 pixels de côté (vous demandez "
                    f"{max(width, height)}). Réduisez l'agrandissement.")
            if width < img.width:
                img.draft("RGB", (width, height))
            img = ImageOps.exif_transpose(img)
        except ConversionError:
            raise
        except Exception as e:
            raise ConversionError(f"image illisible: {e}")
        if progress:
            progress(0.3)
        source = img
        img = _en_rvb(img).resize((width, height), Image.LANCZOS, reducing_gap=2.0)
        if progress:
            progress(0.75)
        dst = _sauver(img, dst, source)
        if progress:
            progress(1.0)
        return dst

    if shutil.which("ffmpeg") is None:
        raise ConversionError("ffmpeg introuvable dans le PATH")
    dst_ext = dst.suffix.lower().lstrip(".")
    auto = "-1" if dst_ext == "gif" else "-2"
    if auto == "-2":
        width = width if width is None else max(2, width - width % 2)
        height = height if height is None else max(2, height - height % 2)
    if keep_ratio:
        vf = f"scale={width}:{auto}" if width is not None else f"scale={auto}:{height}"
    else:
        vf = f"scale={width}:{height}"

    cmd = _FFMPEG + ["-i", str(src), "-vf", vf]
    if media_kind(src) == "video" and dst_ext in FORMATS["video"]:
        cmd += _strip_vf(_video_args(dst_ext, "normal"))
    cmd.append(str(dst))

    return _ffmpeg(cmd, dst, probe(src).get("duration") if progress else None, progress)


def _en_rvb(img):
    if img.mode == "P":
        return img.convert("RGBA" if img.info.get("transparency") is not None else "RGB")
    if img.mode in ("RGB", "RGBA", "L"):
        return img
    return img.convert("RGB")


def _sauver(img, dst, source=None) -> pathlib.Path:
    dst = pathlib.Path(dst)
    dst.parent.mkdir(parents=True, exist_ok=True)
    info = (source.info if source is not None else img.info) or {}

    garde = {}
    if info.get("icc_profile") and (source is None or source.mode == img.mode or source.mode == "P"):
        garde["icc_profile"] = info["icc_profile"]
    if info.get("exif"):
        garde["exif"] = info["exif"]

    if dst.suffix.lower() in (".jpg", ".jpeg", ".bmp"):
        if img.mode != "RGB":
            fond = Image.new("RGB", img.size, (255, 255, 255))
            fond.paste(img, mask=img.split()[-1] if img.mode in ("RGBA", "LA") else None)
            img = fond
    if dst.suffix.lower() in (".jpg", ".jpeg", ".webp"):
        garde["quality"] = 95
    try:
        img.save(dst, **garde)
    except (OSError, ValueError) as e:
        if not garde.keys() & {"icc_profile", "exif"}:
            raise
        garde.pop("icc_profile", None)
        garde.pop("exif", None)
        img.save(dst, **garde)
    return dst


def affiner(img, scale=2, force=60):
    img = _en_rvb(img)
    if scale != 1:
        img = img.resize((max(1, img.width * scale), max(1, img.height * scale)), Image.LANCZOS)
    return img.filter(ImageFilter.UnsharpMask(radius=2, percent=force, threshold=3))


def enhance(src, dst, scale=2, force=60, progress=None) -> pathlib.Path:
    src = pathlib.Path(src)
    if media_kind(src) != "image":
        if anime(src):
            raise ConversionError("La netteté ne marche pas sur une image animée : "
                                  "elle ne garderait que la première image.")
        raise ConversionError("enhance: source doit être une image (pas vidéo/audio)")
    _stop()

    if progress:
        progress(0.15)
    try:
        img = Image.open(src)
        img.load()
        img = ImageOps.exif_transpose(img)
    except Exception as e:
        raise ConversionError(f"image illisible: {e}")

    source = img
    img = affiner(img, scale, force)
    if progress:
        progress(0.9)

    dst = _sauver(img, dst, source)
    if progress:
        progress(1.0)
    return dst


def thumbnail(src, dst_png, max_px=480) -> pathlib.Path:
    src = pathlib.Path(src)
    kind = media_kind(src)
    if kind == "audio":
        raise ConversionError("pas d'aperçu pour un fichier audio")
    if shutil.which("ffmpeg") is None:
        raise ConversionError("ffmpeg introuvable dans le PATH")

    dst_png = pathlib.Path(dst_png)
    dst_png.parent.mkdir(parents=True, exist_ok=True)
    vf = f"scale='min(iw,{max_px})':-2"
    cmd = _FFMPEG + ["-i", str(src)]
    if kind == "video":
        cmd += ["-update", "1", "-frames:v", "1"]
    cmd += ["-vf", vf, str(dst_png)]
    return _ffmpeg(cmd, dst_png)


_VERROU = threading.Lock()
_SESSION = None

MODELE = "u2net"
_URL = f"https://github.com/danielgatis/rembg/releases/download/v0.0.0/{MODELE}.onnx"
_MOYENNE, _ECART = (0.485, 0.456, 0.406), (0.229, 0.224, 0.225)
_COTE = 320

_FONDS = {"blanc": (255, 255, 255), "creme": (0xFA, 0xF3, 0xE8)}


TAILLE_MODELE = 176
_TAILLE_MINI = 100 << 20


def _fichier_modele() -> pathlib.Path:
    maison = pathlib.Path(os.environ.get("U2NET_HOME") or pathlib.Path.home() / ".u2net")
    for chemin in (maison / f"{MODELE}.onnx",
                   pathlib.Path.home() / ".rembg" / "models" / MODELE / f"{MODELE}.onnx"):
        if _entier(chemin):
            return chemin
    return maison / f"{MODELE}.onnx"


def _entier(chemin) -> bool:
    try:
        return chemin.stat().st_size >= _TAILLE_MINI
    except OSError:
        return False


def modele_pret() -> bool:
    return _entier(_fichier_modele())


def _telecharger_modele(dst, progress=None) -> pathlib.Path:
    import urllib.request
    dst.parent.mkdir(parents=True, exist_ok=True)
    tmp = dst.with_suffix(".part")
    try:
        with urllib.request.urlopen(_URL, timeout=60) as r:
            attendu = int(r.headers.get("Content-Length") or 0)
            recu = 0
            with open(tmp, "wb") as f:
                while bloc := r.read(1 << 20):
                    _stop()
                    f.write(bloc)
                    recu += len(bloc)
                    if progress and attendu:
                        progress(recu / attendu)
        if attendu and recu != attendu:
            raise ConversionError(f"téléchargement interrompu ({recu // 2**20} Mo reçus sur "
                                  f"{attendu // 2**20}). Vérifiez la connexion et réessayez.")
        if recu < _TAILLE_MINI:
            raise ConversionError("le fichier téléchargé est trop petit pour être le modèle")
        tmp.replace(dst)
    except Exception:
        tmp.unlink(missing_ok=True)
        raise
    return dst


def precharger_modele(progress=None):
    global _SESSION
    with _VERROU:
        if _SESSION is None:
            import onnxruntime
            fichier = _fichier_modele()
            if not _entier(fichier):
                _telecharger_modele(fichier, progress)
            options = onnxruntime.SessionOptions()
            options.log_severity_level = 3
            _SESSION = onnxruntime.InferenceSession(str(fichier), options,
                                                    providers=["CPUExecutionProvider"])
    return _SESSION


def modele_charge() -> bool:
    return _SESSION is not None


def _masque_sujet(img):
    import numpy as np
    session = precharger_modele()
    petite = np.array(img.convert("RGB").resize((_COTE, _COTE), Image.LANCZOS), dtype=np.float32)
    petite /= max(petite.max(), 1e-6)
    for c in range(3):
        petite[:, :, c] = (petite[:, :, c] - _MOYENNE[c]) / _ECART[c]
    entree = np.expand_dims(petite.transpose(2, 0, 1), 0)

    sortie = session.run(None, {session.get_inputs()[0].name: entree})[0][:, 0, :, :]
    mini, maxi = sortie.min(), sortie.max()
    sortie = (sortie - mini) / max(maxi - mini, 1e-6)
    gris = Image.fromarray((np.squeeze(sortie) * 255).astype("uint8"), mode="L")
    return gris.resize(img.size, Image.LANCZOS)


def remove_background(src, dst_png, fond="transparent", adoucissement=0, progress=None) -> pathlib.Path:
    src = pathlib.Path(src)
    if media_kind(src) != "image":
        if anime(src):
            raise ConversionError("Le détourage ne marche pas sur une image animée : "
                                  "il ne garderait que la première image.")
        raise ConversionError("Le détourage ne marche que sur une image.")
    dst_png = pathlib.Path(dst_png)
    if dst_png.suffix.lower() != ".png":
        raise ConversionError("le détourage doit être enregistré en .png (seul format qui garde la transparence)")
    if fond not in ("transparent", *_FONDS):
        raise ConversionError(f"fond inconnu: {fond}")
    _stop()

    if progress:
        progress(0.05)
    try:
        precharger_modele()
        if progress:
            progress(0.35)
        _stop()
        img = ImageOps.exif_transpose(Image.open(src)).convert("RGBA")
        result = Image.composite(img, Image.new("RGBA", img.size, 0), _masque_sujet(img))
    except ConversionError:
        raise
    except Exception as e:
        raise ConversionError(f"détourage impossible: {e}")
    if progress:
        progress(0.85)

    if adoucissement:
        r, g, b, a = result.split()
        a = a.filter(ImageFilter.GaussianBlur(adoucissement / 5))
        result = Image.merge("RGBA", (r, g, b, a))

    if fond in _FONDS:
        fondimg = Image.new("RGB", result.size, _FONDS[fond])
        fondimg.paste(result, mask=result.split()[3])
        result = fondimg

    dst_png.parent.mkdir(parents=True, exist_ok=True)
    try:
        result.save(dst_png)
    except Exception as e:
        raise ConversionError(f"écriture impossible: {e}")
    if progress:
        progress(1.0)
    return dst_png

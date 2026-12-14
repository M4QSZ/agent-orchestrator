"""El runner de Cockpit antepone task, inp y out_path antes de ejecutar el script."""

import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def require_package(package, *modules):
    if any(importlib.util.find_spec(name) is None for name in modules):
        subprocess.run(
            [sys.executable, "-m", "pip", "install", "--quiet", "--no-input", package],
            check=True,
        )
        importlib.invalidate_caches()


def require_ffmpeg(*tools):
    if any(shutil.which(tool) is None for tool in tools):
        subprocess.run(["apt-get", "-qq", "update"], check=True)
        subprocess.run(
            ["apt-get", "-qq", "install", "-y", "--no-install-recommends", "ffmpeg"],
            check=True,
        )


def process_image(source, output, cutout):
    if cutout:
        require_package("rembg[cpu]", "rembg", "onnxruntime")
    require_package("Pillow", "PIL")
    from PIL import Image, ImageOps

    with Image.open(source) as original:
        image = ImageOps.exif_transpose(original)
        alpha = "A" in image.getbands() or "transparency" in image.info
        image = image.convert("RGBA" if alpha else "RGB")

    size = image.size
    if cutout:
        from rembg import new_session, remove

        session = new_session("u2netp", providers=["CPUExecutionProvider"])
        image = remove(image, session=session).convert("RGBA")
    elif max(size) < 3840:
        size = tuple(max(1, round(side * 3840 / max(size))) for side in size)
        image = image.resize(size, Image.Resampling.LANCZOS)

    image.save(output, format="PNG")
    with Image.open(output) as saved:
        saved.load()
        if saved.format != "PNG" or saved.size != size:
            raise ValueError("PNG inválido o con dimensiones incorrectas")
        if cutout:
            low, high = saved.getchannel("A").getextrema()
            if low == high:
                raise ValueError("El recorte no separó el fondo del sujeto")


def srt_time(ms):
    seconds, millis = divmod(ms, 1000)
    minutes, seconds = divmod(seconds, 60)
    hours, minutes = divmod(minutes, 60)
    return f"{hours:02d}:{minutes:02d}:{seconds:02d},{millis:03d}"


def transcribe(source, output):
    require_ffmpeg("ffmpeg")
    require_package("openai-whisper", "whisper", "torch", "numpy")
    import numpy as np
    import torch
    import whisper

    if not torch.cuda.is_available():
        raise RuntimeError("La transcripción requiere una GPU CUDA en Colab")

    # Acepta audio o video y limita el demultiplexor a archivos locales.
    pcm = subprocess.check_output([
        "ffmpeg", "-nostdin", "-v", "error", "-protocol_whitelist", "file",
        "-i", str(source), "-map", "0:a:0", "-ac", "1", "-ar", "16000",
        "-f", "f32le", "pipe:1",
    ])
    if not pcm:
        raise ValueError("No se pudo extraer audio")
    audio = np.frombuffer(pcm, dtype="<f4").copy()
    del pcm
    model = whisper.load_model("base", device="cuda")
    result = model.transcribe(audio, task="transcribe", fp16=True, verbose=None)

    cues = []
    last_end = 0
    for segment in result["segments"]:
        text = " ".join(segment["text"].split()).replace("-->", "->")
        if not text:
            continue
        start = max(last_end, round(segment["start"] * 1000))
        last_end = max(start + 1, round(segment["end"] * 1000))
        timing = f"{srt_time(start)} --> {srt_time(last_end)}"
        cues.append(f"{len(cues) + 1}\n{timing}\n{text}\n\n")
    if not cues:
        raise ValueError("Whisper no detectó voz para generar subtítulos")
    srt = "".join(cues)
    output.write_text(srt, encoding="utf-8")
    if output.read_text(encoding="utf-8") != srt:
        raise ValueError("El archivo SRT está incompleto")


def probe(path):
    return json.loads(subprocess.check_output([
        "ffprobe", "-v", "error", "-protocol_whitelist", "file",
        "-show_entries", "format=format_name,duration:stream=codec_type,codec_name,width,height",
        "-of", "json", str(path),
    ]))


def process_video(source, output):
    require_ffmpeg("ffmpeg", "ffprobe")
    tracks = sum(s["codec_type"] == "audio" for s in probe(source)["streams"])
    # scale ajusta la relación de aspecto del píxel si alguna dimensión es impar.
    command = [
        "ffmpeg", "-nostdin", "-y", "-v", "error", "-protocol_whitelist", "file",
        "-i", str(source), "-map", "0:V:0", "-map", "0:a?",
        "-vf", "hqdn3d=1.5:1:2.25:1.5,scale=ceil(iw/2)*2:ceil(ih/2)*2",
        "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k",
        "-movflags", "+faststart", "-f", "mp4",
    ]
    encoders = subprocess.check_output(["ffmpeg", "-hide_banner", "-encoders"], text=True)
    if "h264_nvenc" in encoders:
        # El binario puede incluir NVENC aunque la VM no tenga el hardware o el driver.
        gpu = ["-c:v", "h264_nvenc", "-preset", "p4", "-cq", "19", "-b:v", "0"]
        try:
            subprocess.run(command + gpu + [str(output)], check=True, stderr=subprocess.PIPE)
            validate_video(output, tracks)
            return
        except (subprocess.CalledProcessError, ValueError):
            # Reintentar también si NVENC terminó sin error pero dejó un MP4 inválido.
            pass

    cpu = ["-c:v", "libx264", "-preset", "medium", "-crf", "18"]
    subprocess.run(command + cpu + [str(output)], check=True)
    validate_video(output, tracks)


def validate_video(output, tracks):
    info = probe(output)
    container = info["format"]
    video = [s for s in info["streams"] if s["codec_type"] == "video"]
    audio = [s["codec_name"] for s in info["streams"] if s["codec_type"] == "audio"]
    if (
        "mp4" not in container["format_name"].split(",")
        or float(container.get("duration", 0)) <= 0
        or len(video) != 1
        or video[0]["codec_name"] != "h264"
        or min(video[0]["width"], video[0]["height"]) <= 0
        or audio != ["aac"] * tracks
    ):
        raise ValueError("MP4 inválido o faltan pistas de audio")
    subprocess.run([
        "ffmpeg", "-nostdin", "-v", "error", "-xerror", "-abort_on", "empty_output",
        "-protocol_whitelist", "file", "-i", str(output),
        "-map", "0:V:0", "-map", "0:a?", "-frames:v", "1", "-frames:a", "1",
        "-f", "null", "-",
    ], check=True)


def process_media(task, inp, out_path):
    if task not in ("upscale", "cutout", "transcribe", "video"):
        raise ValueError(f"Tarea de medios desconocida: {task}")
    source = Path(inp).resolve(strict=True)
    target = Path(out_path).absolute()
    if not source.is_file() or target.is_dir():
        raise ValueError("Se requieren rutas de archivo para entrada y salida")
    if target.exists() and source.samefile(target):
        raise ValueError("La salida no puede sobrescribir la entrada")

    # Reemplazar la salida de forma atómica tras validar el archivo temporal.
    target.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target.parent) as work:
        output = Path(work) / target.name
        if task in ("upscale", "cutout"):
            process_image(source, output, task == "cutout")
        elif task == "transcribe":
            transcribe(source, output)
        else:
            process_video(source, output)
        if not output.is_file() or output.stat().st_size == 0:
            raise ValueError("No se generó un archivo de salida válido")
        output.replace(target)


process_media(task, inp, out_path)
print("COCKPIT_COLAB_MEDIA_OK:" + out_path, flush=True)

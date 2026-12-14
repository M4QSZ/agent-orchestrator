# El runner antepone model, inp, prompt y out_glb como literales de Python.
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import venv


def validate_glb(path):
    # Un GLB de trimesh debe incluir la geometría en el propio archivo.
    size = path.stat().st_size
    with path.open("rb") as stream:
        if size < 32 or stream.read(12) != struct.pack("<4sII", b"glTF", 2, size):
            raise ValueError("Cabecera o longitud GLB 2.0 incorrecta")
        length, kind = struct.unpack("<I4s", stream.read(8))
        if kind != b"JSON" or length % 4 or length > size - 28:
            raise ValueError("Bloque JSON del GLB incorrecto")
        doc = json.loads(stream.read(length).decode("utf-8"))
        binary, kind = struct.unpack("<I4s", stream.read(8))
        if kind != b"BIN\0" or not binary or binary % 4 or stream.tell() + binary != size:
            raise ValueError("Bloque binario del GLB ausente o truncado")
    buffers = doc.get("buffers", [])
    if (doc.get("asset", {}).get("version") != "2.0" or len(buffers) != 1
            or "uri" in buffers[0] or not 0 <= binary - buffers[0].get("byteLength", 0) <= 3):
        raise ValueError("El GLB no contiene un búfer glTF 2.0 válido")

    def check_accessor(index, kind, widths):
        accessors = doc.get("accessors", [])
        views = doc.get("bufferViews", [])
        if not isinstance(index, int) or not 0 <= index < len(accessors):
            raise ValueError("Referencia a un accesor GLB inexistente")
        acc = accessors[index]
        view_id = acc.get("bufferView", -1)
        count = acc.get("count", 0)
        width = widths.get(acc.get("componentType"))
        if (not 0 <= view_id < len(views) or acc.get("type") != kind or not width
                or count < 3 or (kind == "SCALAR" and count % 3)):
            raise ValueError("Accesor de geometría GLB incorrecto")
        view = views[view_id]
        start, length = view.get("byteOffset", 0), view.get("byteLength", 0)
        offset, stride = acc.get("byteOffset", 0), view.get("byteStride", width)
        if (view.get("buffer") != 0 or start < 0 or start + length > buffers[0]["byteLength"]
                or offset < 0 or stride < width or offset + stride * (count - 1) + width > length):
            raise ValueError("Geometría fuera del búfer GLB")

    primitives = [p for mesh in doc.get("meshes", []) for p in mesh.get("primitives", [])]
    if not primitives or any(p.get("mode", 4) != 4 for p in primitives):
        raise ValueError("El GLB no contiene una malla de triángulos")
    for p in primitives:
        check_accessor(p.get("attributes", {}).get("POSITION"), "VEC3", {5126: 12})
        check_accessor(p.get("indices"), "SCALAR", {5121: 1, 5123: 2, 5125: 4})


# exec -f puede ejecutarse como celda, sin __file__. Un intérprete nuevo evita
# reutilizar bibliotecas ya importadas por Colab y libera la GPU al terminar.
_WORKER = r'''
import gc
import json
import os
from pathlib import Path
import subprocess
import sys


def install(*packages):
    if sys.prefix == sys.base_prefix:
        raise RuntimeError("No se activó el entorno temporal de generación 3D")
    subprocess.run([
        sys.executable, "-I", "-m", "pip", "--isolated", "install", "--quiet",
        "--no-input", "--disable-pip-version-check", "--only-binary=:all:", *packages,
    ], check=True)


def checkout(repo, revision, *paths):
    root = repo.split("/")[-1]
    subprocess.run(["git", "clone", "--quiet", "--filter=blob:none", "--no-checkout",
                    f"https://github.com/{repo}.git", root], check=True)
    subprocess.run(["git", "-C", root, "checkout", "--quiet", revision, "--", *paths], check=True)
    sys.path.insert(0, str(Path(root).resolve()))
    return root


def text_image(prompt):
    from diffusers import HunyuanDiTPipeline

    # El generador de formas solo admite imágenes. La etapa de texto es local.
    pipe = HunyuanDiTPipeline.from_pretrained(
        "Tencent-Hunyuan/HunyuanDiT-v1.1-Diffusers-Distilled",
        revision="527cf2ecce7c04021975938f8b0e44e35d2b1ed9",
        torch_dtype=torch.float16, use_safetensors=True,
    )
    pipe.enable_model_cpu_offload()
    return pipe(prompt=prompt, num_inference_steps=25, generator=torch.manual_seed(12345)).images[0]


def hunyuan(image, prompt):
    # El __init__ de shapegen importa PyMeshLab para posprocesado opcional.
    # Importar pipelines como submódulo de espacio de nombres evita esa dependencia.
    checkout("Tencent-Hunyuan/Hunyuan3D-2", "f8db63096c8282cb27354314d896feba5ba6ff8a",
             "hy3dgen/__init__.py", "hy3dgen/shapegen", ":(exclude)hy3dgen/shapegen/__init__.py")
    from hy3dgen.shapegen.pipelines import Hunyuan3DDiTFlowMatchingPipeline
    from huggingface_hub import snapshot_download

    if image is None:
        image = text_image(prompt)
        gc.collect()
        torch.cuda.empty_cache()

    folder = "hunyuan3d-dit-v2-mini"
    weights = snapshot_download(
        "tencent/Hunyuan3D-2mini", revision="f90a0f7df7d5e6f71109cf333f6a95a0ae3194a6",
        allow_patterns=[f"{folder}/config.yaml", f"{folder}/model.fp16.safetensors"],
    )
    pipe = Hunyuan3DDiTFlowMatchingPipeline.from_pretrained(
        weights, subfolder=folder, variant="fp16", use_safetensors=True, device="cuda",
    )
    return pipe(
        image=image, num_inference_steps=30, octree_resolution=256, num_chunks=8000,
        generator=torch.manual_seed(12345), output_type="trimesh", enable_pbar=False,
    )[0]


def triposg(source):
    # Revisión oficial con marching cubes de scikit-image, anterior a FlashVDM/diso.
    checkout("VAST-AI-Research/TripoSG", "843cf0e38d28f15adb940be9658ba860629c3042",
             "scripts", "triposg")
    from scripts.inference_triposg import BriaRMBG, TripoSGPipeline, run_triposg
    from huggingface_hub import snapshot_download

    weights = snapshot_download(
        "VAST-AI/TripoSG", revision="2c1c516d22d58db486a058d98d31bb6177344e06",
        allow_patterns=["*.json", "*.safetensors"],
    )
    masks = snapshot_download(
        "briaai/RMBG-1.4", revision="da1d078376e6691105a5530a374a010627fc60b5",
        allow_patterns=["config.json", "model.safetensors"],
    )
    rmbg = BriaRMBG.from_pretrained(masks).to("cuda").eval()
    pipe = TripoSGPipeline.from_pretrained(weights).to("cuda", torch.float16)
    return run_triposg(pipe, image_input=source, rmbg_net=rmbg, seed=42,
                       num_inference_steps=50, guidance_scale=7.0)


def trellis_weights(use_image):
    from huggingface_hub import hf_hub_download

    # Ambos modelos comparten los decodificadores del repositorio de imagen.
    image_repo = ("microsoft/TRELLIS-image-large", "25e0d31ffbebe4b5a97464dd851910efc3002d96")
    text_repo = ("microsoft/TRELLIS-text-large", "4aad9f4a110329a410974d7f41ce5333a9a1fc87")
    repo, revision = image_repo if use_image else text_repo
    path = hf_hub_download(repo, "pipeline.json", revision=revision)
    config = json.loads(Path(path).read_text(encoding="utf-8"))
    models = config["args"]["models"]
    del models["slat_decoder_gs"], models["slat_decoder_rf"]
    for key, ref in models.items():
        owner, sha = image_repo if "decoder" in key else (repo, revision)
        models[key] = "ckpts/" + Path(ref).name
        for suffix in (".json", ".safetensors"):
            hf_hub_download(owner, models[key] + suffix, revision=sha, local_dir="weights")
    Path("weights/pipeline.json").write_text(json.dumps(config), encoding="utf-8")
    return "weights"


def trellis(image, prompt):
    from types import ModuleType

    root = checkout("microsoft/TRELLIS", "193e0502b5cb3eb5997ec457d5340e95d09b158e",
                    ".gitmodules", "trellis")
    subprocess.run(["git", "-C", root, "submodule", "update", "--init", "--depth", "1",
                    "trellis/representations/mesh/flexicubes"], check=True)
    checkout("EasternJournalist/utils3d", "9a4eb15e4021b67b12c460c7057d642626897ec8", "utils3d")

    # FlexiCubes solo usa check_tensor(..., shape, throw=False) de Kaolin.
    # En Python 3.13 se pueden verificar esas dimensiones sin su extensión CUDA.
    def check_tensor(tensor, shape, *, throw):
        return tensor.ndim == len(shape) and all(
            n is None or n == actual for n, actual in zip(shape, tensor.shape)
        )

    checks = ModuleType("kaolin.utils.testing")
    checks.check_tensor = check_tensor
    sys.modules[checks.__name__] = checks
    os.environ.update(ATTN_BACKEND="xformers", SPCONV_ALGO="native")
    from trellis.pipelines import TrellisImageTo3DPipeline, TrellisTextTo3DPipeline

    weights = trellis_weights(image is not None)
    if image is not None:
        pipe = TrellisImageTo3DPipeline.from_pretrained(weights)
    else:
        pipe = TrellisTextTo3DPipeline.from_pretrained(weights)
    pipe.cuda()
    result = pipe.run(image if image is not None else prompt, seed=1, formats=["mesh"])
    mesh = result["mesh"][0]
    if not mesh.success:
        raise RuntimeError("TRELLIS no pudo extraer una superficie")
    # Misma conversión de Z arriba a Y arriba que to_glb, sin hornear texturas.
    vertices = mesh.vertices.detach().float().cpu().numpy()[:, [0, 2, 1]]
    vertices[:, 2] *= -1
    return trimesh.Trimesh(vertices, mesh.faces.detach().cpu().numpy(), process=False)


model, source, prompt = json.load(sys.stdin)
import torch

if not torch.cuda.is_available():
    raise RuntimeError(f"{model} requiere GPU CUDA. PyTorch {torch.__version__}, CUDA {torch.version.cuda}")
print(f"{model} · Python {sys.version.split()[0]} · PyTorch {torch.__version__} · "
      f"CUDA {torch.version.cuda} · {torch.cuda.get_device_name(0)}")

from PIL import Image, ImageOps

image = None
if source:
    with Image.open(source) as original:
        image = ImageOps.exif_transpose(original).convert("RGBA")
    if image.getchannel("A").getbbox() is None:
        raise ValueError("La imagen es completamente transparente")

# No instalar los requirements de entrenamiento, texturas ni otro PyTorch/CUDA.
packages = [
    "trimesh==4.7.4", "transformers==4.49.0", "tokenizers==0.21.4",
    "huggingface-hub==0.34.4", "safetensors>=0.5.3", "tqdm", "einops>=0.8.0",
    "scikit-image==0.25.2", "opencv-python-headless==4.11.0.86",
]
torch_packages = ["accelerate==1.5.2"]
if model == "trellis":
    packages += [
        "spconv-cu126==2.3.8", "cumm-cu126==0.7.11", "easydict==1.13",
        "plyfile==1.1.2", "open3d==0.20.0", "rembg==2.0.67", "onnxruntime==1.22.1",
    ]
    torch_packages.append("xformers==0.0.35")
else:
    packages += ["diffusers==0.33.1", "PyYAML"]
    if model == "triposg":
        packages += ["omegaconf==2.4.0", "jaxtyping==0.3.2", "typeguard==4.4.2"]
    if not source:
        packages.append("sentencepiece==0.2.1")
    if model == "triposg" or not source:
        torch_packages.append("peft==0.14.0")

install(*packages)
install("--no-deps", *torch_packages)
# El cuantizador opcional de Colab puede no ser compatible con el torch de la VM.
sys.modules["torchao"] = None
import numpy as np
import trimesh

if model == "hunyuan3d2":
    mesh = hunyuan(image, prompt)
elif model == "trellis":
    mesh = trellis(image, prompt)
else:
    mesh = triposg(source)

if (mesh is None or not len(mesh.faces) or not len(mesh.vertices)
        or not np.isfinite(mesh.vertices).all() or mesh.faces.min() < 0
        or mesh.faces.max() >= len(mesh.vertices)):
    raise RuntimeError(f"{model} devolvió una malla vacía o inválida")
mesh.export("mesh.glb", file_type="glb")
'''


def generate(model, inp, prompt, out_glb):
    model = model.strip() or "hunyuan3d2"
    if model not in ("hunyuan3d2", "trellis", "triposg"):
        raise ValueError(f"Modelo 3D desconocido: {model}")
    target = Path(out_glb)
    if not target.is_absolute() or "\n" in out_glb or "\r" in out_glb:
        raise ValueError("out_glb debe ser una ruta absoluta de una sola línea")
    source = Path(inp).resolve(strict=True) if inp.strip() else None
    if source is not None:
        if not source.is_file() or source == target.resolve():
            raise ValueError("La entrada debe ser una imagen local distinta del destino")
    elif model == "triposg":
        raise ValueError("TripoSG requiere una imagen")
    elif not prompt.strip():
        raise ValueError("Indica una imagen o un prompt para la generación 3D")

    target.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target.parent, prefix=".cockpit-mesh-") as work:
        env = Path(work) / "venv"
        venv.EnvBuilder(system_site_packages=True, symlinks=True, with_pip=False).create(env)
        result = subprocess.run(
            [str(env / "bin/python"), "-I", "-u", "-c", _WORKER],
            cwd=work, text=True, stderr=subprocess.PIPE,
            input=json.dumps([model, str(source) if source else "", "" if source else prompt]),
            env=dict(os.environ, HF_HUB_DISABLE_TELEMETRY="1", HF_HUB_DISABLE_IMPLICIT_TOKEN="1",
                     HF_HUB_DISABLE_PROGRESS_BARS="1", DO_NOT_TRACK="1", USE_TF="0", USE_FLAX="0"),
        )
        if result.returncode:
            detail = result.stderr.strip()[-3000:]
            raise RuntimeError(f"Falló {model} (código {result.returncode}): {detail}")
        staged = Path(work) / "mesh.glb"
        validate_glb(staged)
        os.replace(staged, target)
    print("COCKPIT_COLAB_3D_OK:" + out_glb, flush=True)


generate(model, inp, prompt, out_glb)

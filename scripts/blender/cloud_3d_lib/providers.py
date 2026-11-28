"""Adaptadores de clientes Gradio para cada espacio Cloud Image-to-3D (tiers S->D)."""

import os
import sys

from gradio_client import Client, handle_file


def extract_file_path(obj, prefer_exts=(".glb", ".gltf", ".obj", ".fbx")):
    """Recorre recursivamente una respuesta de Gradio buscando el archivo de malla."""
    found = []

    def _walk(x):
        if isinstance(x, str) and os.path.isfile(x):
            found.append(x)
        elif isinstance(x, dict):
            for k in ("path", "url", "name", "value"):
                v = x.get(k)
                if isinstance(v, str) and os.path.isfile(v):
                    found.append(v)
        elif isinstance(x, (list, tuple)):
            for item in x:
                _walk(item)

    _walk(obj)
    for ext in prefer_exts:
        for p in reversed(found):
            if p.lower().endswith(ext):
                return p
    return found[-1] if found else None


def run_trellis_v1(image_path: str, hf_token: str | None, seed: int, texture_size: int) -> str:
    """Ejecuta `trellis-community/TRELLIS` (Tier A)."""
    client = Client("trellis-community/TRELLIS", token=hf_token)
    try:
        client.predict(api_name="/start_session")
    except Exception:
        pass
    try:
        pre = client.predict(image=handle_file(image_path), api_name="/preprocess_image")
        pre_path = extract_file_path(pre, (".png", ".jpg", ".webp")) or image_path
    except Exception:
        pre_path = image_path
    res = client.predict(
        image=handle_file(pre_path),
        multiimages=[],
        seed=seed,
        ss_guidance_strength=7.5,
        ss_sampling_steps=12,
        slat_guidance_strength=3.0,
        slat_sampling_steps=12,
        multiimage_algo="stochastic",
        mesh_simplify=0.95,
        texture_size=texture_size,
        api_name="/generate_and_extract_glb",
    )
    glb = extract_file_path(res)
    if not glb:
        raise RuntimeError(f"TRELLIS returned no mesh: {res}")
    return glb


def run_hunyuan21(image_path: str, hf_token: str | None, seed: int) -> str:
    """Ejecuta `tencent/Hunyuan3D-2.1` (Tier S)."""
    client = Client("tencent/Hunyuan3D-2.1", token=hf_token)
    kwargs = dict(
        image=handle_file(image_path),
        mv_image_front=None,
        mv_image_back=None,
        mv_image_left=None,
        mv_image_right=None,
        steps=30,
        guidance_scale=5.0,
        seed=seed if seed > 0 else 1234,
        octree_resolution=256,
        check_box_rembg=True,
        num_chunks=8000,
        randomize_seed=(seed == 0),
    )
    try:
        res = client.predict(**kwargs, api_name="/generation_all")
    except Exception:
        res = client.predict(**kwargs, api_name="/shape_generation")
    glb = extract_file_path(res)
    if not glb:
        raise RuntimeError(f"Hunyuan3D-2.1 returned no mesh: {res}")
    return glb


def run_hunyuan2(image_path: str, hf_token: str | None, seed: int) -> str:
    """Ejecuta `tencent/Hunyuan3D-2` (Tier A)."""
    client = Client("tencent/Hunyuan3D-2", token=hf_token)
    kwargs = dict(
        caption=None,
        image=handle_file(image_path),
        mv_image_front=None,
        mv_image_back=None,
        mv_image_left=None,
        mv_image_right=None,
        steps=30,
        guidance_scale=5.0,
        seed=seed if seed > 0 else 1234,
        octree_resolution=256,
        check_box_rembg=True,
        num_chunks=8000,
        randomize_seed=(seed == 0),
    )
    try:
        res = client.predict(**kwargs, api_name="/generation_all")
    except Exception:
        res = client.predict(**kwargs, api_name="/shape_generation")
    glb = extract_file_path(res)
    if not glb:
        raise RuntimeError(f"Hunyuan3D-2 returned no mesh: {res}")
    return glb


def run_trellis_v2(
    image_path: str, hf_token: str | None, seed: int, max_tris: int, texture_size: int
) -> str:
    """Ejecuta `microsoft/TRELLIS.2` (Tier S)."""
    client = Client("microsoft/TRELLIS.2", token=hf_token)
    try:
        client.predict(api_name="/start_session")
    except Exception:
        pass
    try:
        pre = client.predict(input=handle_file(image_path), api_name="/preprocess_image")
        pre_path = extract_file_path(pre, (".png", ".jpg", ".webp")) or image_path
    except Exception:
        pre_path = image_path
    client.predict(
        image=handle_file(pre_path),
        seed=seed,
        resolution="1024",
        ss_guidance_strength=7.5,
        ss_guidance_rescale=0.7,
        ss_sampling_steps=12,
        ss_rescale_t=5.0,
        shape_slat_guidance_strength=7.5,
        shape_slat_guidance_rescale=0.5,
        shape_slat_sampling_steps=12,
        shape_slat_rescale_t=3.0,
        tex_slat_guidance_strength=1.0,
        tex_slat_guidance_rescale=0.0,
        tex_slat_sampling_steps=12,
        tex_slat_rescale_t=3.0,
        api_name="/image_to_3d",
    )
    res = client.predict(
        decimation_target=max(2000, min(max_tris, 300_000)),
        texture_size=texture_size,
        api_name="/extract_glb",
    )
    glb = extract_file_path(res)
    if not glb:
        raise RuntimeError(f"TRELLIS.2 returned no mesh: {res}")
    return glb


def run_sf3d(image_path: str, hf_token: str | None, texture_size: int) -> str:
    """Ejecuta `stabilityai/stable-fast-3d` (Tier B)."""
    client = Client("stabilityai/stable-fast-3d", token=hf_token)
    res = client.predict(
        input_image=handle_file(image_path),
        foreground_ratio=0.85,
        remesh_option="None",
        vertex_count=-1,
        texture_size=texture_size,
        api_name="/run_button",
    )
    glb = extract_file_path(res)
    if not glb:
        raise RuntimeError(f"Stable-Fast-3D returned no mesh: {res}")
    return glb


def run_triposg(
    image_path: str, hf_token: str | None, seed: int, max_tris: int, with_texture: bool
) -> str:
    """Ejecuta `VAST-AI/TripoSG` (Tier B)."""
    client = Client("VAST-AI/TripoSG", token=hf_token)
    try:
        client.predict(api_name="/start_session")
    except Exception:
        pass
    try:
        seg = client.predict(image=handle_file(image_path), api_name="/run_segmentation")
        seg_path = extract_file_path(seg, (".png", ".jpg", ".webp")) or image_path
    except Exception:
        seg_path = image_path
    mesh = client.predict(
        image=handle_file(seg_path),
        seed=seed,
        num_inference_steps=40,
        guidance_scale=7.0,
        simplify=True,
        target_face_num=max(2000, min(max_tris, 100_000)),
        api_name="/image_to_3d",
    )
    glb = extract_file_path(mesh)
    if not glb:
        raise RuntimeError(f"TripoSG returned no mesh: {mesh}")
    if with_texture:
        try:
            tex = client.predict(
                image=handle_file(seg_path),
                mesh_path=handle_file(glb),
                seed=seed,
                api_name="/run_texture",
            )
            tex_glb = extract_file_path(tex)
            if tex_glb:
                glb = tex_glb
        except Exception as e:
            print(f"[warn] TripoSG texture step skipped: {e}", file=sys.stderr)
    return glb


def run_instantmesh(image_path: str, hf_token: str | None, seed: int) -> str:
    """Ejecuta `TencentARC/InstantMesh` (Tier C)."""
    client = Client("TencentARC/InstantMesh", token=hf_token)
    pre = client.predict(
        input_image=handle_file(image_path),
        do_remove_background=True,
        api_name="/preprocess",
    )
    pre_path = extract_file_path(pre, (".png", ".jpg", ".webp")) or image_path
    client.predict(
        input_image=handle_file(pre_path),
        sample_steps=75,
        sample_seed=seed if seed > 0 else 42,
        api_name="/generate_mvs",
    )
    res = client.predict(api_name="/make3d")
    glb = extract_file_path(res)
    if not glb:
        raise RuntimeError(f"InstantMesh returned no mesh: {res}")
    return glb


def run_triposr_cpu(image_path: str, hf_token: str | None) -> str:
    """Último recurso Tier D: TripoSR en CPU sin cuota ZeroGPU (~60-90s, solo vertex colors)."""
    client = Client("AleenDG/3DGenTripoSR", token=hf_token)
    pre = client.predict(handle_file(image_path), True, 0.85, api_name="/preprocess")
    pre_path = extract_file_path(pre, (".png", ".jpg", ".webp")) or image_path
    res = client.predict(handle_file(pre_path), api_name="/generate")
    glb = extract_file_path(res)
    if not glb:
        raise RuntimeError(f"TripoSR-CPU returned no mesh: {res}")
    return glb


def dispatch_provider(prov: str, img_path: str, args) -> str:
    """Invoca el proveedor solicitado y devuelve la ruta al archivo 3D descargado."""
    if prov == "hunyuan21":
        return run_hunyuan21(img_path, args.hf_token, args.seed)
    if prov == "trellis2":
        return run_trellis_v2(img_path, args.hf_token, args.seed, args.max_tris, args.texture_size)
    if prov == "trellis":
        return run_trellis_v1(img_path, args.hf_token, args.seed, args.texture_size)
    if prov == "hunyuan2":
        return run_hunyuan2(img_path, args.hf_token, args.seed)
    if prov == "triposg":
        return run_triposg(img_path, args.hf_token, args.seed, args.max_tris, with_texture=True)
    if prov == "sf3d":
        return run_sf3d(img_path, args.hf_token, args.texture_size)
    if prov == "instantmesh":
        return run_instantmesh(img_path, args.hf_token, args.seed)
    if prov == "triposr_cpu":
        return run_triposr_cpu(img_path, args.hf_token)
    raise ValueError(f"Unknown provider: {prov}")

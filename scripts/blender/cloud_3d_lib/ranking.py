"""Ranking de calidad S->D de proveedores Cloud Image-to-3D (Hugging Face Spaces)."""

TIER_ORDER = {"S": 0, "A": 1, "B": 2, "C": 3, "D": 4}

PROVIDER_RANKING = [
    {
        "rank": 1,
        "id": "hunyuan21",
        "tier": "S",
        "space": "tencent/Hunyuan3D-2.1",
        "best_for": "Hero props, creatures, statues, detailed organic assets",
        "ai_action": "Keep PBR texture; decimate <=10k tris + Z=0 pivot. Ready for Roblox Studio.",
    },
    {
        "rank": 2,
        "id": "trellis2",
        "tier": "S",
        "space": "microsoft/TRELLIS.2",
        "best_for": "Hero props, stylized characters, clean PBR silhouettes",
        "ai_action": "Keep PBR texture; decimate <=10k tris + Z=0 pivot. Ready for Roblox Studio.",
    },
    {
        "rank": 3,
        "id": "trellis",
        "tier": "A",
        "space": "trellis-community/TRELLIS",
        "best_for": "Primary & secondary game props with reliable PBR textures",
        "ai_action": "Keep PBR texture; decimate <=10k tris + Z=0 pivot. Inspect 4 views.",
    },
    {
        "rank": 4,
        "id": "hunyuan2",
        "tier": "A",
        "space": "tencent/Hunyuan3D-2",
        "best_for": "Clean organic geometry + PBR (falls back to shape_generation if tex worker down)",
        "ai_action": "If textured: decimate <=10k. If shape-only: run Blender material_preset + bake_pbr_dir.",
    },
    {
        "rank": 5,
        "id": "triposg",
        "tier": "B",
        "space": "VAST-AI/TripoSG",
        "best_for": "Secondary props / sculptures needing crisp silhouette",
        "ai_action": "Decimate <=10k; if texture step was skipped, apply Blender material_preset + bake PBR.",
    },
    {
        "rank": 6,
        "id": "sf3d",
        "tier": "B",
        "space": "stabilityai/stable-fast-3d",
        "best_for": "Fast (~1s) mid-ground/background props where back-side detail is less critical",
        "ai_action": "Decimate <=10k + verify audit_back.jpg for softness; use for mid/bg props.",
    },
    {
        "rank": 7,
        "id": "instantmesh",
        "tier": "C",
        "space": "TencentARC/InstantMesh",
        "best_for": "Mid/background props when S/A/B quotas are full",
        "ai_action": "Run with --retopo-quads and apply Blender procedural material_preset if texture is blurry.",
    },
    {
        "rank": 8,
        "id": "triposr_cpu",
        "tier": "D",
        "space": "AleenDG/3DGenTripoSR",
        "best_for": "LAST RESORT ONLY (no ZeroGPU quota): distant bg props, rocks, or blockout reference",
        "ai_action": "DO NOT ship raw as hero asset. Vertex colors only + soft details: run --retopo-quads + Blender material_preset/bake PBR, or retry S/A tier with HF_TOKEN / Google AI Pro Colab.",
    },
]

PROVIDER_META = {p["id"]: p for p in PROVIDER_RANKING}
ALL_PROVIDERS = [p["id"] for p in PROVIDER_RANKING]


def providers_for_min_tier(min_tier: str) -> list[str]:
    """Devuelve los IDs de proveedores ordenados cuya calidad es >= `min_tier`."""
    max_idx = TIER_ORDER.get(min_tier.upper(), 4)
    return [p["id"] for p in PROVIDER_RANKING if TIER_ORDER[p["tier"]] <= max_idx]

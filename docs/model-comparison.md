# Comparación de modelos imagen/texto → 3D (diciembre 2026)

**Resumen (es).** Para piezas orgánicas (costillas, casco, cuna del Pilot) en GLB:

- **RTX 3090 de 24 GB (host GPU de la tribu), por defecto: TRELLIS.2-4B** (pesos MIT, PBR + GLB en un solo paso,
  bueno con superficies finas/abiertas). Pendiente: probarlo realmente en la 3090 (Microsoft sólo
  lo verificó en A100/H100) y confirmar si el horneado GLB usa *nvdiffrast* (licencia NVIDIA
  "1-Way Commercial") antes de un uso comercial.
- **RTX 2060 de 6 GB (estación de trabajo), respaldo: SF3D** (Stability Community License, libre mientras la
  facturación anual sea < US$1M) **o TripoSR** (MIT). Calidad gruesa: sirven para bloquear formas.
- **Hospedado, respaldo: TRELLIS.2 en fal.ai** (US$0,25–0,35 por generación; mismo modelo que el
  default). Alternativas baratas con propiedad clara de la salida: Stability API SF3D (US$0,10) o
  SPAR3D (US$0,04).
- **Hunyuan3D 2.x**: muy bueno, pero su licencia excluye UE, Reino Unido y Corea del Sur y exige
  otra licencia sobre 1M de usuarios activos mensuales.
- Texto → 3D: generar primero una imagen (el README de TRELLIS lo recomienda) y luego imagen → 3D.

Todo lo marcado **unverified** viene de fuentes secundarias o de inferencia propia. No es asesoría
legal; leer la licencia real antes de publicar. Fuentes consultadas el 2026-12-03.

---

## Detail (en)

Use case: organic pieces (ribs, helmet, seat cradle), exported as GLB, by a small cooperative ("tribe") that may use them in a commercial or public project. I checked the facts below against the primary sources on 2026-12-03: GitHub READMEs and LICENSE files (GitHub API), Hugging Face model APIs, vendor pricing pages and terms of service. Anything marked **unverified** comes from a secondary source or is my own inference. This is not legal advice. Read the actual license before you ship.

### 1. Open-weight models

Legend: **6G** means it fits a 6 GB RTX 2060; **24G** means it fits a 24 GB RTX 3090. "Latest" is the last push to the GitHub repo or the last update to the HF weights.

| Model | License (weights) | Commercial conditions | VRAM (shape / texture) | 6G | 24G | Input → Output | Latest |
|---|---|---|---|---|---|---|---|
| **TRELLIS (v1)** [repo](https://github.com/microsoft/TRELLIS) | MIT ([HF](https://huggingface.co/microsoft/TRELLIS-image-large)) | Free. But the submodules diffoctreerast and modified FlexiCubes have their own licenses (README §License) | ≥16 GB "necessary" (README) | No | Yes | Image (also multi-image, tuning-free) or text → textured mesh / GLB, 3DGS, radiance field. The README says text-to-3D is weaker and advises text→image→3D | Repo pushed 2026-10-27; last release note 2025-03-25 (text models, training) |
| **TRELLIS.2-4B** [repo](https://github.com/microsoft/TRELLIS.2) | MIT ([HF](https://huggingface.co/microsoft/TRELLIS.2-4B)) | Free. But it depends on **nvdiffrast** and **nvdiffrec**. nvdiffrast is the "Nvidia Source Code License (1-Way Commercial)" ([LICENSE](https://github.com/NVlabs/nvdiffrast/blob/main/LICENSE.txt)). My reading is that this does not permit commercial use by third parties. Check whether GLB baking needs it (**unverified**) | "≥24 GB necessary", verified on A100/H100 only. Community GGUF ports claim 6–16 GB (**unverified**: [GGUF weights](https://huggingface.co/Aero-Ex/Trellis2-GGUF), [guide](https://dailytopai.com/article/how-to-run-trellis-2-3d-ai-locally-on-just-6gb-vram-with-gguf-44.html)) | GGUF only, unverified | Yes, at the stated minimum (3090 itself untested) | Image → mesh + full **PBR** (base color, roughness, metallic, opacity) → **GLB** via `o_voxel.postprocess.to_glb`. Handles open, non-manifold and internal surfaces. Also shape-conditioned texturing | Repo 2026-07-10; HF weights 2025-12-27; paper arXiv 2512.14692 |
| **Hunyuan3D 2.0** [repo](https://github.com/Tencent-Hunyuan/Hunyuan3D-2) | Tencent Hunyuan 3D 2.0 Community License | **Not licensed in the EU, UK or South Korea.** If you have >1M MAU, you need a separate Tencent license (2.1 text, §4. 2.0 is assumed to match, **unverified**) | 6 GB shape; 16 GB shape+texture (README) | Shape only, borderline | Yes | Image, or multi-view with 2mv → mesh + RGB texture (GLB) | 2025-10-28 |
| **Hunyuan3D 2mini / 2mv** (same repo; [HF 2mini](https://huggingface.co/tencent/Hunyuan3D-2mini)) | Same Tencent community license | Same as above | 0.6B shape DiT; `--low_vram_mode`, turbo/FlashVDM. A 6 GB figure is not stated for mini specifically (**unverified**) | Probably shape-only (**unverified**) | Yes | Image / multi-view → shape; texture via the 2.0 Paint model | Weights 2025-03-18/19 |
| **Hunyuan3D 2.1** [repo](https://github.com/Tencent-Hunyuan/Hunyuan3D-2.1) | Tencent Hunyuan 3D 2.1 Community License ([LICENSE](https://github.com/Tencent-Hunyuan/Hunyuan3D-2.1/blob/main/LICENSE)) | Territory excludes EU/UK/South Korea; >1M MAU needs a separate license (§4) | 10 GB shape; 21 GB texture; 29 GB together (README) | No | Yes, if the stages run separately (**unverified**) | Image → mesh + **PBR** texture | 2025-06-13 release; repo 2025-10-17 |
| **Hunyuan3D 2.5 / 3.0 / 3.1 / 3.6** | **No open weights.** Tencent's HF lists only 1, 2, 2mini, 2mv, 2.1, Part and Omni ([HF API](https://huggingface.co/api/models?author=tencent&search=Hunyuan3D)) | Hosted only (see §2) | – | – | – | – | – |
| **Hunyuan3D-Omni** [repo](https://github.com/Tencent-Hunyuan/Hunyuan3D-Omni) | Tencent Hunyuan community license (HF) | Same territory and MAU terms | 10 GB (README) | No | Yes | Image + control (point cloud, voxel, **skeleton**, **bbox**) → shape. Useful for fitting a seat cradle or helmet to a bounding box | 2025-09-25 |
| **Hunyuan3D-Part** [repo](https://github.com/Tencent-Hunyuan/Hunyuan3D-Part) | Tencent Hunyuan 3D-Part Community License | Excludes EU/UK/SK | not stated | ? | Probably (**unverified**) | Mesh → part segmentation and part generation | 2025-12-05 |
| **SF3D** [repo](https://github.com/Stability-AI/stable-fast-3d) | Stability AI Community License ([LICENSE](https://github.com/Stability-AI/stable-fast-3d/blob/main/LICENSE.md)) | Free for research/non-commercial use, and for commercial use **if annual revenue is under US$1M**. Above that the license terminates and you need an Enterprise license | ~6 GB default (README) | Yes, tight | Yes | Single image → UV-unwrapped textured mesh + roughness/metallic, **GLB**. ~1 s, low-poly, smooth | Repo 2025-01-22 |
| **SPAR3D** [repo](https://github.com/Stability-AI/stable-point-aware-3d) | Stability AI Community License (HF) | Same $1M threshold | 10.5 GB default; ~7 GB with `SPAR3D_LOW_VRAM=1` (README) | Very likely not | Yes | Image → point cloud (editable) → textured mesh GLB | Repo 2025-05-05 |
| **TripoSR** [repo](https://github.com/VAST-AI-Research/TripoSR) | MIT ([HF](https://huggingface.co/stabilityai/TripoSR)) | Free | ~6 GB (README) | Yes, tight | Yes | Image → mesh with vertex colors, or baked texture (`--bake-texture`); OBJ/GLB. Coarse (2024 quality) | Repo 2026-06-04 |
| **TripoSG** [repo](https://github.com/VAST-AI-Research/TripoSG) | MIT | Free | ≥8 GB (README) | No | Yes | Image (+ scribble variant) → **shape only**, good detail | 2025-04 |
| **TripoSF** [repo](https://github.com/VAST-AI-Research/TripoSF) | MIT | Free | ≥12 GB at 1024³ | No | Yes | **VAE/reconstruction only** (SparseFlex). Not an image→3D generator | 2025-04-07 |
| **Step1X-3D** [repo](https://github.com/stepfun-ai/Step1X-3D) | Apache-2.0 | Free | 27 GB geometry+texture (29 GB with label model); geometry alone is lower (**unverified**) | No | Geometry yes; full pipeline over 24 GB as published | Image → shape (1.3B) + texture (3.5B) | 2025-05-13 weights; repo 2025-09-08 |
| **Direct3D-S2** [repo](https://github.com/DreamTechAI/Direct3D-S2) | MIT | Free | ≥10 GB at 512 (not recommended); ~24 GB at 1024 (README) | No | Borderline | Image → high-res **shape only** | HF 2026-11-19 |
| **Direct3D-V3 + VecShape** (new, Nov 2026) [repo](https://github.com/DreamTechAI/Direct3D-V3), [VecShape](https://github.com/DreamTechAI/VecShape) | MIT ([HF](https://huggingface.co/wushuang98/Direct3D-V3)) | Free. **But the default `infer.py` calls Qwen-Image-2.1-Turbo under a research license**, and the README says commercial use of Qwen needs permission. Use `--no-enhance` or your own normal/clay image | Not stated; `--max-tokens` knob for OOM | Unknown | Unknown (**unverified**) | Image (+ optional coarse mesh) → very detailed **shape only**, GLB. Texture model "not yet released". Needs CUDA 13 / PyTorch 2.14 | 2026-11-19 (VecShape 2026-11-27) |
| **InstantMesh** [repo](https://github.com/TencentARC/InstantMesh) | Apache-2.0 ([HF](https://huggingface.co/TencentARC/InstantMesh)) | Free. The Zero123++ base weights' license was not checked (**unverified**) | Not stated. Single-GPU option exists | Unlikely | Yes | Image → multi-view (Zero123++) → textured mesh (OBJ/GLB). 2024-era quality | 2025-01-03 |
| **PartCrafter** [repo](https://github.com/wgsxm/PartCrafter) | MIT (built on TripoSG) | Free | ≥8 GB | No | Yes | Image → **multiple separate part meshes** (e.g. helmet shell, visor) | 2026-04-16 |
| **AniGen** (VAST, 2026) [repo](https://github.com/VAST-AI-Research/AniGen) | MIT code/weights. **But the bundled CUBVH is non-commercial** (README) | Commercial use blocked unless CUBVH is replaced | ≥18 GB; verified on RTX 3090 | No | Yes | Image → rigged mesh (skeleton + skin) | 2026-02/04 |
| **Arbor** (Stability, 2026) [repo](https://github.com/Stability-AI/arbor) | Stability Community License ([HF](https://huggingface.co/StabilityLabs/arbor)) | $1M revenue threshold | ≥16 GB (peak ~14 GB) | No | Yes | **Text + constraint meshes** (hull/avoid/touch) → mesh. Good for "fit this cradle to this volume" | HF 2026-11-30 |

Quality notes for organic shapes (ribs, helmet, cradle):
- Native-3D latent models (TRELLIS.2, Hunyuan 2.1, TripoSG, Direct3D-S2/V3, Step1X) produce clearly better smooth, curved organic geometry than the 2024 feed-forward reconstructors (TripoSR, SF3D, InstantMesh). The vendors' READMEs and papers make this claim; I did not benchmark it (**unverified**).
- TRELLIS.2 is the only open model here that is MIT, PBR and GLB end-to-end in one pipeline. It also handles thin and open surfaces, which helps with rib cages.
- Hunyuan 2.1 is comparably strong, but its territorial exclusion matters if any tribe member or distribution channel is in the EU, UK or South Korea.
- Thin, repeated structures like ribs are a known weak spot for single-image generators. Plan on Blender cleanup, or use part-based tools (PartCrafter, Hunyuan3D-Part) (**unverified** general observation).

### 2. Hosted APIs

| Service | Models / price per generation | Output | Output ownership (ToS) |
|---|---|---|---|
| **fal.ai** ([model list API](https://api.fal.ai/v1/models?category=image-to-3d)) | TRELLIS **$0.02** ([page](https://fal.ai/models/fal-ai/trellis)); **TRELLIS.2 $0.25 / $0.30 / $0.35** at 512/1024/1536 ([page](https://fal.ai/models/fal-ai/trellis-2)); Hunyuan3D v2 **$0.16** ([page](https://fal.ai/models/fal-ai/hunyuan3d/v2)); Hunyuan 3.1 rapid **$0.225** (+$0.15 PBR); 3.1 pro **$0.375**; Hunyuan 3.6 **$1.40** textured / $0.60 geometry; Tripo v2.5 and H3.1 **$0.20 / $0.30 / $0.40** (none/std/HD texture); Tripo P2 **$1.00–1.30**; Meshy v6/v7.1 **$0.80 / $1.20** (untextured/textured); Rodin v2.5 **$0.40** (+$0.80 HighPack); SAM-3 3D Objects $0.02; Hitem3D v3 $2.10–9.10. All of these are tagged `license_type: commercial` in fal's API | GLB (shown in the samples); some also offer FBX | [fal terms](https://fal.ai/terms): fal does not claim IP in outputs, but there is no explicit assignment. Third-party model terms may apply (§14) |
| **Replicate** | firtoz/trellis ~**$0.04** ([page](https://replicate.com/firtoz/trellis)); tencent/hunyuan3d-2 ~**$0.11**; hunyuan3d-2mv ~**$0.14**; ndreca/hunyuan3d-2.1 ~**$0.32**; prunaai/hunyuan3d-2 ~**$0.27**. No official SF3D or TRELLIS.2 page found | GLB | [Terms](https://replicate.com/terms) §5.1: the user owns outputs, commercial use is OK, **subject to the model's license**. So Hunyuan's EU/UK/SK exclusion still applies here |
| **Tripo API** ([docs pricing](https://docs.tripo3d.ai/get-started/pricing.html)) | $1 = 100 credits. Image→model: H2/H3 20 credits ($0.20) untextured, 30 ($0.30) textured; P1 40/50 credits. Text→model 10–40 credits | GLB, FBX, OBJ, USDZ ([developers](https://developers.tripo3d.ai/)) | Terms page blocked fetch (403). Secondary sources say paid users own outputs and free outputs are Tripo-owned or CC BY (**unverified**) |
| **Meshy API** ([API pricing](https://docs.meshy.ai/en/api/pricing)) | Meshy-6/7.1: 20 credits mesh-only, 30 textured (2K/4K), 35 (8K). Meshy-6-lite/T2: 5/15. USD per credit is not published (prepaid via subscription). Via fal: $0.80/$1.20 | GLB, FBX, OBJ, USDZ… (**unverified**) | [ToS §3.2](https://www.meshy.ai/terms-of-use): **paid plans own outputs**; free plan outputs are owned by Meshy, licensed **CC BY 4.0** (attribution required); Community-shared outputs are CC0. API needs Pro or higher ([pricing](https://www.meshy.ai/pricing)) |
| **Rodin / Hyper3D** ([pricing](https://hyper3d.ai/pricing)) | Native API only on the Business plan ($120/mo). Credits are $1.50 each direct. Secondary sources say Gen-2.5 is 0.5 credit/gen (**unverified**). **fal: $0.40/gen** | GLB/FBX/OBJ/USDZ (**unverified**) | Creator and above: "Unlimited export and any use". Terms not fetched (**unverified**) |
| **Stability API** ([pricing](https://docs.stability.ai/pricing)) | **SF3D 10 credits = $0.10**; **SPAR3D 4 credits = $0.04** (1 credit = $0.01) | GLB | [ToS §4(a)](https://stability.ai/2025-terms-of-service): Stability **assigns outputs to you**. The API path avoids the self-host $1M threshold for outputs (**unverified** interpretation) |
| **Tencent Hunyuan 3D (Tencent Cloud intl.)** ([rate card](https://www.tencentcloud.com/techpedia/148275?lang=en)) | Normal 25 credits, Geometry 15, LowPoly 30, Express 15. Prepaid packs at $0.0135–0.015/credit, i.e. **≈$0.34–0.38 per textured gen** (my arithmetic) | GLB/OBJ/FBX/STL/USDZ via the Convert add-on (+5 credits) | Not verified. Cloud ToS not fetched |

### 3. Recommendations

**(a) 24 GB RTX 3090, self-hosted default: TRELLIS.2-4B.**
- Why: MIT weights, image→PBR GLB in one pipeline, strongest open quality, good with thin and open organic surfaces. The 3090 meets the stated 24 GB minimum (Ampere, flash-attn OK), but Microsoft only verified it on A100/H100, so treat the 3090 as **unverified until a test run**.
- Action item before commercial release: confirm whether the GLB/texture bake path imports nvdiffrast (NVIDIA 1-way-commercial license). If it does, swap in a permissive rasterizer, or use only the shape output and texture elsewhere.
- Shape-only alternatives (MIT, for higher-detail sculpting): **Direct3D-S2** at 1024, or **Direct3D-V3** (newest; run with `--no-enhance` to avoid Qwen's research license).
- Hunyuan3D 2.1: use only if no tribe member, user or distribution is in the EU, UK or South Korea, and you stay under 1M MAU.

**(b) 6 GB RTX 2060 fallback: SF3D or TripoSR.**
- **SF3D** (≈6 GB, Stability Community License, fine while the tribe's annual revenue is under $1M) gives clean UV-textured GLB with material parameters.
- **TripoSR** (≈6 GB, MIT, no conditions) works if you need zero license strings.
- Expect coarse organic detail from both. Use them for blocking and placeholders, then refine in Blender.
- Hunyuan3D-2mini shape-only (low_vram_mode) may fit (**unverified**) and carries the territory caveat.
- TRELLIS.2 GGUF at 6 GB is community-claimed and **unverified**.

**(c) Hosted fallback: fal.ai TRELLIS.2 ($0.25–0.35/gen).**
- It is the same model as the self-hosted default, so results stay consistent; fal tags it commercial; output is GLB with PBR.
- Cheap backups: **Stability API SF3D ($0.10)** or **SPAR3D ($0.04)**, which have the clearest ownership terms (outputs assigned to you).
- Premium organic quality: **Tripo H3.1 via fal ($0.30–0.40 textured)** or **Hunyuan 3.1 rapid ($0.375 with PBR)**. For Hunyuan-hosted outputs, check territory and usage terms yourself first (**unverified**).
- Avoid the Meshy and Tripo **free** tiers for commercial work: outputs are vendor-owned or CC BY.

Reminder: every model above is single-object. For multi-part props (helmet + visor), consider PartCrafter or Hunyuan3D-Part (latter with the territory caveat).


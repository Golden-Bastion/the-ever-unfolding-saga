# Character asset preparation

The `Character asset pipeline` workflow runs Blender headlessly on a standard GitHub-hosted Linux runner. It does not need a desktop editor, browser-based conversion service, GPU, API key, or subscription.

## Input and output

1. Keep the untouched source GLB under `assets/source/characters/player/`.
2. Open Actions → Character asset pipeline → Run workflow.
3. Leave the source path at its default or select another repository-relative humanoid GLB.
4. Choose a target triangle count. The initial default is 40,000.
5. Download the `teus-player-character` workflow artifact.

The artifact contains:
- `player.glb`: derived GLB with corrected ground pivot, generated normals and UVs, reduced geometry, a humanoid armature, skin weights, and basic named `Idle` and `Walk` clips.
- `player.blend`: editable Blender project for later inspection/refinement.
- `report.json`: input/output triangle counts, dimensions, weight method, exported clip names, and known limitations.

The workflow never commits generated output back to `main`; it publishes a 30-day Actions artifact. The original source remains unchanged.

## Rigging method and limitations

This first version uses a deterministic humanoid skeleton template and Blender's automatic heat-based armature weights, with a nearest-bone distance fallback if automatic weights fail. It accepts a single upright, approximately A/T-pose biped in the GLB contract (+Y up, local +Z forward). Blender imports that into its native +Z-up / -Y-forward coordinate space; geometry normalization and the skeleton template use that same Blender space, and the exporter converts both back to the GLB contract. The workflow validates the exported GLB's actual +Y height and ground pivot rather than trusting Blender-space dimensions. The template derives its proportions from the mesh bounds.

This is not a general AI auto-rigger. It is not suitable for quadrupeds, monsters with tails/wings, non-humanoid anatomy, strongly asymmetric poses, or models whose limbs are fused in a way that defeats the template. The generated locomotion clips are blockout animation only. Inspect the exported model and its deformations before using it in the game. The first successful run exposed a coordinate-space mismatch in the initial template; the pipeline is being corrected to keep mesh and rig aligned through Blender's Z-up conversion. Even after the export checks pass, inspect skin deformation before approval.

A true learned auto-rigger such as UniRig is not part of this workflow: its official implementation currently requires a CUDA GPU with at least 8 GB VRAM, while the free standard GitHub-hosted runners used here are CPU-only. The Galaxy A12 is not a practical local inference target either.

## Asset provenance

The Meshy 6 Lite free-plan model is licensed CC BY 4.0. Preserve the required attribution with the source and every redistributed derivative: **Model created with Meshy – CC BY 4.0 License**. See the adjacent source-asset README.

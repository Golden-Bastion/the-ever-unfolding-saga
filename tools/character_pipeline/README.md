# Character asset preparation

The `Character asset pipeline` workflow runs Blender headlessly on a standard GitHub-hosted Linux runner. It installs the Mesa EGL/OpenGL runtime libraries required for headless Eevee rendering. It does not need a desktop editor, browser-based conversion service, dedicated GPU, API key, or subscription.

## Input and output

1. Keep the untouched source GLB under `assets/source/characters/player/`.
2. Open Actions → Character asset pipeline → Run workflow from the `main` branch. Keep `Publish runtime asset` enabled for the player source; disable it when processing a different humanoid GLB.
3. Leave the source path at its default or select another repository-relative humanoid GLB.
4. Choose a target triangle count. The initial default is 40,000.
5. Download the `teus-player-character` workflow artifact. The default `Publish runtime asset` option also opens a separate PR that places the processed GLB at the bundled runtime path; it does not write generated assets directly to `main`.

The artifact contains:
- `player.glb`: derived GLB with corrected ground pivot, generated normals and UVs, reduced geometry, a humanoid armature, skin weights, and basic named `Idle` and `Walk` clips.
- `player.blend`: editable Blender project with the preview camera, lighting, and ground stage.
- `player-preview.jpg`: an optional 640 × 640 material-lit idle-pose still. If preview rendering fails, the error is recorded in `report.json` while the validated GLB and editable project are still preserved.
- `player-walk.mp4`: an optional short 640 × 640, 24 fps H.264 preview of the generated Walk clip when the Blender build exposes FFmpeg support.
- `report.json`: input/output triangle counts, dimensions, weight method, exported clip names, preview outputs, and known limitations.

The workflow publishes a 30-day Actions artifact and, when the publish option is enabled, creates a dedicated branch and review PR for the runtime GLB. The generated PR is assigned to the active owner/milestone and runs the normal pull-request CI/license workflows; the workflow does not write generated assets directly to `main`. The original source remains unchanged.

## Rigging method and limitations

This first version uses a deterministic humanoid skeleton template and Blender's automatic heat-based armature weights, with a nearest-bone distance fallback if automatic weights fail. It accepts a single upright, approximately A/T-pose biped in the GLB contract (+Y up, local +Z forward). Blender imports that into its native +Z-up / -Y-forward coordinate space; geometry normalization and the skeleton template use that same Blender space, and the exporter converts both back to the GLB contract. The workflow validates the exported GLB's actual +Y height and ground pivot rather than trusting Blender-space dimensions. The template derives its proportions from the mesh bounds.

This is not a general AI auto-rigger. It is not suitable for quadrupeds, monsters with tails/wings, non-humanoid anatomy, strongly asymmetric poses, or models whose limbs are fused in a way that defeats the template. The generated locomotion clips are blockout animation only. The workflow renders a lit JPEG and, when FFmpeg is available, a short MP4 of the Walk clip so the artifact can be reviewed on a phone without Blender. These previews are diagnostic aids, not proof of good deformation or production approval. Inspect the exported model and its deformations before using it in the game.

A true learned auto-rigger such as UniRig is not part of this workflow: its official implementation currently requires a CUDA GPU with at least 8 GB VRAM, while the free standard GitHub-hosted runners used here are CPU-only. The Galaxy A12 is not a practical local inference target either.

## Asset provenance

The Meshy 6 Lite free-plan model is licensed CC BY 4.0. Preserve the required attribution with the source and every redistributed derivative: **Model created with Meshy – CC BY 4.0 License**. See the adjacent source-asset README.

# Developer Benchmark Lab

## Purpose

Benchmark Lab is an on-device developer tool available from Developer Tools on desktop and Android. It runs controlled workloads through Irondahl's existing production code paths without modifying campaign state or saves. It is a benchmark suite, not a continuous general-purpose profiler.

Each workload advances one sample per application frame. Warm-up samples are discarded; measured samples are summarized when a stage completes. This bounds synchronous work and gives rendering workloads time to settle before frame-pacing samples are collected.

## Workloads

- **Character atlas composition:** creates aligned 32×48 directional placeholder layers and runs the shared RGBA compositor at 192×384. This measures placeholder generation plus CPU composition, not asset loading, Bevy image upload, or the runtime LRU lookup path.
- **Procedural local-map generation:** invokes the production deterministic local-map generator at 64×48, 96×64, or 128×96 tiles. It measures map-data generation, not renderer entity creation or streaming.
- **World-graph generation:** invokes the production connected world-graph generator at 3/12, 6/24, or 12/48 region/location scales. It measures structural graph generation without campaign-content loading or bootstrap.
- **Outdoor surface chunk reconstruction:** samples the production macro-geography projection, then reconstructs 4, 16, or 36 horizontal 16×16 m heightfield chunks. Each chunk contains a 17×17 vertex grid at one-metre intervals. It measures CPU-side reconstruction and process RSS, not Bevy mesh upload or GPU work. The one-metre grid samples the existing 4 m local-surface/32 m macro-geography fields; it does not generate new one-metre terrain detail.
- **Outdoor global chunk residency:** uses the production `GlobalSurfaceSampler` and global residency path, moving the 7×7 active / 9×9 resident window through eight positions that cross and continue beyond the selected legacy local-map's eastern bound. At the largest 96×64 scale, it also reconstructs a maximum 17×17 active window placed entirely outside the map's eastern and southern bounds. It measures global heightfield reconstruction, overlap reuse, active/prefetch promotion and demotion, eviction, and process RSS. It does not measure Bevy mesh/GPU upload, GPU execution/memory, or global NPC simulation.
- **Spatial-scene rendering:** generates a disposable 64×48, 80×56, or 96×64 outdoor map, pairs it with a deterministic surface projection, then passes it to the normal spatial-scene renderer. The renderer creates one projected `Mesh2d` relief mesh for each active chunk with complete land geometry, plus terrain tiles, walls, props, passages, points of interest, actors, the player, and presentation entities. Mesh handles are reused while their chunks remain resident; prefetch-only chunks retain CPU heightfields and do not create render meshes. The workload records its existing map-preparation CPU sample, then gives the production renderer its extra warm-up frame to build active meshes before collecting application frame-pacing samples. It does not load a campaign, mutate a save, or run gameplay simulation. GPU upload/execution and GPU memory remain unmeasured.
- **Asset loading and preparation:** resolves, reads, and decodes 3, 6, or 9 real spatial PNG references through the same mod-aware asset loader used by the game. Temporary Bevy image handles are removed after each sample. This measures file resolution/read, PNG decoding, and CPU-side Bevy image creation; it does not measure GPU upload or GPU execution. Repeated samples may benefit from the operating-system file cache.

## Profiles

- **Standard:** one representative scale, three warm-ups, then 24 measured samples.
- **Stress:** the largest scale, two warm-ups, then 12 measured samples.
- **Scaling:** three increasing workload scales, each with two warm-ups and 12 measured samples.

Spatial-scene rendering adds one extra warm-up frame per stage so the production renderer can build the scene before frame-pacing measurements begin.

Seeds advance deterministically within a run. Profile dimensions and sample counts are fixed so runs can be repeated and compared. For cross-device comparisons, use the same Irondahl version, build configuration, workload, profile, display resolution, and thermal/power conditions. Record the device model and OS version separately; in-tool target metadata reports OS, CPU architecture, and debug/release build.

Leaving Benchmark Lab stops an active run. Spatial-scene fixtures and their temporary surface projection are transient and are removed after a run, stop, or screen exit. The spatial camera scale, previous exploration position, and previous surface projection are restored. The Benchmark Lab UI remains static during sampling and refreshes when the run completes, avoiding repeated screen-tree rebuilds in the measured workload.

## Measurements

For ordinary CPU workloads, the tool reports minimum, average, median, nearest-rank p95, and maximum operation time. Spatial-scene rendering reports one map-preparation CPU sample separately from frame pacing; it does not pretend that this single sample is a CPU timing distribution.

Application frame pacing reports average frame time/FPS, p95 frame time, and the FPS equivalent of the slowest sampled frame. It includes Benchmark Lab UI, the production spatial renderer, and other active application systems. It is not GPU-only timing. With 12 or 24 samples, the slowest frame is a rough low-FPS indicator, not a statistically meaningful 1% low percentile.

On Linux and Android, process resident-set size (RSS) is sampled through `/proc/self/status`. Each stage reports the first sampled baseline, the highest sampled RSS, and the final sampled RSS. This is process memory, not GPU memory; it is sampled at frame boundaries and may miss short-lived allocations that are created and released between samples. The procfs read itself contributes a small amount of work to the measured application frame. Other operating systems report process RSS as unavailable.

## Instrumentation boundaries

The current renderer does not expose GPU timestamp-query results to Benchmark Lab, so GPU execution timing is reported as unavailable. The wgpu interface does not provide a portable per-process VRAM counter, so GPU memory is also unavailable. The application does not replace or globally instrument the system allocator, so allocator traffic and allocation counts are unavailable.

Do not infer GPU memory from texture dimensions or cached RGBA payload sizes. The spatial character cache's RGBA byte count remains a cache-payload metric, not total process or GPU memory. Do not label application frame delta as GPU time, and do not substitute estimates for unavailable measurements.

## Reading results

Compare like-for-like runs rather than treating one absolute number as a device-independent budget. Repeat runs after the device reaches a stable thermal state and keep background activity consistent. Asset-loading results can differ between cold and warm operating-system file caches; note that condition when comparing runs.

The Standard and Stress profiles are diagnostic workloads, not pass/fail thresholds. Do not reduce world simulation depth, character appearance quality, or map scale solely to satisfy an arbitrary number. Establish representative desktop and Android baselines before setting platform budgets.

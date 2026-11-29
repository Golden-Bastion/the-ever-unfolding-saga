# Developer Benchmark Lab

## Purpose

Benchmark Lab is an on-device developer tool, available from Developer Tools on desktop and Android. It runs repeatable CPU workloads through the same renderer-neutral code used by TEUS. It does not modify campaign state or saves.

Each workload advances one sample per application frame. Warm-up samples are discarded; measured samples are summarized when a stage completes. This avoids running a whole batch synchronously, although an individual stress sample can still produce a visible frame hitch.

## Workloads

- **Character atlas composition:** creates aligned 32×48 directional placeholder layers using the spatial-character layer generator, then runs the shared RGBA compositor at 192×384. This measures placeholder generation plus CPU composition; it does not include asynchronous asset loading, Bevy image upload, GPU composition, or the runtime LRU lookup path.
- **Procedural local-map generation:** invokes the production deterministic local-map generator at 64×48, 96×64, or 128×96 tiles. It measures local-map data generation, not macro-geography generation, renderer entity creation, or map streaming.
- **World-graph generation:** invokes the production connected world-graph generator at 3/12, 6/24, or 12/48 region/location scales. It measures structural graph generation without campaign-content loading or bootstrap.

## Profiles

- **Standard:** one representative scale, three warm-up samples, then 24 measured samples.
- **Stress:** the largest scale, two warm-up samples, then 12 measured samples.
- **Scaling:** three increasing workload scales, each with two warm-up samples and 12 measured samples.

Seeds advance deterministically within a run. Profile dimensions and sample counts are fixed so runs can be repeated and compared. For cross-device comparisons, use the same TEUS version, build configuration, workload, profile, display resolution, and thermal/power conditions. Record the device model and OS version separately; in-tool target metadata reports OS, CPU architecture, and debug/release build only.

## Measurements

For each workload stage, the tool reports minimum, average, median, nearest-rank p95, and maximum CPU time per operation. It also samples Bevy's application frame delta while the benchmark is active and reports average frame time/FPS, p95 frame time, and the FPS equivalent of the slowest sampled frame. With only 12 or 24 measured frames, this is a rough low-FPS indicator, not a statistically meaningful 1% low percentile.

CPU operation timing is the primary workload result. Frame pacing includes the benchmark screen, its progress updates, and other application systems running at the same time; it is not an isolated renderer measurement. The slowest sampled frame is reported as a low-FPS indicator only; it is not a 1% low percentile.

The tool does **not** measure GPU execution time, GPU memory, total process memory, allocator traffic, asset loading, or full spatial-scene rendering. Those require dedicated platform instrumentation. Cached character-atlas RGBA byte counts from the spatial renderer remain a separate cache metric and must not be presented as total memory usage.

## Reading results

Compare like-for-like runs rather than treating one absolute number as a device-independent budget. A larger workload should take longer, but the scaling profile helps reveal whether growth is approximately proportional or whether a workload exhibits a sharp increase. Repeat runs after the device has reached a stable thermal state and keep background activity consistent.

The Standard and Stress profiles are diagnostic workloads, not performance pass/fail thresholds. Do not reduce world simulation depth, character appearance quality, or map scale solely to satisfy an arbitrary number. Establish representative desktop and Android baselines before setting platform budgets.

//! Renderer-neutral benchmark plans and measurement aggregation.
//!
//! The Bevy developer-tools adapter executes real Irondahl workloads. This module
//! owns the repeatable profile shape and statistical summaries only.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BenchmarkWorkload {
    #[default]
    CharacterComposition,
    LocalMapGeneration,
    WorldGraphGeneration,
    SurfaceChunkReconstruction,
    SurfaceChunkResidency,
    SpatialSceneRendering,
    AssetPreparation,
}

impl BenchmarkWorkload {
    pub(crate) const ALL: [Self; 7] = [
        Self::CharacterComposition,
        Self::LocalMapGeneration,
        Self::WorldGraphGeneration,
        Self::SurfaceChunkReconstruction,
        Self::SurfaceChunkResidency,
        Self::SpatialSceneRendering,
        Self::AssetPreparation,
    ];

    pub(crate) fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|candidate| *candidate == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::CharacterComposition => "Character atlas composition",
            Self::LocalMapGeneration => "Procedural local-map generation",
            Self::WorldGraphGeneration => "World-graph generation",
            Self::SurfaceChunkReconstruction => "Outdoor surface chunk reconstruction",
            Self::SurfaceChunkResidency => "Outdoor chunk and authored-area residency",
            Self::SpatialSceneRendering => "Spatial-scene rendering",
            Self::AssetPreparation => "Asset loading and preparation",
        }
    }

    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::CharacterComposition => {
                "Builds aligned 32x48 directional placeholder layers and runs the shared RGBA compositor."
            }
            Self::LocalMapGeneration => {
                "Runs the real deterministic local-map generator without loading a campaign save."
            }
            Self::WorldGraphGeneration => {
                "Runs the real deterministic connected world-graph generator without content loading."
            }
            Self::SurfaceChunkReconstruction => {
                "Reconstructs deterministic one-metre heightfields from the production macro-geography projection at increasing chunk counts."
            }
            Self::SurfaceChunkResidency => {
                "Reconstructs chunks through the production global surface sampler and moves the bounded window beyond legacy map edges. It also selects authored areas from 64, 256, and 1,024 candidates, keeps the generated map and local-surface projection for each active area in a bounded resident set, and samples process RSS while those allocations are live."
            }
            Self::SpatialSceneRendering => {
                "Builds a texture-backed spatial scene from a production-generated map and measures rendered frame pacing."
            }
            Self::AssetPreparation => {
                "Reads and decodes real mod-resolvable spatial PNG assets into Bevy image assets; GPU upload is outside this CPU workload."
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BenchmarkProfile {
    #[default]
    Standard,
    Stress,
    Scaling,
}

impl BenchmarkProfile {
    pub(crate) const ALL: [Self; 3] = [Self::Standard, Self::Stress, Self::Scaling];

    pub(crate) fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|candidate| *candidate == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Stress => "Stress",
            Self::Scaling => "Scaling",
        }
    }

    pub(crate) fn stage_plans(self) -> Vec<BenchmarkStagePlan> {
        match self {
            Self::Standard => vec![BenchmarkStagePlan {
                scale: 1,
                warmup_samples: 3,
                measured_samples: 24,
            }],
            Self::Stress => vec![BenchmarkStagePlan {
                scale: 3,
                warmup_samples: 2,
                measured_samples: 12,
            }],
            Self::Scaling => [1, 2, 3]
                .into_iter()
                .map(|scale| BenchmarkStagePlan {
                    scale,
                    warmup_samples: 2,
                    measured_samples: 12,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BenchmarkStagePlan {
    pub(crate) scale: u8,
    pub(crate) warmup_samples: usize,
    pub(crate) measured_samples: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BenchmarkMetrics {
    pub(crate) samples: usize,
    pub(crate) minimum_ns: u64,
    pub(crate) average_ns: u64,
    pub(crate) median_ns: u64,
    pub(crate) p95_ns: u64,
    pub(crate) maximum_ns: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BenchmarkMemoryMetrics {
    pub(crate) baseline_bytes: u64,
    pub(crate) peak_bytes: u64,
    pub(crate) final_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BenchmarkStageResult {
    pub(crate) scale: u8,
    pub(crate) cpu: BenchmarkMetrics,
    pub(crate) frame: Option<BenchmarkMetrics>,
    pub(crate) memory: Option<BenchmarkMemoryMetrics>,
}

/// Summarize a bounded set of nanosecond samples using nearest-rank p95.
pub(crate) fn summarize_samples(samples: &[u64]) -> Option<BenchmarkMetrics> {
    if samples.is_empty() {
        return None;
    }

    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let total = sorted.iter().fold(0_u128, |sum, sample| {
        sum.saturating_add(u128::from(*sample))
    });
    let middle = sorted.len() / 2;
    let median_ns = if sorted.len().is_multiple_of(2) {
        let lower = u128::from(sorted[middle - 1]);
        let upper = u128::from(sorted[middle]);
        ((lower + upper) / 2).min(u128::from(u64::MAX)) as u64
    } else {
        sorted[middle]
    };
    let p95_index = (sorted.len() * 95).div_ceil(100).saturating_sub(1);

    Some(BenchmarkMetrics {
        samples: sorted.len(),
        minimum_ns: sorted[0],
        average_ns: (total / sorted.len() as u128).min(u128::from(u64::MAX)) as u64,
        median_ns,
        p95_ns: sorted[p95_index],
        maximum_ns: *sorted.last().expect("non-empty samples were checked above"),
    })
}

#[cfg(test)]
#[path = "../tests/unit/benchmark.rs"]
mod tests;

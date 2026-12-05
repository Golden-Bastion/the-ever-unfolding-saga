use super::*;

#[test]
fn profiles_define_bounded_repeatable_sample_plans() {
    let standard = BenchmarkProfile::Standard.stage_plans();
    assert_eq!(standard.len(), 1);
    assert_eq!(standard[0].scale, 1);
    assert_eq!(standard[0].warmup_samples, 3);
    assert_eq!(standard[0].measured_samples, 24);

    let stress = BenchmarkProfile::Stress.stage_plans();
    assert_eq!(stress.len(), 1);
    assert_eq!(stress[0].scale, 3);
    assert_eq!(stress[0].warmup_samples, 2);
    assert_eq!(stress[0].measured_samples, 12);

    let scaling = BenchmarkProfile::Scaling.stage_plans();
    assert_eq!(
        scaling.iter().map(|stage| stage.scale).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert!(scaling
        .iter()
        .all(|stage| stage.warmup_samples == 2 && stage.measured_samples == 12));
}

#[test]
fn workload_and_profile_selection_cycles_in_a_stable_order() {
    assert_eq!(
        BenchmarkWorkload::CharacterComposition.next(),
        BenchmarkWorkload::LocalMapGeneration
    );
    assert_eq!(
        BenchmarkWorkload::LocalMapGeneration.next(),
        BenchmarkWorkload::WorldGraphGeneration
    );
    assert_eq!(
        BenchmarkWorkload::WorldGraphGeneration.next(),
        BenchmarkWorkload::SurfaceChunkReconstruction
    );
    assert_eq!(
        BenchmarkWorkload::SurfaceChunkReconstruction.next(),
        BenchmarkWorkload::SurfaceChunkResidency
    );
    assert_eq!(
        BenchmarkWorkload::SurfaceChunkResidency.next(),
        BenchmarkWorkload::SpatialSceneRendering
    );
    assert_eq!(
        BenchmarkWorkload::SpatialSceneRendering.next(),
        BenchmarkWorkload::AssetPreparation
    );
    assert_eq!(
        BenchmarkWorkload::AssetPreparation.next(),
        BenchmarkWorkload::CharacterComposition
    );
    assert_eq!(BenchmarkWorkload::ALL.len(), 7);
    assert_eq!(BenchmarkProfile::Standard.next(), BenchmarkProfile::Stress);
    assert_eq!(BenchmarkProfile::Stress.next(), BenchmarkProfile::Scaling);
    assert_eq!(BenchmarkProfile::Scaling.next(), BenchmarkProfile::Standard);
}

#[test]
fn summary_reports_average_median_and_nearest_rank_p95() {
    let metrics = summarize_samples(&[100, 20, 90, 40, 80, 60, 30, 70, 50, 10]).unwrap();

    assert_eq!(metrics.samples, 10);
    assert_eq!(metrics.minimum_ns, 10);
    assert_eq!(metrics.average_ns, 55);
    assert_eq!(metrics.median_ns, 55);
    assert_eq!(metrics.p95_ns, 100);
    assert_eq!(metrics.maximum_ns, 100);
}

#[test]
fn summary_handles_single_and_empty_sample_sets() {
    let single = summarize_samples(&[42]).unwrap();
    assert_eq!(single.samples, 1);
    assert_eq!(single.minimum_ns, 42);
    assert_eq!(single.average_ns, 42);
    assert_eq!(single.median_ns, 42);
    assert_eq!(single.p95_ns, 42);
    assert_eq!(single.maximum_ns, 42);
    assert_eq!(summarize_samples(&[]), None);
}

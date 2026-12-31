use criterion::{black_box, criterion_group, criterion_main, BatchSize, BenchmarkId, Criterion};
use image::{DynamicImage, RgbaImage};
use std::alloc::System;
use std::sync::atomic::{AtomicUsize, Ordering};
use stegoeggo::stego::lsb::{self, LsbConfig};
use stegoeggo::{
    process_image_bytes, process_request_bytes, verify_image_bytes, AuthenticationMode,
    HiddenMarkerMode, ImageOutputFormat, ProtectionChannels, ProtectionContext, ProtectionLevel,
    ProtectionPipeline, ProtectionRequest, RightsNotice, RightsPolicy, VerificationStatus,
};

static ALLOCATION_COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOCATED_BYTES: AtomicUsize = AtomicUsize::new(0);
static LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);
static PEAK_BYTES: AtomicUsize = AtomicUsize::new(0);

struct AllocationTracker;

#[global_allocator]
static ALLOCATOR: AllocationTracker = AllocationTracker;

unsafe impl std::alloc::GlobalAlloc for AllocationTracker {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        let ptr = System.alloc(layout);
        if !ptr.is_null() {
            ALLOCATION_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOCATED_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
            let live = LIVE_BYTES.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            let mut peak = PEAK_BYTES.load(Ordering::Relaxed);
            while live > peak {
                match PEAK_BYTES.compare_exchange_weak(
                    peak,
                    live,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => break,
                    Err(observed) => peak = observed,
                }
            }
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        System.dealloc(ptr, layout);
        LIVE_BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
    }
}

fn reset_counters() {
    ALLOCATION_COUNT.store(0, Ordering::Relaxed);
    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
}

fn begin_peak_measurement() -> usize {
    let baseline = LIVE_BYTES.load(Ordering::Relaxed);
    PEAK_BYTES.store(baseline, Ordering::Relaxed);
    baseline
}

fn peak_delta(baseline: usize) -> usize {
    PEAK_BYTES.load(Ordering::Relaxed).saturating_sub(baseline)
}

fn get_allocation_count() -> usize {
    ALLOCATION_COUNT.load(Ordering::Relaxed)
}

fn get_allocated_bytes() -> usize {
    ALLOCATED_BYTES.load(Ordering::Relaxed)
}

fn create_test_image(width: u32, height: u32) -> DynamicImage {
    DynamicImage::new_rgb8(width, height)
}

fn create_textured_image(width: u32, height: u32) -> DynamicImage {
    let mut img = image::RgbImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let r = ((x * 7 + y * 13) % 256) as u8;
            let g = ((x * 11 + y * 3) % 256) as u8;
            let b = ((x * 5 + y * 17) % 256) as u8;
            img.put_pixel(x, y, image::Rgb([r, g, b]));
        }
    }
    DynamicImage::ImageRgb8(img)
}

fn benchmark_pipeline_sizes(c: &mut Criterion) {
    let pipeline = ProtectionPipeline::new();
    let ctx = ProtectionContext::default();

    // 8K (7680×4320) is excluded: a 32-bit RGBA frame is ~132 MB, so
    // per-iteration allocation noise would dominate the signal.
    let sizes = [
        (256, "256"),
        (512, "512"),
        (1024, "1024"),
        (2560, "2k"),
        (3840, "4k"),
    ];

    let mut group = c.benchmark_group("pipeline_image_sizes");
    group.sample_size(10);

    for (size, label) in sizes.iter() {
        let img = create_test_image(*size, *size);

        for level in [ProtectionLevel::Light, ProtectionLevel::Standard] {
            let id = format!("{}_{:?}", label, level);
            group.bench_with_input(BenchmarkId::new("image_size", id), &level, |b, &level| {
                b.iter(|| pipeline.process(black_box(&img), level, black_box(&ctx)));
            });
        }
    }

    group.finish();
}

fn benchmark_protection_levels(c: &mut Criterion) {
    let pipeline = ProtectionPipeline::new();
    let ctx = ProtectionContext::default();

    let img_512 = create_test_image(512, 512);

    let mut group = c.benchmark_group("protection_levels_512");

    for level in [
        ProtectionLevel::Disabled,
        ProtectionLevel::Light,
        ProtectionLevel::Standard,
    ] {
        group.bench_with_input(
            BenchmarkId::new("level", level.as_str()),
            &level,
            |b, &level| {
                b.iter(|| pipeline.process(black_box(&img_512), level, black_box(&ctx)));
            },
        );
    }

    group.finish();
}

fn benchmark_bytes_processing(c: &mut Criterion) {
    let img = create_test_image(512, 512);
    let mut png_bytes = Vec::new();
    {
        use image::ImageEncoder;
        let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
        encoder
            .write_image(&img.to_rgb8(), 512, 512, image::ExtendedColorType::Rgb8)
            .unwrap();
    }

    let ctx = ProtectionContext::default();

    let mut group = c.benchmark_group("process_bytes");

    for level in [ProtectionLevel::Light, ProtectionLevel::Standard] {
        group.bench_with_input(
            BenchmarkId::new("png_512", level.as_str()),
            &level,
            |b, &level| {
                b.iter(|| process_image_bytes(black_box(&png_bytes), level, black_box(&ctx)));
            },
        );
    }

    group.finish();
}

fn benchmark_large_image_bytes(c: &mut Criterion) {
    let ctx = ProtectionContext::default();
    let mut group = c.benchmark_group("large_image_bytes");
    group.sample_size(10);

    for &(size, label) in &[(2560u32, "2k"), (3840u32, "4k")] {
        let img = create_test_image(size, size);
        let mut png_bytes = Vec::new();
        {
            use image::ImageEncoder;
            let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
            encoder
                .write_image(&img.to_rgb8(), size, size, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        for level in [ProtectionLevel::Light, ProtectionLevel::Standard] {
            let id = format!("png_{}_{}", label, level.as_str());
            group.bench_with_input(BenchmarkId::new("large", id), &level, |b, &level| {
                b.iter(|| process_image_bytes(black_box(&png_bytes), level, black_box(&ctx)));
            });
        }
    }

    group.finish();
}

fn benchmark_format_preservation(c: &mut Criterion) {
    let img = create_test_image(256, 256);

    let mut png_bytes = Vec::new();
    let mut jpeg_bytes = Vec::new();
    {
        use image::ImageEncoder;

        let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
        encoder
            .write_image(&img.to_rgb8(), 256, 256, image::ExtendedColorType::Rgb8)
            .unwrap();

        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_bytes, 85);
        encoder
            .write_image(&img.to_rgb8(), 256, 256, image::ExtendedColorType::Rgb8)
            .unwrap();
    }

    let ctx_png = ProtectionContext::default();
    let ctx_jpeg = ProtectionContext::new(0.5, 42).with_format(ImageOutputFormat::Jpeg);

    let mut group = c.benchmark_group("format_preservation");

    group.bench_function("png_in_png_out", |b| {
        b.iter(|| {
            process_image_bytes(
                black_box(&png_bytes),
                ProtectionLevel::Light,
                black_box(&ctx_png),
            )
        });
    });

    group.bench_function("jpeg_in_jpeg_out", |b| {
        b.iter(|| {
            process_image_bytes(
                black_box(&jpeg_bytes),
                ProtectionLevel::Light,
                black_box(&ctx_jpeg),
            )
        });
    });

    group.finish();
}

fn benchmark_allocations(c: &mut Criterion) {
    let pipeline = ProtectionPipeline::new();
    let ctx = ProtectionContext::default();
    let img_512 = create_test_image(512, 512);

    let mut group = c.benchmark_group("allocations_512x512");

    {
        let level = ProtectionLevel::Standard;
        reset_counters();
        let _ = pipeline.process(&img_512, level, &ctx);
        let count = get_allocation_count();
        let bytes = get_allocated_bytes();

        group.bench_function(level.as_str(), |b| {
            b.iter(|| {
                reset_counters();
                let _ = pipeline.process(black_box(&img_512), level, black_box(&ctx));
                get_allocation_count()
            });
        });

        eprintln!("{:?}: {} allocations, {} bytes", level, count, bytes);
    }

    group.finish();
}

fn benchmark_memory_usage(c: &mut Criterion) {
    let pipeline = ProtectionPipeline::new();
    let ctx = ProtectionContext::default();
    let img_512 = create_test_image(512, 512);

    let mut group = c.benchmark_group("memory_peak_512x512");

    for level in [
        ProtectionLevel::Disabled,
        ProtectionLevel::Light,
        ProtectionLevel::Standard,
    ] {
        reset_counters();
        let baseline = begin_peak_measurement();
        let _ = pipeline.process(&img_512, level, &ctx);
        let peak = peak_delta(baseline);
        eprintln!("{:?}: peak {} live bytes", level, peak);

        group.bench_function(level.as_str(), |b| {
            b.iter(|| {
                reset_counters();
                let baseline = begin_peak_measurement();
                let _ = pipeline.process(black_box(&img_512), level, black_box(&ctx));
                peak_delta(baseline)
            });
        });
    }

    group.finish();
}

fn benchmark_jpeg_fast_path(c: &mut Criterion) {
    let img = create_test_image(512, 512);

    let mut jpeg_bytes = Vec::new();
    {
        use image::ImageEncoder;
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_bytes, 85);
        encoder
            .write_image(&img.to_rgb8(), 512, 512, image::ExtendedColorType::Rgb8)
            .unwrap();
    }

    let ctx = ProtectionContext::new(0.5, 42).with_format(ImageOutputFormat::Jpeg);

    let mut group = c.benchmark_group("jpeg_fast_path_512x512");

    {
        let level = ProtectionLevel::Standard;
        group.bench_with_input(
            BenchmarkId::new("jpeg_in_out", level.as_str()),
            &level,
            |b, &level| {
                b.iter(|| process_image_bytes(black_box(&jpeg_bytes), level, black_box(&ctx)));
            },
        );
    }

    group.finish();
}

fn benchmark_tiled_embed(c: &mut Criterion) {
    let mut group = c.benchmark_group("tiled_embed");
    group.sample_size(10);

    for size in [256u32, 1024] {
        let img = create_textured_image(size, size);
        let jpeg_bytes = {
            let mut buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut buf, image::ImageFormat::Jpeg).unwrap();
            buf.into_inner()
        };

        let ctx = ProtectionContext::new(0.5, 42)
            .with_tile_size(64)
            .with_format(ImageOutputFormat::Jpeg);

        group.bench_with_input(
            BenchmarkId::new("jpeg_tiled", size),
            &(&jpeg_bytes, &ctx),
            |b, &(bytes, ctx)| {
                b.iter(|| {
                    process_image_bytes(black_box(bytes), ProtectionLevel::Standard, black_box(ctx))
                });
            },
        );
    }

    group.finish();
}

fn benchmark_tiled_extract(c: &mut Criterion) {
    let mut group = c.benchmark_group("tiled_extract");
    group.sample_size(10);

    for size in [256u32, 1024] {
        let img = create_textured_image(size, size);
        let ctx = ProtectionContext::new(0.5, 42)
            .with_tile_size(64)
            .with_format(ImageOutputFormat::Jpeg);

        let protected = process_image_bytes(
            &{
                let mut buf = std::io::Cursor::new(Vec::new());
                img.write_to(&mut buf, image::ImageFormat::Jpeg).unwrap();
                buf.into_inner()
            },
            ProtectionLevel::Standard,
            &ctx,
        )
        .unwrap();
        assert_eq!(
            verify_image_bytes(&protected, &[]),
            VerificationStatus::Verified
        );

        group.bench_with_input(
            BenchmarkId::new("jpeg_tiled", size),
            &protected,
            |b, bytes| {
                b.iter(|| stegoeggo::verify_image_bytes(black_box(bytes), &[]));
            },
        );
    }

    group.finish();
}

fn benchmark_lsb_in_place(c: &mut Criterion) {
    let mut group = c.benchmark_group("lsb_clone_vs_in_place");
    group.sample_size(10);
    let payload = vec![0xA5; 256];
    let config = LsbConfig::new(42).with_redundancy(2);

    for &(size, label) in &[(1024u32, "1024"), (4096u32, "4096")] {
        let source = RgbaImage::from_pixel(size, size, image::Rgba([127, 128, 129, 37]));
        group.bench_with_input(BenchmarkId::new("clone", label), &source, |b, source| {
            b.iter(|| lsb::embed(black_box(source), black_box(&payload), &config))
        });

        group.bench_function(BenchmarkId::new("in_place", label), |b| {
            b.iter_batched(
                || source.clone(),
                |mut image| {
                    black_box(lsb::embed_in_place(
                        black_box(&mut image),
                        black_box(&payload),
                        &config,
                    ))
                },
                BatchSize::LargeInput,
            )
        });
    }

    group.finish();
}

fn benchmark_metadata_only(c: &mut Criterion) {
    let mut group = c.benchmark_group("metadata_only_request");
    group.sample_size(50);

    let notice = RightsNotice::new()
        .with_copyright_holder("Benchmark Author")
        .with_usage_terms("All rights reserved");

    for &(size, label) in &[(256u32, "256"), (1024u32, "1024"), (3840u32, "4k")] {
        let img = create_test_image(size, size);

        let mut png_bytes = Vec::new();
        {
            use image::ImageEncoder;
            let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
            encoder
                .write_image(&img.to_rgb8(), size, size, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let mut jpeg_bytes = Vec::new();
        {
            use image::ImageEncoder;
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_bytes, 85);
            encoder
                .write_image(&img.to_rgb8(), size, size, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let png_request =
            ProtectionRequest::metadata_only(notice.clone(), RightsPolicy::ProhibitedAiMlTraining);
        group.bench_with_input(
            BenchmarkId::new("png", label),
            &(&png_bytes, &png_request),
            |b, &(bytes, req)| {
                b.iter(|| process_request_bytes(black_box(bytes), black_box(req)));
            },
        );

        let jpeg_request =
            ProtectionRequest::metadata_only(notice.clone(), RightsPolicy::ProhibitedAiMlTraining);
        group.bench_with_input(
            BenchmarkId::new("jpeg", label),
            &(&jpeg_bytes, &jpeg_request),
            |b, &(bytes, req)| {
                b.iter(|| process_request_bytes(black_box(bytes), black_box(req)));
            },
        );
    }

    group.finish();
}

fn benchmark_request_vs_legacy(c: &mut Criterion) {
    let mut group = c.benchmark_group("request_vs_legacy_512");

    let img = create_test_image(512, 512);
    let mut png_bytes = Vec::new();
    {
        use image::ImageEncoder;
        let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
        encoder
            .write_image(&img.to_rgb8(), 512, 512, image::ExtendedColorType::Rgb8)
            .unwrap();
    }

    let ctx = ProtectionContext::new(0.5, 42);
    let notice = RightsNotice::new()
        .with_copyright_holder("Benchmark Author")
        .with_usage_terms("All rights reserved");

    group.bench_function("legacy_standard", |b| {
        b.iter(|| {
            process_image_bytes(
                black_box(&png_bytes),
                ProtectionLevel::Standard,
                black_box(&ctx),
            )
        });
    });

    let request =
        ProtectionRequest::with_hidden_marker(notice.clone(), RightsPolicy::ProhibitedAiMlTraining)
            .with_seed(42)
            .with_intensity(0.5);
    group.bench_function("request_hidden_marker", |b| {
        b.iter(|| process_request_bytes(black_box(&png_bytes), black_box(&request)));
    });

    let meta_request =
        ProtectionRequest::metadata_only(notice, RightsPolicy::ProhibitedAiMlTraining);
    group.bench_function("request_metadata_only", |b| {
        b.iter(|| process_request_bytes(black_box(&png_bytes), black_box(&meta_request)));
    });

    group.finish();
}

fn benchmark_jpeg_standard_verify(c: &mut Criterion) {
    let mut group = c.benchmark_group("jpeg_standard_verify");
    group.sample_size(10);

    for size in [256u32, 1024] {
        let img = create_textured_image(size, size);
        let ctx = ProtectionContext::new(0.5, 42).with_format(ImageOutputFormat::Jpeg);

        let jpeg_bytes = {
            let mut buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut buf, image::ImageFormat::Jpeg).unwrap();
            buf.into_inner()
        };

        let protected = process_image_bytes(&jpeg_bytes, ProtectionLevel::Standard, &ctx).unwrap();
        assert_eq!(
            verify_image_bytes(&protected, &[]),
            VerificationStatus::Verified
        );

        group.bench_with_input(BenchmarkId::new("verify", size), &protected, |b, bytes| {
            b.iter(|| verify_image_bytes(black_box(bytes), black_box(&[])));
        });
    }

    group.finish();
}

fn benchmark_tiled_lsb_request(c: &mut Criterion) {
    let mut group = c.benchmark_group("tiled_lsb_request");
    group.sample_size(10);

    let notice = RightsNotice::new().with_copyright_holder("Benchmark Author");
    let channels = ProtectionChannels {
        rights_metadata: true,
        hidden_marker: HiddenMarkerMode::Tiled { tile_size: 64 },
        authentication: AuthenticationMode::None,
    };

    for size in [256u32, 1024] {
        let img = create_textured_image(size, size);
        let mut png_bytes = Vec::new();
        {
            use image::ImageEncoder;
            let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
            encoder
                .write_image(&img.to_rgb8(), size, size, image::ExtendedColorType::Rgb8)
                .unwrap();
        }

        let request = ProtectionRequest::new(
            notice.clone(),
            RightsPolicy::ProhibitedAiMlTraining,
            channels.clone(),
        )
        .with_seed(42)
        .with_intensity(0.5);

        group.bench_with_input(
            BenchmarkId::new("png_tiled", size),
            &(&png_bytes, &request),
            |b, &(bytes, req)| {
                b.iter(|| process_request_bytes(black_box(bytes), black_box(req)));
            },
        );
    }

    group.finish();
}

criterion_group!(
    benches,
    benchmark_pipeline_sizes,
    benchmark_protection_levels,
    benchmark_bytes_processing,
    benchmark_large_image_bytes,
    benchmark_format_preservation,
    benchmark_allocations,
    benchmark_memory_usage,
    benchmark_jpeg_fast_path,
    benchmark_tiled_embed,
    benchmark_tiled_extract,
    benchmark_lsb_in_place,
    benchmark_metadata_only,
    benchmark_request_vs_legacy,
    benchmark_jpeg_standard_verify,
    benchmark_tiled_lsb_request,
);
criterion_main!(benches);

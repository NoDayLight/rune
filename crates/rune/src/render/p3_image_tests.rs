use crate::render::{Gpu, KIND_IMAGE, Offscreen, Renderer, instance::shader_consts as sc};
use crate::runtime::{Cx, Env, Runtime};
use crate::{El, Pixels, el};
use image::ImageEncoder;

/// Minimal valid ICC v4 Display P3 matrix-shaper profile (D50-adapted P3 primaries + sRGB
/// parametric TRC), self-contained so this test runs identically on Linux, Windows, and macOS.
fn minimal_display_p3_icc() -> Vec<u8> {
    let wtpt: [u8; 20] = *b"XYZ \0\0\0\0\x00\x00\xf6\xd5\x00\x01\x00\x00\x00\x00\xd3\x2c";
    let rxyz: [u8; 20] = *b"XYZ \0\0\0\0\x00\x00\x83\xdf\x00\x00\x3d\xbf\xff\xff\xff\xbb";
    let gxyz: [u8; 20] = *b"XYZ \0\0\0\0\x00\x00\x4a\xbf\x00\x00\xb1\x37\x00\x00\x0a\xb9";
    let bxyz: [u8; 20] = *b"XYZ \0\0\0\0\x00\x00\x28\x38\x00\x00\x11\x0b\x00\x00\xc8\xb9";
    let trc: [u8; 32] = *b"para\0\0\0\0\x00\x03\x00\x00\x00\x02\x66\x66\x00\x00\xf2\xa7\x00\x00\x0d\x59\x00\x00\x13\xd0\x00\x00\x0a\x5b";

    const TAG_COUNT: u32 = 7;
    let data_start = 128 + 4 + TAG_COUNT * 12;
    let off_wtpt = data_start;
    let off_rxyz = off_wtpt + 20;
    let off_gxyz = off_rxyz + 20;
    let off_bxyz = off_gxyz + 20;
    let off_trc = off_bxyz + 20;
    let total_size = off_trc + 32;

    let mut buf = vec![0u8; total_size as usize];
    buf[0..4].copy_from_slice(&total_size.to_be_bytes());
    buf[8..12].copy_from_slice(&[4, 0x30, 0, 0]);
    buf[12..16].copy_from_slice(b"mntr");
    buf[16..20].copy_from_slice(b"RGB ");
    buf[20..24].copy_from_slice(b"XYZ ");
    buf[36..40].copy_from_slice(b"acsp");
    buf[68..80].copy_from_slice(&wtpt[8..20]);
    buf[128..132].copy_from_slice(&TAG_COUNT.to_be_bytes());

    let tags: [([u8; 4], u32, u32); 7] = [
        (*b"wtpt", off_wtpt, 20),
        (*b"rXYZ", off_rxyz, 20),
        (*b"gXYZ", off_gxyz, 20),
        (*b"bXYZ", off_bxyz, 20),
        (*b"rTRC", off_trc, 32),
        (*b"gTRC", off_trc, 32),
        (*b"bTRC", off_trc, 32),
    ];
    for (idx, (sig, off, sz)) in tags.into_iter().enumerate() {
        let base = 132 + idx * 12;
        buf[base..base + 4].copy_from_slice(&sig);
        buf[base + 4..base + 8].copy_from_slice(&off.to_be_bytes());
        buf[base + 8..base + 12].copy_from_slice(&sz.to_be_bytes());
    }
    buf[off_wtpt as usize..off_rxyz as usize].copy_from_slice(&wtpt);
    buf[off_rxyz as usize..off_gxyz as usize].copy_from_slice(&rxyz);
    buf[off_gxyz as usize..off_bxyz as usize].copy_from_slice(&gxyz);
    buf[off_bxyz as usize..off_trc as usize].copy_from_slice(&bxyz);
    buf[off_trc as usize..total_size as usize].copy_from_slice(&trc);
    buf
}

#[test]
fn display_p3_image_pipeline_wide_color_sdr_and_cpu_boot() {
    let p3_rgba = [255u8, 0, 0, 255, 200, 120, 60, 255];
    let mut png = Vec::new();
    let mut enc = image::codecs::png::PngEncoder::new(&mut png);
    enc.set_icc_profile(minimal_display_p3_icc()).unwrap();
    enc.write_image(&p3_rgba, 2, 1, image::ExtendedColorType::Rgba8).unwrap();

    let cache = crate::ImageCache::new(std::sync::Arc::new(|| {}));
    let img = cache.load(png);
    img.wait().expect("decodes Display P3 PNG");
    assert_eq!(img.gamut(), crate::ColorGamut::DisplayP3);

    fn view(p: &Pixels, _: &mut Cx<Pixels>) -> El {
        el().size(32.0, 16.0).pixels(p).image_filter(crate::ImageFilter::Nearest)
    }

    let mut rt_wide = Runtime::new(img.pixels().clone(), view, (32.0, 16.0), Env::new(true, 1.0));
    rt_wide.set_srgb_blend(false);
    rt_wide.frame(0.0);
    let inst = rt_wide.instances.iter().find(|i| i.params[1] == KIND_IMAGE).expect("image instance");
    assert_eq!(
        inst.params[2] as u32,
        sc::IMAGE_FLAG_PREMULTIPLIED | sc::IMAGE_FLAG_NEAREST | sc::IMAGE_FLAG_DISPLAY_P3,
    );

    let Some(gpu) = Gpu::test_headless() else { return };

    // Wide-color RGBA16Float linear surface preserves unclamped extended linear sRGB matching Color::p3.
    let mut renderer = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba16Float);
    let target = Offscreen::with_format(&gpu.device, 32, 16, wgpu::TextureFormat::Rgba16Float);
    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt_wide);
    let bytes = target.read(&gpu.device);
    let sample_f16 = |x: usize, y: usize| -> [f32; 4] {
        let at = (y * 32 + x) * 8;
        [
            half::f16::from_le_bytes([bytes[at], bytes[at + 1]]).to_f32(),
            half::f16::from_le_bytes([bytes[at + 2], bytes[at + 3]]).to_f32(),
            half::f16::from_le_bytes([bytes[at + 4], bytes[at + 5]]).to_f32(),
            half::f16::from_le_bytes([bytes[at + 6], bytes[at + 7]]).to_f32(),
        ]
    };
    let p3_red = crate::Color::p3(1.0, 0.0, 0.0);
    let px0 = sample_f16(8, 8);
    assert!((px0[0] - p3_red.r).abs() < 0.006, "wide P3 red r unclamped: {px0:?} vs {p3_red:?}");
    assert!((px0[1] - p3_red.g).abs() < 0.006, "wide P3 red g negative preserved: {px0:?} vs {p3_red:?}");
    assert!((px0[2] - p3_red.b).abs() < 0.006, "wide P3 red b negative preserved: {px0:?} vs {p3_red:?}");

    // SDR sRGB-blend surface converts linear P3 -> sRGB and clamps before srgb_encode.
    let mut rt_sdr = Runtime::new(img.pixels().clone(), view, (32.0, 16.0), Env::new(true, 1.0));
    rt_sdr.set_srgb_blend(true);
    rt_sdr.frame(0.0);
    let mut r_sdr = Renderer::new(&gpu.device, wgpu::TextureFormat::Bgra8Unorm);
    r_sdr.set_srgb_blend(true);
    let t_sdr = Offscreen::with_format(&gpu.device, 32, 16, wgpu::TextureFormat::Bgra8Unorm);
    r_sdr.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &t_sdr, &mut rt_sdr);
    let out = t_sdr.read(&gpu.device);
    let bgra = |x: usize, y: usize| -> [u8; 3] {
        let p = &out[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4];
        [p[2], p[1], p[0]]
    };
    assert_eq!(bgra(8, 8), [255, 0, 0], "SDR P3 red clamps cleanly to sRGB red");
    let sdr1 = bgra(24, 8);
    assert!(
        sdr1[0].abs_diff(213) <= 1 && sdr1[1].abs_diff(115) <= 1 && sdr1[2].abs_diff(43) <= 1,
        "SDR P3 warm orange converts to sRGB [213, 115, 43], got {sdr1:?}",
    );

    // cpu_boot::paint matches the GPU SDR sRGB-blend output pixel-for-pixel.
    let scene = crate::render::cpu_boot::Scene::new(
        &rt_sdr.instances,
        &rt_sdr.text.atlas,
        &rt_sdr.images,
        (32, 16),
        [0.0, 0.0, 0.0, 1.0],
    )
    .srgb_blend(true);
    let mut cpu_px = vec![0u8; 32 * 16 * 4];
    crate::render::cpu_boot::paint(&scene, &mut crate::render::cpu_boot::Target::new(&mut cpu_px, 32, 16), 1)
        .expect("cpu_boot paints P3 image");
    let cpu1 = {
        let p = &cpu_px[(8 * 32 + 24) * 4..(8 * 32 + 24) * 4 + 4];
        [p[2], p[1], p[0]]
    };
    assert_eq!(cpu1, sdr1, "cpu_boot must match GPU SDR P3 pixel-for-pixel");
}

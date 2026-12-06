use super::{Emit, Result};
use crate::core::media::{
    self, CancelReader, MAX_DECODE_BYTES, MAX_EDGE, MAX_FILE_BYTES, MAX_PIXELS, color,
};
use image::metadata::{LoopCount, Orientation};
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::{
    fs::File,
    io::{BufReader, Read, Seek},
    path::Path,
    time::Duration,
};

fn sdr(image: DynamicImage) -> DynamicImage {
    if matches!(
        image.color(),
        image::ColorType::Rgb32F | image::ColorType::Rgba32F
    ) {
        DynamicImage::ImageRgba8(from_display(&color::display(image).0))
    } else {
        image
    }
}
fn from_display(image: &eframe::egui::ColorImage) -> image::RgbaImage {
    image::RgbaImage::from_fn(image.size[0] as u32, image.size[1] as u32, |x, y| {
        image::Rgba(image[(x as usize, y as usize)].to_srgba_unmultiplied())
    })
}

pub(super) fn visit(path: &Path, live: &dyn Fn() -> bool, emit: &mut Emit<'_>) -> Result<()> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Err("Input exceeds file size limit".into());
    }
    let mut reader = BufReader::new(CancelReader { file, live });
    let mut header = [0; 512];
    let length = reader.read(&mut header)?;
    reader.rewind()?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if media::avif::matches_header(&header[..length])
        || (ext == "avif"
            && image::guess_format(&header[..length]).is_err()
            && header.get(4..8) == Some(b"ftyp"))
    {
        let mut bytes = Vec::new();
        reader.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err("AVIF exceeds file size limit".into());
        }
        return media::avif::export_frames(&bytes, &mut |img, delay, plays, animated| {
            emit(sdr(img), delay, plays, animated)
        });
    }
    if header[..length].starts_with(&[0xff, 0x0a])
        || header[..length].starts_with(b"\0\0\0\x0cJXL \r\n\x87\n")
    {
        return visit_jxl(reader, live, emit);
    }
    if header.get(4..8) == Some(b"ftyp") && length >= 16 {
        let end = (u32::from_be_bytes(header[..4].try_into()?) as usize).min(length);
        if end >= 16
            && header[8..end].chunks_exact(4).enumerate().any(|(i, b)| {
                i != 1 && matches!(b, b"msf1" | b"hevc" | b"hevx" | b"hevm" | b"hevs")
            })
        {
            return Err("HEIF sequence decoding is unavailable".into());
        }
    }
    let mut input = ImageReader::new(reader).with_guessed_format()?;
    if input.format().is_none() {
        if let Some(f) = ImageFormat::from_extension(&ext) {
            input.set_format(f);
        }
    }
    let format = input.format();
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    input.limits(limits.clone());
    let still = |img, emit: &mut Emit<'_>| emit(sdr(img), Duration::ZERO, 1, false);
    if (format.is_none() && matches!(ext.as_str(), "heif" | "heic"))
        || matches!(ext.as_str(), "cr2" | "cr3" | "arw" | "raf" | "dng" | "nef")
    {
        #[cfg(target_os = "android")]
        if let Some((img, size)) =
            crate::platform::android_media::decode_scaled(path, MAX_EDGE, MAX_PIXELS)
        {
            if img.size != size.map(|v| v as usize) {
                return Err("Original exceeds pixel limit".into());
            }
            return still(DynamicImage::ImageRgba8(from_display(&img)), emit);
        }
        if let Some(img) =
            crate::platform::platform_image::decode_scaled(path, MAX_EDGE, MAX_PIXELS)?
        {
            if [img.image.width(), img.image.height()] != img.original {
                return Err("Original exceeds pixel limit".into());
            }
            return still(
                color::to_srgb(DynamicImage::ImageRgba8(img.image), img.icc.as_deref())?,
                emit,
            );
        }
        return still(crate::platform::platform_image::decode(path)?, emit);
    }
    if ext == "svg" {
        let mut data = Vec::new();
        input
            .into_inner()
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut data)?;
        if data.len() as u64 > MAX_FILE_BYTES {
            return Err("SVG exceeds file size limit".into());
        }
        let mut opts = resvg::usvg::Options::default();
        opts.image_href_resolver.resolve_string = Box::new(|_, _| None);
        opts.fontdb_mut().load_system_fonts();
        let xml = resvg::usvg::roxmltree::Document::parse(std::str::from_utf8(&data)?)?;
        if xml.descendants().any(|node| {
            node.is_element()
                && (matches!(
                    node.tag_name().name(),
                    "animate" | "animateMotion" | "animateTransform" | "set" | "script"
                ) || node.tag_name().name() == "style"
                    && node.text().is_some_and(|v| v.contains("@keyframes")))
        }) {
            return Err("Animated SVG rendering is unavailable".into());
        }
        let tree = resvg::usvg::Tree::from_xmltree(&xml, &opts)?;
        let size = tree.size().to_int_size();
        let (w, h) = (size.width(), size.height());
        if w.max(h) > MAX_EDGE || u64::from(w) * u64::from(h) > MAX_PIXELS {
            return Err("SVG exceeds pixel limit".into());
        }
        let mut pixels = resvg::tiny_skia::Pixmap::new(w, h).ok_or("Invalid SVG dimensions")?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::identity(),
            &mut pixels.as_mut(),
        );
        let mut img = image::RgbaImage::new(w, h);
        for (out, p) in img.pixels_mut().zip(pixels.pixels()) {
            let c = p.demultiply();
            *out = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
        }
        return still(DynamicImage::ImageRgba8(img), emit);
    }
    let plays = |v| match v {
        LoopCount::Infinite => 0,
        LoopCount::Finite(n) => n.get(),
    };
    match format {
        Some(ImageFormat::Gif) => {
            let mut d = image::codecs::gif::GifDecoder::new(input.into_inner())?;
            d.set_limits(limits)?;
            if u64::from(d.dimensions().0) * u64::from(d.dimensions().1) > MAX_PIXELS {
                return Err("Image exceeds pixel limit".into());
            }
            let loops = gif_plays(path)?;
            return visit_frames(
                d.into_frames(),
                Orientation::NoTransforms,
                None,
                loops,
                live,
                emit,
            );
        }
        Some(ImageFormat::WebP) => {
            let mut d = image::codecs::webp::WebPDecoder::new(input.into_inner())?;
            d.set_limits(limits)?;
            let orientation = d.orientation()?;
            let icc = d.icc_profile()?;
            if u64::from(d.dimensions().0) * u64::from(d.dimensions().1) > MAX_PIXELS {
                return Err("Image exceeds pixel limit".into());
            }
            if d.has_animation() {
                let loops = plays(d.loop_count());
                return visit_frames(
                    d.into_frames(),
                    orientation,
                    icc.as_deref(),
                    loops,
                    live,
                    emit,
                );
            }
            let mut img = color::to_srgb(DynamicImage::from_decoder(d)?, icc.as_deref())?;
            img.apply_orientation(orientation);
            return still(img, emit);
        }
        Some(ImageFormat::Png) => {
            let mut d = image::codecs::png::PngDecoder::with_limits(input.into_inner(), limits)?;
            if u64::from(d.dimensions().0) * u64::from(d.dimensions().1) > MAX_PIXELS {
                return Err("PNG exceeds pixel limit".into());
            }
            let orientation = d.orientation()?;
            let icc = d.icc_profile()?;
            if d.is_apng()? {
                let apng = d.apng()?;
                let loops = plays(apng.loop_count());
                return visit_frames(
                    apng.into_frames(),
                    orientation,
                    icc.as_deref(),
                    loops,
                    live,
                    emit,
                );
            }
            let mut img = color::to_srgb(DynamicImage::from_decoder(d)?, icc.as_deref())?;
            img.apply_orientation(orientation);
            return still(img, emit);
        }
        _ => {}
    }
    let (img, _, icc, orientation) = media::read_original(path, &ext, input, live)?;
    let mut img = color::to_srgb(img, icc.as_deref())?;
    img.apply_orientation(orientation);
    still(img, emit)
}

fn visit_jxl(reader: impl Read, live: &dyn Fn() -> bool, emit: &mut Emit<'_>) -> Result<()> {
    let mut image = jxl_oxide::JxlImage::builder()
        .alloc_tracker(jxl_oxide::AllocTracker::with_limit(
            MAX_DECODE_BYTES as usize,
        ))
        .read(reader)?;
    let (w, h) = (image.width(), image.height());
    let count = image.num_loaded_keyframes();
    if w.max(h) > MAX_EDGE
        || u64::from(w) * u64::from(h) * 8 > MAX_DECODE_BYTES
        || count > 100_000
        || !image.is_loading_done()
    {
        return Err("Incomplete JPEG XL or image exceeds decode limit".into());
    }
    image.request_color_encoding(jxl_oxide::EnumColourEncoding::srgb(
        jxl_oxide::RenderingIntent::Relative,
    ));
    let timing = image.image_header().metadata.animation.as_ref();
    for i in 0..count {
        if !live() {
            return Err("Cancelled".into());
        }
        let frame = image.render_frame(i)?;
        let mut stream = frame.stream();
        let channels = stream.channels();
        let mut data = vec![0u16; w as usize * h as usize * channels as usize];
        if stream.write_to_buffer(&mut data) != data.len() {
            return Err("Incomplete JPEG XL frame".into());
        }
        let pixels = match channels {
            1 => DynamicImage::ImageLuma16(
                image::ImageBuffer::from_raw(w, h, data).ok_or("Invalid JPEG XL frame")?,
            ),
            2 => DynamicImage::ImageLumaA16(
                image::ImageBuffer::from_raw(w, h, data).ok_or("Invalid JPEG XL frame")?,
            ),
            3 => DynamicImage::ImageRgb16(
                image::ImageBuffer::from_raw(w, h, data).ok_or("Invalid JPEG XL frame")?,
            ),
            4 => DynamicImage::ImageRgba16(
                image::ImageBuffer::from_raw(w, h, data).ok_or("Invalid JPEG XL frame")?,
            ),
            _ => return Err("Unsupported JPEG XL pixel format".into()),
        };
        let delay = timing.map_or(Ok(Duration::ZERO), |t| {
            Duration::try_from_secs_f64(
                f64::from(frame.duration()) * f64::from(t.tps_denominator)
                    / f64::from(t.tps_numerator),
            )
        })?;
        emit(pixels, delay, timing.map_or(1, |t| t.num_loops), count > 1)?;
    }
    Ok(())
}

fn visit_frames(
    frames: image::Frames<'_>,
    orientation: Orientation,
    icc: Option<&[u8]>,
    plays: u32,
    live: &dyn Fn() -> bool,
    emit: &mut Emit<'_>,
) -> Result<()> {
    let mut frames = frames.peekable();
    let first = frames.next().ok_or("Empty animation")??;
    let animated = frames.peek().is_some();
    for frame in std::iter::once(Ok(first)).chain(frames) {
        if !live() {
            return Err("Cancelled".into());
        }
        let frame = frame?;
        let (n, d) = frame.delay().numer_denom_ms();
        let mut img = color::to_srgb(DynamicImage::ImageRgba8(frame.into_buffer()), icc)?;
        img.apply_orientation(orientation);
        emit(
            img,
            Duration::from_secs_f64(n as f64 / d as f64 / 1000.),
            plays,
            animated,
        )?;
    }
    Ok(())
}

fn gif_plays(path: &Path) -> Result<u32> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut header = [0; 13];
    reader.read_exact(&mut header)?;
    if header[10] & 128 != 0 {
        reader.seek_relative(3 * (2i64 << (header[10] & 7)))?;
    }
    let byte = |r: &mut BufReader<File>| -> std::io::Result<u8> {
        let mut b = [0];
        r.read_exact(&mut b)?;
        Ok(b[0])
    };
    while byte(&mut reader)? == 0x21 {
        let label = byte(&mut reader)?;
        let mut application = false;
        let mut first = true;
        loop {
            let n = byte(&mut reader)? as usize;
            if n == 0 {
                break;
            }
            let mut data = [0; 255];
            reader.read_exact(&mut data[..n])?;
            if first {
                application = label == 255 && matches!(&data[..n], b"NETSCAPE2.0" | b"ANIMEXTS1.0");
                first = false;
            } else if application && n == 3 && data[0] == 1 {
                let repeats = u16::from_le_bytes([data[1], data[2]]);
                return Ok(if repeats == 0 {
                    0
                } else {
                    u32::from(repeats) + 1
                });
            }
        }
    }
    Ok(1)
}

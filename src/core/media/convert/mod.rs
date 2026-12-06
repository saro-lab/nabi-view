mod encode;
mod source;
use super::{MAX_EDGE, MAX_PIXELS};
use image::{DynamicImage, GenericImageView};
use std::{error::Error, fs::File, path::Path, time::Duration};

pub(crate) type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
pub(super) type Emit<'a> = dyn FnMut(DynamicImage, Duration, u32, bool) -> Result<()> + 'a;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Format {
    Jpeg,
    Png,
    WebP,
    Bmp,
    Gif,
    Avif,
}
impl Format {
    pub const ALL: [Self; 6] = [
        Self::Jpeg,
        Self::Png,
        Self::WebP,
        Self::Bmp,
        Self::Gif,
        Self::Avif,
    ];
    pub fn ext(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::WebP => "webp",
            Self::Bmp => "bmp",
            Self::Gif => "gif",
            Self::Avif => "avif",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Options {
    pub format: Format,
    pub reference: [u32; 2],
    pub target: [u32; 2],
    pub same_scale: bool,
    pub linked_axis: Option<usize>,
    pub no_enlarge: bool,
}
impl Options {
    pub fn link_dimension(&mut self, axis: usize) {
        let scale = (self.target[axis] as f64 / self.reference[axis] as f64)
            .min(MAX_EDGE as f64 / self.reference[0].max(self.reference[1]) as f64);
        self.target = self
            .reference
            .map(|v| (v as f64 * scale).round().max(1.) as u32);
        self.linked_axis = Some(axis);
    }
    fn dimensions(&self, w: u32, h: u32) -> Result<[u32; 2]> {
        let [x, y] = self.target;
        let [a, b] = if self.same_scale {
            self.reference
        } else {
            [w, h]
        };
        if [x, y, a, b, w, h].contains(&0) {
            return Err("Invalid image dimensions".into());
        }
        let ratios = [x as f64 / a as f64, y as f64 / b as f64];
        let mut scale = match self.linked_axis {
            Some(axis) if self.same_scale || [w, h] == self.reference => ratios[axis],
            _ => ratios[0].min(ratios[1]),
        };
        if self.no_enlarge {
            scale = scale.min(1.);
        }
        let scaled = |v: u32| (f64::from(v) * scale).round().max(1.) as u32;
        let size = [scaled(w), scaled(h)];
        if size[0].max(size[1]) > MAX_EDGE || u64::from(size[0]) * u64::from(size[1]) > MAX_PIXELS {
            return Err("Output dimensions exceed the image limit".into());
        }
        Ok(size)
    }
}

pub(crate) fn write(
    path: &Path,
    file: &mut File,
    options: Options,
    live: &dyn Fn() -> bool,
    mut progress: impl FnMut(usize),
) -> Result<()> {
    #[cfg(any(target_os = "ios", target_os = "android", test))]
    crate::core::documents::materialize(path, live)?;
    #[cfg(all(target_os = "macos", not(test)))]
    let access = crate::platform::mac_access::resolve(path)?;
    #[cfg(all(target_os = "macos", not(test)))]
    let path = access.path.as_path();
    let mut encoder = None;
    let mut count = 0usize;
    let started = std::time::Instant::now();
    let expired = || started.elapsed() > Duration::from_secs(300);
    let keep_working = || live() && !expired();
    let result = source::visit(
        path,
        &keep_working,
        &mut |mut pixels, delay, plays, animated| {
            if !keep_working() {
                return Err("Cancelled".into());
            }
            if animated && matches!(options.format, Format::Jpeg | Format::Bmp) {
                return Err("convert-animation-error".into());
            }
            let (w, h) = pixels.dimensions();
            let [x, y] = options.dimensions(w, h)?;
            if (x, y) != (w, h) {
                pixels = pixels.resize_exact(x, y, image::imageops::FilterType::Triangle);
            }
            count += 1;
            progress(count);
            if !animated {
                return encode::still(file, options.format, pixels);
            }
            if count > 100_000 {
                return Err("Animation exceeds frame limit".into());
            }
            if encoder.is_none() {
                encoder = Some(encode::Sequence::new(
                    file.try_clone()?,
                    options.format,
                    x,
                    y,
                    plays,
                )?);
            }
            encoder.as_mut().unwrap().push(pixels.into_rgba8(), delay)
        },
    );
    if expired() {
        return Err("Image conversion time limit exceeded".into());
    }
    result?;
    if count == 0 {
        return Err("Empty image".into());
    }
    if let Some(encoder) = encoder {
        encoder.finish(file)?;
    }
    if expired() {
        return Err("Image conversion time limit exceeded".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::media::animation_fixtures;
    fn opts(format: Format) -> Options {
        Options {
            format,
            reference: [4, 4],
            target: [2, 2],
            same_scale: true,
            linked_axis: Some(0),
            no_enlarge: true,
        }
    }
    #[test]
    fn transcodes_static_and_animated_inputs_by_content() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("misnamed.jpg");
        animation_fixtures::gif(&input, 2, 4);
        for format in Format::ALL {
            let mut out = tempfile::NamedTempFile::new().unwrap();
            let result = write(&input, out.as_file_mut(), opts(format), &|| true, |_| {});
            if matches!(format, Format::Jpeg | Format::Bmp) {
                assert_eq!(result.unwrap_err().to_string(), "convert-animation-error");
                continue;
            }
            result.unwrap();
            let mut frames = vec![];
            source::visit(out.path(), &|| true, &mut |img, delay, plays, ani| {
                assert_eq!(img.dimensions(), (2, 2));
                assert!(ani);
                assert_eq!(plays, 1);
                frames.push(delay);
                Ok(())
            })
            .unwrap();
            assert_eq!(
                frames,
                [Duration::from_millis(10), Duration::from_millis(20)],
                "{format:?}"
            );
            let mut next = tempfile::tempfile().unwrap();
            write(out.path(), &mut next, opts(Format::Gif), &|| true, |_| {}).unwrap();
        }
        animation_fixtures::gif(&input, 1, 4);
        for f in Format::ALL {
            let mut out = tempfile::NamedTempFile::new().unwrap();
            write(&input, out.as_file_mut(), opts(f), &|| true, |_| {}).unwrap();
            source::visit(out.path(), &|| true, &mut |img, _, _, ani| {
                assert!(!ani);
                assert_eq!(img.dimensions(), (2, 2));
                Ok(())
            })
            .unwrap();
        }
    }
    #[test]
    fn transparent_animation_pixels_survive_avif_and_gif_conversion() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("input.png");
        let mut enc = png::Encoder::new(File::create(&input).unwrap(), 4, 4);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_animated(2, 3).unwrap();
        let mut png = enc.write_header().unwrap();
        for frame in 0..2 {
            let rgba = image::RgbaImage::from_fn(4, 4, |x, _| {
                let a = [0, 10, 170, 255][(x as usize + 2 * frame) % 4];
                image::Rgba([40, 210, 32, a])
            });
            png.write_image_data(&rgba).unwrap();
        }
        png.finish().unwrap();
        let mut src = input;
        for format in [Format::Avif, Format::Gif] {
            let mut out = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
            let options = Options {
                target: [4, 4],
                ..opts(format)
            };
            write(&src, out.as_file_mut(), options, &|| true, |_| {}).unwrap();
            let mut count = 0;
            source::visit(out.path(), &|| true, &mut |img, _, plays, animated| {
                assert!(animated);
                assert_eq!(plays, 3);
                let alpha = if format == Format::Gif {
                    [0, 0, 255, 255]
                } else {
                    [0, 10, 170, 255]
                };
                for (x, _, p) in img.to_rgba8().enumerate_pixels() {
                    assert_eq!(p[3], alpha[(x as usize + 2 * count) % 4]);
                }
                count += 1;
                Ok(())
            })
            .unwrap();
            assert_eq!(count, 2);
            src = dir.path().join(format!("output.{}", format.ext()));
            out.persist(&src).unwrap();
        }
    }

    #[test]
    fn jpeg_xl_animation_keeps_distinct_pixels_and_frame_delays() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("two.jxl");
        std::fs::write(
            &input,
            [
                255, 10, 0, 16, 65, 0, 2, 138, 75, 2, 8, 0, 22, 0, 0, 40, 0, 75, 24, 139, 21, 194,
                73, 65, 142, 254, 0, 8, 0, 42, 4, 0, 40, 0, 75, 24, 139, 21, 194, 73, 65, 78, 127,
                0,
            ],
        )
        .unwrap();
        let mut out = tempfile::NamedTempFile::new().unwrap();
        write(
            &input,
            out.as_file_mut(),
            opts(Format::Png),
            &|| true,
            |_| {},
        )
        .unwrap();
        let mut frames = Vec::new();
        source::visit(out.path(), &|| true, &mut |img, delay, _, animated| {
            assert!(animated);
            frames.push((img.to_rgba8().get_pixel(0, 0).0, delay.as_millis()));
            Ok(())
        })
        .unwrap();
        assert_eq!(frames, [([0, 255, 0, 255], 50), ([255, 0, 0, 255], 100)]);
    }
    #[test]
    fn mixed_orientations_keep_ratio_and_smaller_images_obey_enlargement_limit() {
        let mut options = Options {
            reference: [4000, 3000],
            target: [2000, 1500],
            ..opts(Format::Png)
        };
        assert_eq!(options.dimensions(3000, 4000).unwrap(), [1500, 2000]);
        assert_eq!(options.dimensions(800, 600).unwrap(), [400, 300]);
        let mut rounded = Options {
            reference: [3, 2],
            target: [2, 2],
            ..options
        };
        rounded.link_dimension(0);
        assert_eq!(rounded.target, [2, 1]);
        assert_eq!(rounded.dimensions(300, 200).unwrap(), [200, 133]);
        options.same_scale = false;
        assert_eq!(options.dimensions(3000, 4000).unwrap(), [1125, 1500]);
        assert_eq!(options.dimensions(800, 600).unwrap(), [800, 600]);
        options.no_enlarge = false;
        assert_eq!(options.dimensions(800, 600).unwrap(), [2000, 1500]);
    }
}

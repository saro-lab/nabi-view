use super::{Format, Result};
use image::{DynamicImage, ImageFormat, RgbaImage};
use libavif_sys as ffi;
use std::{
    fs::File,
    io::{Cursor, Read, Seek, SeekFrom, Write},
    time::Duration,
};

fn gif_pixels(mut pixels: RgbaImage) -> RgbaImage {
    for p in pixels.pixels_mut() {
        p[3] = if p[3] < 128 { 0 } else { 255 };
    }
    pixels
}

pub(super) fn still(file: &mut File, format: Format, pixels: DynamicImage) -> Result<()> {
    if format == Format::Avif {
        let mut encoder = Avif::new(pixels.width(), pixels.height(), 1, true)?;
        encoder.push(pixels.into_rgba8(), Duration::ZERO)?;
        return encoder.finish(file);
    }
    let fmt = match format {
        Format::Jpeg => ImageFormat::Jpeg,
        Format::Bmp => ImageFormat::Bmp,
        Format::Png => ImageFormat::Png,
        Format::Gif => ImageFormat::Gif,
        Format::WebP => ImageFormat::WebP,
        Format::Avif => unreachable!(),
    };
    let pixels = if format == Format::Gif {
        DynamicImage::ImageRgba8(gif_pixels(pixels.into_rgba8()))
    } else {
        pixels
    };
    pixels.write_to(file, fmt)?;
    Ok(())
}
pub(super) enum Sequence {
    Gif(image::codecs::gif::GifEncoder<File>),
    Png(png::Writer<File>, u32, u32),
    WebP(File),
    Avif(Avif),
}
impl Sequence {
    pub fn new(mut file: File, format: Format, w: u32, h: u32, plays: u32) -> Result<Self> {
        Ok(match format {
            Format::Gif => {
                use image::codecs::gif::{GifEncoder, Repeat};
                let mut enc = GifEncoder::new(file);
                if plays != 1 {
                    enc.set_repeat(if plays == 0 {
                        Repeat::Infinite
                    } else {
                        Repeat::Finite(u16::try_from(plays - 1)?)
                    })?;
                }
                Self::Gif(enc)
            }
            Format::Png => {
                let mut enc = png::Encoder::new(file, w, h);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.set_animated(100_000, plays)?;
                Self::Png(enc.write_header()?, 0, plays)
            }
            Format::WebP => {
                file.write_all(b"RIFF\0\0\0\0WEBP")?;
                let mut flags = vec![0x12, 0, 0, 0];
                put24(&mut flags, w - 1)?;
                put24(&mut flags, h - 1)?;
                chunk(&mut file, b"VP8X", &flags)?;
                let mut anim = vec![0; 4];
                anim.extend_from_slice(&u16::try_from(plays)?.to_le_bytes());
                chunk(&mut file, b"ANIM", &anim)?;
                Self::WebP(file)
            }
            Format::Avif => Self::Avif(Avif::new(w, h, plays, false)?),
            _ => return Err("Output format does not support animation".into()),
        })
    }
    pub fn push(&mut self, pixels: RgbaImage, delay: Duration) -> Result<()> {
        let millis = (delay.as_secs_f64() * 1000.).round() as u64;
        match self {
            Self::Gif(enc) => {
                let ticks = (millis.saturating_add(5) / 10).min(u16::MAX as u64) as u32;
                enc.encode_frame(image::Frame::from_parts(
                    gif_pixels(pixels),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(ticks * 10, 1),
                ))?;
            }
            Self::Png(enc, count, _) => {
                let denominator = if delay.is_zero() {
                    1000
                } else {
                    (u16::MAX as f64 / delay.as_secs_f64())
                        .floor()
                        .clamp(1., 1000.) as u16
                };
                let numerator = (delay.as_secs_f64() * f64::from(denominator))
                    .round()
                    .min(u16::MAX as f64) as u16;
                enc.set_frame_delay(numerator, denominator)?;
                enc.write_image_data(&pixels)?;
                *count += 1;
            }
            Self::WebP(file) => {
                let (w, h) = pixels.dimensions();
                let mut still = Cursor::new(Vec::new());
                DynamicImage::ImageRgba8(pixels).write_to(&mut still, ImageFormat::WebP)?;
                let bytes = still.into_inner();
                if bytes.get(12..16) != Some(b"VP8L") {
                    return Err("Invalid lossless WebP frame".into());
                }
                let mut header = vec![0; 6];
                put24(&mut header, w - 1)?;
                put24(&mut header, h - 1)?;
                put24(&mut header, millis.min(0xff_ffff) as u32)?;
                header.push(2);
                file.write_all(b"ANMF")?;
                file.write_all(&u32::try_from(16 + bytes.len() - 12)?.to_le_bytes())?;
                file.write_all(&header)?;
                file.write_all(&bytes[12..])?;
                if file.stream_position()? > u32::MAX as u64 {
                    return Err("WebP exceeds RIFF size limit".into());
                }
            }
            Self::Avif(enc) => enc.push(pixels, delay)?,
        }
        Ok(())
    }
    pub fn finish(self, file: &mut File) -> Result<()> {
        match self {
            Self::Gif(enc) => drop(enc),
            Self::Avif(enc) => enc.finish(file)?,
            Self::WebP(mut out) => {
                let len = out.stream_position()? - 8;
                out.seek(SeekFrom::Start(4))?;
                out.write_all(&u32::try_from(len)?.to_le_bytes())?;
            }
            Self::Png(enc, count, plays) => {
                enc.finish()?;
                file.seek(SeekFrom::Start(8))?;
                loop {
                    let mut chunk = [0; 8];
                    file.read_exact(&mut chunk)?;
                    let len = u32::from_be_bytes(chunk[..4].try_into()?);
                    if &chunk[4..] == b"acTL" && len == 8 {
                        let mut crc = flate2::Crc::new();
                        crc.update(b"acTL");
                        for word in [count, plays] {
                            let data = word.to_be_bytes();
                            crc.update(&data);
                            file.write_all(&data)?;
                        }
                        file.write_all(&crc.sum().to_be_bytes())?;
                        break;
                    }
                    file.seek_relative(i64::from(len) + 4)?;
                }
            }
        }
        Ok(())
    }
}
fn put24(bytes: &mut Vec<u8>, n: u32) -> Result<()> {
    if n > 0xff_ffff {
        return Err("WebP field exceeds 24 bits".into());
    }
    bytes.extend_from_slice(&n.to_le_bytes()[..3]);
    Ok(())
}
fn chunk(out: &mut File, tag: &[u8; 4], bytes: &[u8]) -> Result<()> {
    out.write_all(tag)?;
    out.write_all(&u32::try_from(bytes.len())?.to_le_bytes())?;
    out.write_all(bytes)?;
    if bytes.len() % 2 == 1 {
        out.write_all(&[0])?;
    }
    Ok(())
}

pub(super) struct Avif {
    encoder: *mut ffi::avifEncoder,
    image: *mut ffi::avifImage,
    output: ffi::avifRWData,
    single: bool,
}
impl Avif {
    fn new(w: u32, h: u32, plays: u32, single: bool) -> Result<Self> {
        unsafe {
            let obj = Self {
                encoder: ffi::avifEncoderCreate(),
                image: ffi::avifImageCreate(w, h, 8, ffi::AVIF_PIXEL_FORMAT_YUV444),
                output: ffi::avifRWData::default(),
                single,
            };
            if obj.encoder.is_null() || obj.image.is_null() {
                return Err("Cannot allocate AVIF encoder".into());
            }
            (*obj.encoder).maxThreads = 2;
            (*obj.encoder).speed = 8;
            (*obj.encoder).qualityAlpha = ffi::AVIF_QUALITY_LOSSLESS as i32;
            (*obj.encoder).timescale = 1000;
            (*obj.encoder).repetitionCount = if plays == 0 {
                -1
            } else {
                i32::try_from(plays - 1)?
            };
            (*obj.image).colorPrimaries = 1;
            (*obj.image).transferCharacteristics = 13;
            (*obj.image).matrixCoefficients = 1;
            Ok(obj)
        }
    }
    fn push(&mut self, mut pixels: RgbaImage, delay: Duration) -> Result<()> {
        unsafe {
            if pixels.dimensions() != ((*self.image).width, (*self.image).height) {
                return Err("Animation frame size changed".into());
            }
            let mut rgb = ffi::avifRGBImage::default();
            ffi::avifRGBImageSetDefaults(&mut rgb, self.image);
            rgb.format = ffi::AVIF_RGB_FORMAT_RGBA;
            rgb.rowBytes = pixels.width() * 4;
            rgb.pixels = pixels.as_mut_ptr();
            super::super::avif::check(ffi::avifImageRGBToYUV(self.image, &rgb))?;
            let duration = (delay.as_secs_f64() * 1000.).round().max(1.) as u64;
            super::super::avif::check(ffi::avifEncoderAddImage(
                self.encoder,
                self.image,
                duration,
                if self.single {
                    ffi::AVIF_ADD_IMAGE_FLAG_SINGLE
                } else {
                    ffi::AVIF_ADD_IMAGE_FLAG_NONE
                },
            ))?;
        }
        Ok(())
    }
    fn finish(mut self, file: &mut File) -> Result<()> {
        unsafe {
            super::super::avif::check(ffi::avifEncoderFinish(self.encoder, &mut self.output))?;
            if self.output.data.is_null() {
                return Err("Empty AVIF output".into());
            }
            file.write_all(std::slice::from_raw_parts(
                self.output.data,
                self.output.size,
            ))?;
        }
        Ok(())
    }
}
impl Drop for Avif {
    fn drop(&mut self) {
        unsafe {
            ffi::avifRWDataFree(&mut self.output);
            if !self.encoder.is_null() {
                ffi::avifEncoderDestroy(self.encoder);
            }
            if !self.image.is_null() {
                ffi::avifImageDestroy(self.image);
            }
        }
    }
}

use super::{Request, Source};
use crate::{
    i18n::Message,
    storage::index::{Cancel, cancelled},
};
use anyhow::{Context as _, Result, ensure};
use gpui_kit::RenderImage;
use image::{DynamicImage, Frame, ImageDecoder, ImageReader};
use std::{
    fs::File,
    io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom},
    process::{Command, Stdio},
    sync::Arc,
};

const LIMIT: u64 = 32 * 1024 * 1024;
fn download(url: &str) -> Result<Vec<u8>> {
    #[cfg(windows)]
    let mut cmd = Command::new(
        std::path::PathBuf::from(
            std::env::var_os("SystemRoot").context(Message::new("系统目录不可用"))?,
        )
        .join("System32/curl.exe"),
    );
    #[cfg(not(windows))]
    let mut cmd = Command::new("/usr/bin/curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args([
            "--disable",
            "--silent",
            "--globoff",
            "--fail",
            "--location",
            "--proto",
            "=https,http",
            "--proto-redir",
            "=https,http",
            "--max-redirs",
            "3",
            "--max-time",
            "15",
            "--max-filesize",
            &LIMIT.to_string(),
            "--url",
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context(Message::new("无法加载网络图片"))?;
    // Older system curl versions may not know the length of chunked data.
    // Bound the reader as well and close the pipe before waiting for curl.
    let mut data = Vec::new();
    let result = child
        .stdout
        .take()
        .context(Message::new("无法读取图片"))?
        .take(LIMIT + 1)
        .read_to_end(&mut data);
    let status = child.wait().context(Message::new("无法加载网络图片"))?;
    result.context(Message::new("无法读取图片"))?;
    ensure!(
        data.len() <= LIMIT as usize,
        Message::new("网络图片超过 32 MiB")
    );
    ensure!(status.success(), Message::new("无法加载网络图片"));
    Ok(data)
}
pub(super) fn vector(data: &[u8], width: u32, height: u32) -> Result<DynamicImage> {
    use resvg::{tiny_skia, usvg};
    ensure!(
        data.len() <= 2 * 1024 * 1024,
        Message::new("SVG 大小超过限制")
    );
    let xml = std::str::from_utf8(data).context(Message::new("SVG 文件格式无效"))?;
    ensure!(
        !xml.contains("<!ENTITY"),
        Message::new("不支持带实体声明的 SVG")
    );
    let opt = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(xml, &opt).context(Message::new("SVG 文件格式无效"))?;
    let size = tree.size();
    let ratio = (width as f32 / size.width()).min(height as f32 / size.height());
    let w = (size.width() * ratio).round().max(1.) as u32;
    let h = (size.height() * ratio).round().max(1.) as u32;
    let mut raster = tiny_skia::Pixmap::new(w, h).context(Message::new("SVG 尺寸无效"))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(ratio, ratio),
        &mut raster.as_mut(),
    );
    let mut bytes = raster.take();
    for px in bytes.as_chunks_mut::<4>().0 {
        let alpha = px[3] as u16;
        if alpha > 0 && alpha < 255 {
            for v in &mut px[..3] {
                *v = ((*v as u16 * 255) / alpha).min(255) as u8;
            }
        }
    }
    Ok(DynamicImage::ImageRgba8(
        image::RgbaImage::from_raw(w, h, bytes).context(Message::new("SVG 图像不完整"))?,
    ))
}

// Keep local compressed bytes on disk. A bounded seekable view prevents an
// image which grows while decoding from bypassing the input limit.
struct Local {
    file: File,
    len: u64,
    pos: u64,
}
impl Read for Local {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = buf.len().min((self.len - self.pos) as usize);
        let got = self.file.read(&mut buf[..n])?;
        self.pos += got as u64;
        Ok(got)
    }
}
impl Seek for Local {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        let offset = match position {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        }
        .filter(|&n| n <= self.len)
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        self.pos = self.file.seek(SeekFrom::Start(offset))?;
        Ok(self.pos)
    }
}

trait Input: BufRead + Seek + Send {}
impl<T: BufRead + Seek + Send> Input for T {}

// One decoder instantiation for buffered local files and HTTP responses.
fn input(from: &Source) -> Result<Box<dyn Input>> {
    match from {
        Source::Local(path) => {
            let file = File::open(path).context(Message::new("图片文件不可用"))?;
            let meta = file.metadata().context(Message::new("图片文件不可用"))?;
            ensure!(
                meta.is_file() && meta.len() <= LIMIT,
                Message::new("图片超过 32 MiB 或不是普通文件")
            );
            Ok(Box::new(BufReader::with_capacity(
                64 * 1024,
                Local {
                    file,
                    len: meta.len(),
                    pos: 0,
                },
            )))
        }
        Source::Remote(url) => Ok(Box::new(Cursor::new(download(url)?))),
        Source::Unavailable => anyhow::bail!(Message::new("不支持的图片地址")),
    }
}

pub(super) fn decode(key: &Request, token: &Cancel) -> Result<Arc<RenderImage>> {
    ensure!(!cancelled(token), Message::new("请求已取消"));
    let mut input = input(&key.from)?;
    ensure!(!cancelled(token), Message::new("请求已取消"));
    let bytes = input.fill_buf().context(Message::new("无法读取图片"))?;
    let mut image = if bytes[..bytes.len().min(2048)]
        .windows(4)
        .any(|s| s == b"<svg")
        && bytes
            .iter()
            .take(3)
            .all(|&b| b.is_ascii() || matches!(b, 0xef | 0xbb | 0xbf))
    {
        let mut data = Vec::new();
        input
            .take(2 * 1024 * 1024 + 1)
            .read_to_end(&mut data)
            .context(Message::new("无法读取图片"))?;
        vector(&data, key.side, key.height)?
    } else {
        let mut reader = ImageReader::new(input)
            .with_guessed_format()
            .context(Message::new("无法读取图片"))?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(132 * 1024 * 1024);
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        reader.limits(limits);
        let mut decoder = reader
            .into_decoder()
            .context(Message::new("无法识别的图片格式"))?;
        let (w, h) = decoder.dimensions();
        ensure!(
            w > 0
                && h > 0
                && u64::from(w) * u64::from(h) <= 32_000_000
                && decoder.total_bytes() <= 128 * 1024 * 1024,
            Message::new("图片像素数量过大")
        );
        let orientation = decoder
            .orientation()
            .context(Message::new("无法读取图片"))?;
        let mut bitmap =
            DynamicImage::from_decoder(decoder).context(Message::new("无法解码图片"))?;
        ensure!(!cancelled(token), Message::new("请求已取消"));
        let (width, height) = if orientation.to_exif() >= 5 {
            (key.height, key.side)
        } else {
            (key.side, key.height)
        };
        if w > width || h > height {
            bitmap = bitmap.thumbnail(width, height);
        }
        // Applying EXIF rotation after shrinking avoids a second full-size bitmap.
        bitmap.apply_orientation(orientation);
        bitmap
    };
    ensure!(!cancelled(token), Message::new("请求已取消"));
    image = match key.turns % 4 {
        1 => image.rotate90(),
        2 => image.rotate180(),
        3 => image.rotate270(),
        _ => image,
    };
    let mut bgra = image.into_rgba8();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new([Frame::new(bgra)])))
}

pub(super) fn rotate(pic: &RenderImage, turns: u8) -> Result<Arc<RenderImage>> {
    use image::{ImageBuffer, Rgba, imageops};
    let size = pic.size(0);
    let bytes = pic.as_bytes(0).context(Message::new("图片像素不可用"))?;
    let frame =
        ImageBuffer::<Rgba<u8>, _>::from_raw(size.width.0 as u32, size.height.0 as u32, bytes)
            .context(Message::new("图片尺寸无效"))?;
    let rotated = match turns % 4 {
        1 => imageops::rotate90(&frame),
        2 => imageops::rotate180(&frame),
        3 => imageops::rotate270(&frame),
        _ => anyhow::bail!(Message::new("无需旋转")),
    };
    Ok(Arc::new(RenderImage::new([Frame::new(rotated)])))
}

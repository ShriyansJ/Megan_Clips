//! On-screen text via the OCR engine built into Windows. Runs locally, no extra model needed.
use anyhow::{Context, Result};
use image::DynamicImage;
use windows::{
    core::HSTRING,
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
};

pub const ENGINE: &str = "windows-media-ocr";

pub struct Ocr(OcrEngine);

impl Ocr {
    pub fn new() -> Result<Self> {
        let english = Language::CreateLanguage(&HSTRING::from("en-US"))
            .and_then(|l| OcrEngine::TryCreateFromLanguage(&l))
            .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages());
        english.map(Self).context("Windows text recognition is not installed (Settings > Language > English > Optional features)")
    }

    pub fn read(&self, img: &DynamicImage) -> Result<String> {
        let mut bgra = img.to_rgba8();
        for p in bgra.pixels_mut() {
            p.0.swap(0, 2);
        }
        let writer = DataWriter::new()?;
        writer.WriteBytes(&bgra)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &writer.DetachBuffer()?,
            BitmapPixelFormat::Bgra8,
            bgra.width() as i32,
            bgra.height() as i32,
        )?;
        Ok(self.0.RecognizeAsync(&bitmap)?.join()?.Text()?.to_string())
    }
}

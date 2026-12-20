//! A fake, slow thumbnail source, for tests and for development builds
//! (`--features dev-media-sim`). It is never part of a normal build.

use {
    super::{
        CancelToken,
        MediaError,
        Thumbnail,
        ThumbnailSource,
    },
    image::{
        DynamicImage,
        Rgb,
        RgbImage,
    },
    std::{
        path::Path,
        time::Duration,
    },
};

/// Waits, then returns a generated picture whose color depends on the file
/// name, so that a picture of the wrong file is easy to spot.
/// A file name containing "broken" fails instead, and one containing "panic"
/// panics, to check what a crashing generator does to the terminal.
pub struct SimulatedSource {
    latency: Duration,
}

impl SimulatedSource {
    pub fn new(latency: Duration) -> Self {
        Self { latency }
    }
}

impl Default for SimulatedSource {
    fn default() -> Self {
        Self::new(Duration::from_secs(2))
    }
}

impl ThumbnailSource for SimulatedSource {
    fn generate(
        &self,
        path: &Path,
        cancel: &CancelToken,
    ) -> Result<Thumbnail, MediaError> {
        if cancel.wait_timeout(self.latency) {
            return Err(MediaError::Cancelled);
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.contains("panic") {
            panic!("simulated generator panic");
        }
        if name.contains("broken") {
            return Err(MediaError::Failed("simulated failure".to_string()));
        }
        Ok(Thumbnail::new(picture(&name)))
    }
}

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;

fn picture(name: &str) -> DynamicImage {
    // FNV-1a, stable across runs and platforms
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let [r, g, b, _] = hash.to_le_bytes();
    let img = RgbImage::from_fn(WIDTH, HEIGHT, |x, y| {
        // a bright diagonal shows the orientation and the aspect ratio
        if x.abs_diff(y * WIDTH / HEIGHT) < 6 {
            return Rgb([255, 255, 255]);
        }
        let shade = |c: u8| {
            let f = 96 + 159 * (x + y) / (WIDTH + HEIGHT);
            (u32::from(c) * f / 255) as u8
        };
        Rgb([shade(r | 0x40), shade(g | 0x40), shade(b | 0x40)])
    });
    DynamicImage::ImageRgb8(img)
}

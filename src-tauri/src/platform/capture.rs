use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::Sender;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Window {
    #[serde(alias = "address")]
    pub id: String,
    pub pid: u32,
    pub title: String,
    pub class: String,
    pub at: [i32; 2],
    pub size: [i32; 2],
    #[serde(alias = "focusHistoryID")]
    pub focus_history_id: Option<u32>,
    pub hidden: bool,
    pub visible: Option<bool>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    pub pid: Option<u32>,
    pub title: String,
    pub exe: String,
    pub manual: String,
    pub pinned: Option<String>,
    pub fallback: bool,
    /// Continuous capture requires foreground focus and only reads this vertical band.
    pub ocr_band: Option<(u32, u32)>,
}
pub fn select(
    windows: &[Window],
    target: &Target,
    child: impl Fn(u32, u32) -> bool,
) -> Result<Window, String> {
    let contains = |s: &str, q: &str| {
        !q.trim().is_empty() && s.to_lowercase().contains(&q.trim().to_lowercase())
    };
    windows
        .iter()
        .filter(|w| w.pid != std::process::id() && !w.hidden && !w.title.starts_with("Kotozumi"))
        .filter_map(|w| {
            let priority = if let Some(id) = &target.pinned {
                if id != &w.id {
                    return None;
                }
                0
            } else if Some(w.pid) == target.pid {
                1
            } else if target.pid.is_some_and(|p| child(w.pid, p)) {
                2
            } else if contains(&w.title, &target.manual) {
                3
            } else if contains(&w.title, &target.title)
                || contains(&w.title, &target.exe)
                || contains(&w.class, &target.exe)
            {
                4
            } else if target.fallback && w.focus_history_id.is_some() {
                5
            } else {
                return None;
            };
            Some(((priority, w.focus_history_id.unwrap_or(u32::MAX)), w))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, w)| w.clone())
        .ok_or_else(|| "No se identificó la ventana de la VN. Selecciónala en el lector.".into())
}

pub type Feed = Sender<(Vec<i16>, &'static str)>;
#[async_trait::async_trait]
pub trait Capture: Send + Sync {
    async fn ocr_window(&self, _target: &Target) -> Result<String, String> {
        Err("window".into())
    }
    async fn windows(&self) -> Result<Vec<Window>, String> {
        Err("No hay captura de ventanas disponible".into())
    }
    async fn screenshot(&self, _target: &Target) -> Result<DynamicImage, String> {
        Err("Captura no disponible".into())
    }
    async fn record(
        &self,
        _target: &Target,
        _channels: u16,
        _monitor: bool,
        _tx: Feed,
    ) -> Result<(), String> {
        Err("Audio no disponible".into())
    }
}

pub fn jpeg(img: DynamicImage, width: u32, quality: u8) -> Result<Vec<u8>, String> {
    let image = if img.width() > width {
        img.resize(width, u32::MAX, FilterType::Triangle)
    } else {
        img
    };
    let mut data = vec![];
    JpegEncoder::new_with_quality(&mut data, quality)
        .encode_image(&image.to_rgb8())
        .map_err(|e| e.to_string())?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;
    #[test]
    fn proportional_jpeg() {
        let bytes = jpeg(DynamicImage::new_rgba8(800, 450), 320, 80).unwrap();
        assert_eq!(
            image::load_from_memory(&bytes).unwrap().dimensions(),
            (320, 180)
        );
        assert_eq!(&bytes[..2], &[255, 216]);
    }
}

//! Asks Windows which song is playing. Players tell it for the media keys: Spotify, browsers and
//! many others. Nothing is sent anywhere, and no account is needed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Thread};
use std::time::Duration;

use winrt::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform,
    ColorManagementMode, ExifOrientationMode,
};
use winrt::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Sessions,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use winrt::Storage::Streams::IRandomAccessStreamReference;
use winrt::core::Result;

use crate::visuals::Rgb;

const PERIOD: Duration = Duration::from_secs(1);
/// Players often change the cover a little later than the title.
const COVER_READS: u32 = 4;
/// Covers are looked at in this size.
const SIDE: usize = 100;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    /// The main color of the cover and maybe another one. Empty without a cover.
    pub colors: Vec<Rgb>,
}

/// Follows the songs in the background.
pub struct Watcher {
    wanted: Arc<AtomicBool>,
    thread: Thread,
}

impl Watcher {
    /// `report` is called from another thread after every change.
    pub fn start(report: impl Fn(Option<Song>) + Send + 'static) -> Self {
        let wanted = Arc::new(AtomicBool::new(false));
        let shared = Arc::clone(&wanted);
        let handle = thread::spawn(move || watch(&shared, report));
        Self {
            wanted,
            thread: handle.thread().clone(),
        }
    }

    /// Nobody is asked while the widget shows neither the title nor the colors of the cover.
    pub fn set_wanted(&self, wanted: bool) {
        if self.wanted.swap(wanted, Ordering::Relaxed) != wanted {
            self.thread.unpark();
        }
    }
}

fn watch(wanted: &AtomicBool, report: impl Fn(Option<Song>)) {
    let mut sessions = None;
    let mut last: Option<Song> = None;
    let mut cover_reads = 0;
    loop {
        if !wanted.load(Ordering::Relaxed) {
            thread::park();
            continue;
        }
        if sessions.is_none() {
            sessions = Sessions::RequestAsync()
                .and_then(|request| request.join())
                .ok();
        }
        let session = sessions.as_ref().and_then(choose);
        let song = match session.as_ref().map(read) {
            Some(Ok((mut song, cover))) => {
                let same = last
                    .as_ref()
                    .is_some_and(|last| last.title == song.title && last.artist == song.artist);
                cover_reads = if same { cover_reads + 1 } else { 0 };
                if cover_reads < COVER_READS {
                    // A cover that cannot be read is the same as no cover.
                    song.colors = cover
                        .and_then(|cover| look(&cover).ok())
                        .unwrap_or_default();
                } else if let Some(last) = &last {
                    song.colors.clone_from(&last.colors);
                }
                Some(song)
            }
            // The player is in the middle of a change. The next second will tell more.
            Some(Err(_)) => last.clone(),
            None => None,
        };
        let song = song.filter(|song| !song.title.is_empty());
        if song != last {
            report(song.clone());
            last = song;
        }
        thread::park_timeout(PERIOD);
    }
}

/// The player that is playing now, or the last one that was.
fn choose(sessions: &Sessions) -> Option<Session> {
    let is_playing = |session: &Session| {
        let status = session
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus());
        status.is_ok_and(|status| status == Status::Playing)
    };
    let current = sessions.GetCurrentSession().ok();
    if current.as_ref().is_some_and(is_playing) {
        return current;
    }
    let all = sessions.GetSessions().ok();
    all.and_then(|all| all.into_iter().find(is_playing))
        .or(current)
}

fn read(session: &Session) -> Result<(Song, Option<IRandomAccessStreamReference>)> {
    let details = session.TryGetMediaPropertiesAsync()?.join()?;
    let mut artist = details.Artist()?.to_string();
    if artist.trim().is_empty() {
        artist = details.AlbumArtist()?.to_string();
    }
    let song = Song {
        title: details.Title()?.to_string().trim().to_owned(),
        artist: artist.trim().to_owned(),
        colors: Vec::new(),
    };
    Ok((song, details.Thumbnail().ok()))
}

/// Finds the colors of a cover.
fn look(cover: &IRandomAccessStreamReference) -> Result<Vec<Rgb>> {
    let stream = cover.OpenReadAsync()?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(SIDE as u32)?;
    transform.SetScaledHeight(SIDE as u32)?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let pixels = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Ignore,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    Ok(main_colors(&without_frame(pixels.as_chunks().0)))
}

/// Spotify gives a black square with the cover at the top and its own logo below.
fn without_frame(pixels: &[[u8; 4]]) -> Vec<Rgb> {
    let is_black = |x: usize, y: usize| {
        let [red, green, blue, _] = pixels[y * SIDE + x];
        u32::from(red) + u32::from(green) + u32::from(blue) < 24
    };
    let framed = pixels.len() == SIDE * SIDE
        && [2, 6, 94, 97]
            .iter()
            .all(|x| [7, 39, 73].iter().all(|y| is_black(*x, *y)))
        && [2, 20, 50, 80, 98].iter().all(|x| is_black(*x, 80));
    pixels
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            let (x, y) = (index % SIDE, index / SIDE);
            !framed || ((12..88).contains(&x) && y < 77)
        })
        .map(|(_, [red, green, blue, _])| [*red, *green, *blue])
        .collect()
}

/// Red, green and blue as hue from 0 to 1, saturation and lightness.
fn hue(color: [f32; 3]) -> [f32; 3] {
    let [red, green, blue] = color;
    let most = red.max(green).max(blue);
    let least = red.min(green).min(blue);
    let range = most - least;
    let lightness = (most + least) / 2.0;
    if range == 0.0 {
        return [0.0, 0.0, lightness];
    }
    let turn = if most == red {
        (green - blue) / range
    } else if most == green {
        2.0 + (blue - red) / range
    } else {
        4.0 + (red - green) / range
    };
    let saturation = range / (1.0 - (2.0 * lightness - 1.0).abs()).max(0.001);
    [(turn / 6.0).rem_euclid(1.0), saturation, lightness]
}

fn from_hue([hue, saturation, lightness]: [f32; 3]) -> Rgb {
    let reach = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|shift| {
        let position = (shift + hue * 12.0) % 12.0;
        let part = lightness - reach * (position - 3.0).min(9.0 - position).clamp(-1.0, 1.0);
        (part * 255.0).round() as u8
    })
}

/// The color that is seen first, and a different one if the cover has it. Both are as calm as the
/// other colors of the widget and bright enough for the dark card.
fn main_colors(pixels: &[Rgb]) -> Vec<Rgb> {
    const PARTS: usize = 24;
    if pixels.is_empty() {
        return Vec::new();
    }
    // The colorfulness and the sum of colors for every part of the color wheel.
    let mut weights = [0.0_f32; PARTS];
    let mut sums = [[0.0_f32; 3]; PARTS];
    for pixel in pixels {
        let color = pixel.map(|part| f32::from(part) / 255.0);
        let [red, green, blue] = color;
        let range = red.max(green).max(blue) - red.min(green).min(blue);
        let part = ((hue(color)[0] * PARTS as f32) as usize).min(PARTS - 1);
        // A small bright detail is noticed more than a large pale area.
        let weight = range.powf(1.5);
        weights[part] += weight;
        for (sum, side) in sums[part].iter_mut().zip(color) {
            *sum += side * weight;
        }
    }
    let near = |part: usize| [part + PARTS - 1, part, part + 1].map(|part| part % PARTS);
    let weight = |part: usize| near(part).iter().map(|part| weights[*part]).sum::<f32>();
    let color = |part: usize| {
        let total = weight(part).max(f32::MIN_POSITIVE);
        let sum = |side: usize| near(part).iter().map(|part| sums[*part][side]).sum::<f32>();
        let [hue, saturation, lightness] = hue([sum(0), sum(1), sum(2)].map(|sum| sum / total));
        from_hue([
            hue,
            saturation.clamp(0.25, 0.58),
            lightness.clamp(0.58, 0.68),
        ])
    };
    let strongest = |parts: &mut dyn Iterator<Item = usize>| {
        parts.max_by(|a, b| weight(*a).total_cmp(&weight(*b)))
    };
    let Some(first) = strongest(&mut (0..PARTS)) else {
        return Vec::new();
    };
    // A black and white cover gets a calm gray.
    if weight(first) / (pixels.len() as f32) < 0.004 {
        return vec![[180, 182, 188]];
    }
    let mut colors = vec![color(first)];
    let away = |part: &usize| {
        let distance = part.abs_diff(first);
        distance.min(PARTS - distance) >= 3
    };
    if let Some(second) = strongest(&mut (0..PARTS).filter(away))
        && weight(second) > 0.18 * weight(first)
    {
        colors.push(color(second));
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_goes_there_and_back() {
        for color in [[200, 90, 40], [40, 200, 90], [90, 40, 200], [120, 120, 120]] {
            let back = from_hue(hue(color.map(|part: u8| f32::from(part) / 255.0)));
            let same = back.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 1);
            assert!(same, "{color:?} became {back:?}");
        }
    }

    #[test]
    fn finds_the_colors_of_a_cover() {
        let cover = |parts: &[(Rgb, usize)]| {
            let pixels: Vec<_> = parts
                .iter()
                .flat_map(|(color, count)| std::iter::repeat_n(*color, *count))
                .collect();
            main_colors(&pixels)
        };
        // A dark blue cover with a small orange detail.
        let colors = cover(&[([10, 14, 60], 8000), ([240, 140, 20], 1000)]);
        assert_eq!(colors.len(), 2);
        assert!(colors[0][0] > colors[0][2], "{colors:?}");
        assert!(colors[1][2] > colors[1][0], "{colors:?}");
        // One color, however dark it is, becomes visible.
        let colors = cover(&[([60, 5, 5], 5000), ([0, 0, 0], 5000)]);
        assert_eq!(colors.len(), 1);
        assert!(colors[0][0] > 150 && colors[0][0] > colors[0][2] + 40);
        // Black and white.
        let colors = cover(&[([0, 0, 0], 5000), ([250, 250, 250], 5000)]);
        assert_eq!(colors, [[180, 182, 188]]);
        assert!(main_colors(&[]).is_empty());
    }

    #[test]
    fn cuts_the_frame_of_spotify() {
        let picture = |framed: bool| -> Vec<[u8; 4]> {
            (0..SIDE * SIDE)
                .map(|index| {
                    let (x, y) = (index % SIDE, index / SIDE);
                    match (framed, y) {
                        (true, 85..95) if (15..40).contains(&x) => [30, 215, 96, 255],
                        (true, _) if !(11..89).contains(&x) || y >= 78 => [0, 0, 0, 255],
                        _ => [200, 40, 40, 255],
                    }
                })
                .collect()
        };
        let red = |colors: &[Rgb]| colors.iter().all(|color| *color == [200, 40, 40]);
        let cut = without_frame(&picture(true));
        assert!(red(&cut) && cut.len() == 76 * 77);
        assert_eq!(without_frame(&picture(false)).len(), SIDE * SIDE);
    }
}

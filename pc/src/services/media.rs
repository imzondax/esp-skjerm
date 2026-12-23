//! What is playing, from the same source as the Windows volume popup. Works with Spotify, browsers and more.

use std::{
    sync::mpsc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Track,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
    },
    Storage::Streams::DataReader,
    Win32::Foundation::E_ABORT,
    core::{Interface, Result, RuntimeType},
};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

use super::Service;

/// How many times the cover is read after a change of track, as it often arrives a little after the title.
const COVER_READS: u32 = 10;

#[derive(Default)]
pub struct Media {
    /// Kept, because every new one costs threads both here and in the media service of Windows (NPSMSvc).
    manager: Option<Manager>,
    /// Title and artist, and how many times the cover has been read.
    track: (String, String, u32),
    art: Option<String>,
}

impl Service for Media {
    fn name(&self) -> &'static str {
        "media"
    }

    fn interval(&self) -> Duration {
        // After an error: the media system of Windows can lock up, and every question then leaves a thread behind.
        if self.manager.is_none() { Duration::from_secs(30) } else { Duration::from_millis(500) }
    }

    /// null when nothing is playing.
    fn poll(&mut self) -> Value {
        self.now_playing().unwrap_or_else(|e| {
            // An empty answer (not an error code) only means that nothing is playing.
            if e.code().is_err() {
                self.manager = None;
            }
            Value::Null
        })
    }
}

impl Media {
    fn now_playing(&mut self) -> Result<Value> {
        let manager = match &self.manager {
            Some(manager) => manager.clone(),
            None => self.manager.insert(wait(Manager::RequestAsync()?)?).clone(),
        };
        let session = manager.GetCurrentSession()?;
        let track = wait(session.TryGetMediaPropertiesAsync()?)?;
        let (title, artist) = (track.Title()?.to_string(), track.Artist()?.to_string());
        if (&self.track.0, &self.track.1) != (&title, &artist) {
            self.track = (title.clone(), artist.clone(), 0);
        }
        if self.track.2 < COVER_READS {
            self.track.2 += 1;
            self.art = match art(&track) {
                Err(e) if e.code() == E_ABORT => return Err(e),
                art => art.ok(),
            };
        }
        let time = session.GetTimelineProperties()?;
        let playing = session.GetPlaybackInfo()?.PlaybackStatus()? == Playback::Playing;
        let length = seconds(time.EndTime()?.Duration);
        let mut position = seconds(time.Position()?.Duration);
        if playing {
            // Apps report the position only now and then.
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
            position += (now - unix(time.LastUpdatedTime()?.UniversalTime)).max(0.0);
        }
        Ok(json!({
            "title": title,
            "artist": artist,
            "art": self.art,
            "playing": playing,
            "position": position.min(length),
            "length": length,
        }))
    }
}

/// The media system of Windows can lock up and never answer. Then this fails with E_ABORT.
fn wait<T: RuntimeType + 'static>(operation: IAsyncOperation<T>) -> Result<T> {
    let (done, answer) = mpsc::channel();
    operation.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        _ = done.send(());
        Ok(())
    }))?;
    answer.recv_timeout(Duration::from_secs(5)).map_err(|_| E_ABORT)?;
    operation.GetResults()
}

/// The cover or thumbnail as a data URL. Fails when there is none.
fn art(track: &Track) -> Result<String> {
    let stream = wait(track.Thumbnail()?.OpenReadAsync()?)?;
    let reader = DataReader::CreateDataReader(&stream)?;
    let load = reader.LoadAsync(stream.Size()?.min(5_000_000) as u32)?;
    let mut bytes = vec![0; wait(load.cast::<IAsyncOperation<u32>>()?)? as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(format!("data:{};base64,{}", stream.ContentType()?, BASE64_STANDARD.encode(bytes)))
}

/// Windows counts in steps of 100 ns ...
fn seconds(ticks: i64) -> f64 {
    ticks as f64 / 1e7
}

/// ... since the year 1601.
fn unix(ticks: i64) -> f64 {
    seconds(ticks) - 11_644_473_600.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_up_when_windows_does_not_answer() {
        assert_eq!(wait(IAsyncOperation::spawn(|| Ok(7))).unwrap(), 7);
        let slow = IAsyncOperation::spawn(|| {
            std::thread::sleep(Duration::from_secs(8));
            Ok(7)
        });
        assert_eq!(wait(slow).unwrap_err().code(), E_ABORT);
    }

    #[test]
    fn windows_time_becomes_unix_time() {
        assert_eq!(unix(116_444_736_000_000_000), 0.0);
        assert_eq!(unix(116_444_736_010_000_000), 1.0);
    }
}

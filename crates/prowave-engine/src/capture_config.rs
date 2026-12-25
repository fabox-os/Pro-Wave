//! Which format an input is opened in. A device's default format can have fewer channels than
//! the device has (an interface whose system default is stereo), so when a track's input needs
//! more, the device is opened with a format that has them.

use cpal::traits::DeviceTrait;
use cpal::SupportedStreamConfig;

/// Sound servers and software devices offer any number of channels; only their default format
/// says what is really there.
const VIRTUAL: [&str; 6] = ["default", "pulse", "pipewire", "jack", "sysdefault", "null"];

/// Whether a device id (`audio system:name`) is one of those.
fn is_virtual(id: &str) -> bool {
    let name = id.split_once(':').map_or(id, |(_, name)| name);
    let name = name.to_ascii_lowercase();
    let first = name.split(':').next().unwrap_or_default();
    VIRTUAL.contains(&first)
}

fn virtual_device(device: &cpal::Device) -> bool {
    device.id().is_ok_and(|id| is_virtual(&id.to_string()))
}

/// A format a device offers: channels, and the rates it runs them at.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Offer {
    channels: u16,
    rates: (u32, u32),
}

/// The offer to open for `needs` channels at `rate`, when the default has too few: the one
/// with the fewest channels that is enough, preferring one that runs at `rate`.
fn pick(offers: &[Offer], needs: u16, rate: u32) -> Option<usize> {
    let runs = |o: &Offer| (o.rates.0..=o.rates.1).contains(&rate);
    offers
        .iter()
        .enumerate()
        .filter(|(_, o)| o.channels >= needs)
        .min_by_key(|(_, o)| (!runs(o), o.channels))
        .map(|(i, _)| i)
}

/// The format to open `device` in for a track input that needs `needs` channels: its default,
/// unless that has too few and the device offers more.
pub(crate) fn input_config(
    device: &cpal::Device,
    needs: u16,
) -> Result<SupportedStreamConfig, cpal::Error> {
    let default = device.default_input_config()?;
    if needs <= default.channels() || virtual_device(device) {
        return Ok(default);
    }
    let Ok(configs) = device.supported_input_configs() else {
        return Ok(default);
    };
    let configs: Vec<_> = configs.collect();
    let offers: Vec<Offer> = configs
        .iter()
        .map(|c| Offer {
            channels: c.channels(),
            rates: (c.min_sample_rate(), c.max_sample_rate()),
        })
        .collect();
    let rate = default.sample_rate();
    Ok(pick(&offers, needs, rate).map_or(default, |i| {
        let c = configs[i];
        let rate = rate.clamp(c.min_sample_rate(), c.max_sample_rate());
        c.with_sample_rate(rate)
    }))
}

/// How many channels `device` can be opened with, at most `limit`.
pub(crate) fn most_channels(device: &cpal::Device, limit: u16) -> Option<u16> {
    let default = device.default_input_config().ok()?.channels();
    if virtual_device(device) {
        return Some(default.min(limit));
    }
    let most = device
        .supported_input_configs()
        .ok()
        .and_then(|c| c.map(|c| c.channels()).filter(|&n| n <= limit).max());
    Some(most.map_or(default, |m| m.max(default)).min(limit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_format_with_enough_channels_is_opened() {
        let offer = |channels, lo, hi| Offer {
            channels,
            rates: (lo, hi),
        };
        let offers = [
            offer(2, 44_100, 96_000),
            offer(18, 44_100, 48_000),
            offer(8, 88_200, 96_000),
            offer(10, 44_100, 96_000),
        ];
        assert_eq!(
            pick(&offers, 4, 48_000),
            Some(3),
            "10 channels at this rate"
        );
        assert_eq!(pick(&offers, 12, 48_000), Some(1));
        assert_eq!(pick(&offers, 4, 192_000), Some(2), "none runs at the rate");
        assert_eq!(pick(&offers, 32, 48_000), None);
    }

    #[test]
    fn sound_servers_are_taken_at_their_word() {
        assert!(is_virtual("alsa:default") && is_virtual("alsa:pulse"));
        assert!(is_virtual("alsa:sysdefault:CARD=X"));
        assert!(!is_virtual("alsa:hw:CARD=USB,DEV=0") && !is_virtual("coreaudio:Scarlett"));
    }
}

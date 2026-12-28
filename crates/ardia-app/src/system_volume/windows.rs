use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

pub(super) fn turn(steps: i32) -> windows_core::Result<u8> {
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let speakers = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let volume: IAudioEndpointVolume = speakers.Activate(CLSCTX_ALL, None)?;
        let level = super::stepped(volume.GetMasterVolumeLevelScalar()?, steps);
        volume.SetMasterVolumeLevelScalar(level, std::ptr::null())?;
        if steps > 0 {
            volume.SetMute(false, std::ptr::null())?;
        }
        Ok((level * 100.0).round() as u8)
    }
}

//! H.264 on the graphics card through Media Foundation, so NVIDIA, AMD and Intel cards all work the same way.
use super::buffer::{Frame, SECOND};
use anyhow::{bail, Context, Result};
use std::mem::ManuallyDrop;
use windows::core::{Interface, GUID, PWSTR};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::VARIANT;

pub struct Encoder {
    mft: IMFTransform,
    events: IMFMediaEventGenerator,
    _devices: IMFDXGIDeviceManager,
    fps: i64,
    wants: u32,
    pub name: String,
}

pub struct Format {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
}

fn pair(a: u32, b: u32) -> u64 {
    (u64::from(a) << 32) | u64::from(b)
}

impl Encoder {
    /// The first encoder on this PC that accepts the format.
    pub fn new(device: &ID3D11Device, f: &Format) -> Result<Self> {
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let (mut token, mut devices) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut devices)?;
            let devices = devices.context("no device manager")?;
            devices.ResetDevice(device, token)?;

            let output = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
            let (mut list, mut count) = (std::ptr::null_mut(), 0);
            MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER, None, Some(&output), &mut list, &mut count)?;
            let found: Vec<IMFActivate> = (0..count as usize).filter_map(|i| std::ptr::read(list.add(i))).collect();
            CoTaskMemFree(Some(list as _));
            if found.is_empty() {
                bail!("this PC's graphics card has no video encoder Windows can use");
            }
            let mut why = None;
            for a in found {
                let mut text = PWSTR::null();
                let name = match a.GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut text, &mut 0) {
                    Ok(()) => {
                        let s = text.to_string().unwrap_or_default();
                        CoTaskMemFree(Some(text.0 as _));
                        s
                    }
                    Err(_) => "Hardware encoder".into(),
                };
                match Self::open(&a, &devices, f) {
                    Ok((mft, events)) => return Ok(Self { mft, events, _devices: devices, fps: i64::from(f.fps), wants: 0, name }),
                    Err(e) => {
                        tracing::info!("{name} cannot encode {}x{}: {e:#}", f.width, f.height);
                        why = Some(e);
                    }
                }
            }
            Err(why.unwrap()).context("the graphics card could not start encoding")
        }
    }

    unsafe fn open(a: &IMFActivate, devices: &IMFDXGIDeviceManager, f: &Format) -> Result<(IMFTransform, IMFMediaEventGenerator)> {
        let mft: IMFTransform = a.ActivateObject()?;
        mft.GetAttributes()?.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
        mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, devices.as_raw() as usize)?;

        let codec: ICodecAPI = mft.cast()?;
        let set = |key: &GUID, value: VARIANT| {
            if let Err(e) = codec.SetValue(key, &value) {
                tracing::debug!("encoder option {key:?} not used: {e}");
            }
        };
        set(&CODECAPI_AVEncCommonRateControlMode, (eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32).into());
        set(&CODECAPI_AVEncCommonMeanBitRate, f.bitrate.into());
        set(&CODECAPI_AVEncCommonMaxBitRate, (f.bitrate / 2 * 3).into());
        set(&CODECAPI_AVEncMPVGOPSize, f.fps.into()); // a place to start a clip every second
        set(&CODECAPI_AVEncMPVDefaultBPictureCount, 0u32.into()); // frames come out in the order they went in

        let describe = |subtype: &GUID| -> Result<IMFMediaType> {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, pair(f.width, f.height))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, pair(f.fps, 1))?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            Ok(t)
        };
        let out = describe(&MFVideoFormat_H264)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, f.bitrate)?;
        out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        mft.SetOutputType(0, &out, 0)?;
        mft.SetInputType(0, &describe(&MFVideoFormat_NV12)?, 0)?;
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        let events = mft.cast()?;
        Ok((mft, events))
    }

    pub fn ready(&self) -> bool {
        self.wants > 0
    }

    /// Hands over frame `n`. Only valid when `ready`.
    pub fn push(&mut self, texture: &ID3D11Texture2D, n: i64) -> Result<()> {
        unsafe {
            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)?;
            buffer.SetCurrentLength(buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(n * SECOND / self.fps)?;
            sample.SetSampleDuration(SECOND / self.fps)?;
            self.mft.ProcessInput(0, &sample, 0)?;
        }
        self.wants -= 1;
        Ok(())
    }

    #[allow(non_upper_case_globals)] // Media Foundation names its events this way
    /// Collects whatever has finished, without waiting. `header` is called when the decoder setup is known.
    pub fn pump(&mut self, mut header: impl FnMut(Vec<u8>), mut each: impl FnMut(Frame)) -> Result<()> {
        loop {
            let event = match unsafe { self.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
                Ok(e) => e,
                Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(()),
                Err(e) => return Err(e).context("the video encoder stopped"),
            };
            unsafe { event.GetStatus()?.ok().context("the video encoder stopped")? };
            match MF_EVENT_TYPE(unsafe { event.GetType()? } as i32) {
                METransformNeedInput => self.wants += 1,
                METransformHaveOutput => {
                    if let Some(f) = self.output(&mut header)? {
                        each(f);
                    }
                }
                _ => {}
            }
        }
    }

    fn output(&self, header: &mut impl FnMut(Vec<u8>)) -> Result<Option<Frame>> {
        unsafe {
            let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
            let result = self.mft.ProcessOutput(0, &mut out, &mut 0);
            let [out] = out;
            let sample = ManuallyDrop::into_inner(out.pSample);
            drop(ManuallyDrop::into_inner(out.pEvents));
            if let Err(e) = result {
                if e.code() != MF_E_TRANSFORM_STREAM_CHANGE {
                    return Err(e).context("the video encoder stopped");
                }
                self.mft.SetOutputType(0, &self.mft.GetOutputAvailableType(0, 0)?, 0)?;
                return Ok(None);
            }
            let Some(sample) = sample else { return Ok(None) };
            let key = sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
            if key {
                let t = self.mft.GetOutputCurrentType(0)?;
                if let Ok(len) = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) {
                    let mut blob = vec![0; len as usize];
                    t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut blob, None)?;
                    header(blob);
                }
            }
            let n = (sample.GetSampleTime()? * self.fps + SECOND / 2) / SECOND;
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut len) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut len))?;
            let bytes = std::slice::from_raw_parts(data, len as usize).to_vec();
            buffer.Unlock()?;
            Ok(Some(Frame { n, key, data: bytes.into() }))
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            if let Ok(s) = self.mft.cast::<IMFShutdown>() {
                let _ = s.Shutdown();
            }
        }
    }
}

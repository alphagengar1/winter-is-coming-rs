//! One CoreAudio default-output unit. It exists only while sound is running: [`Output::start`]
//! creates and starts it, dropping the [`Output`] stops and disposes it, so the app does not hold the
//! output device open while silent.

use crate::mixer::Mixer;

#[cfg(target_os = "macos")]
pub use mac::Output;

#[cfg(not(target_os = "macos"))]
pub use null::Output;

#[cfg(target_os = "macos")]
mod mac {
    use super::Mixer;
    use crate::sounds::SAMPLE_RATE;
    use objc2_audio_toolbox::{
        kAudioUnitManufacturer_Apple, kAudioUnitProperty_SetRenderCallback,
        kAudioUnitProperty_StreamFormat, kAudioUnitScope_Input, kAudioUnitSubType_DefaultOutput,
        kAudioUnitType_Output, AURenderCallbackStruct, AudioComponentDescription,
        AudioComponentFindNext, AudioComponentInstanceDispose, AudioComponentInstanceNew,
        AudioOutputUnitStart, AudioOutputUnitStop, AudioUnit, AudioUnitInitialize,
        AudioUnitRenderActionFlags, AudioUnitSetProperty, AudioUnitUninitialize,
    };
    use objc2_core_audio_types::{
        kAudioFormatFlagsNativeFloatPacked, kAudioFormatLinearPCM, AudioBufferList,
        AudioStreamBasicDescription, AudioTimeStamp,
    };
    use std::ffi::c_void;
    use std::ptr::{self, NonNull};

    /// A running output unit and the mixer its callback drives
    pub struct Output {
        unit: AudioUnit,
        /// Boxed so its address is stable; the callback gets it as `inRefCon`
        mixer: *mut Mixer,
    }

    // The unit handle and the mixer pointer are only touched from the owning thread, apart from the
    // render callback, which CoreAudio stops before `drop` frees the mixer.
    unsafe impl Send for Output {}

    unsafe extern "C-unwind" fn render(
        refcon: NonNull<c_void>,
        flags: NonNull<AudioUnitRenderActionFlags>,
        _ts: NonNull<AudioTimeStamp>,
        _bus: u32,
        frames: u32,
        io: *mut AudioBufferList,
    ) -> i32 {
        let mixer = &mut *(refcon.as_ptr() as *mut Mixer);
        let Some(list) = io.as_mut() else { return 0 };
        if list.mNumberBuffers == 0 {
            return 0;
        }
        let buf = &mut list.mBuffers[0];
        if buf.mData.is_null() {
            return 0;
        }
        let n = (frames as usize * 2).min(buf.mDataByteSize as usize / 4);
        let out = std::slice::from_raw_parts_mut(buf.mData as *mut f32, n);
        if mixer.render(out) {
            let f = flags.as_ptr();
            *f = AudioUnitRenderActionFlags(
                (*f).0 | AudioUnitRenderActionFlags::UnitRenderAction_OutputIsSilence.0,
            );
        }
        0
    }

    fn check(status: i32, what: &str) -> Result<(), String> {
        if status == 0 {
            Ok(())
        } else {
            Err(format!("{what} failed ({status})"))
        }
    }

    impl Output {
        /// Create, configure and start the default output. On error nothing is left allocated.
        pub fn start(mixer: Mixer) -> Result<Self, String> {
            let desc = AudioComponentDescription {
                componentType: kAudioUnitType_Output,
                componentSubType: kAudioUnitSubType_DefaultOutput,
                componentManufacturer: kAudioUnitManufacturer_Apple,
                componentFlags: 0,
                componentFlagsMask: 0,
            };
            unsafe {
                let comp = AudioComponentFindNext(ptr::null_mut(), NonNull::from(&desc));
                if comp.is_null() {
                    return Err("no default audio output".into());
                }
                let mut unit: AudioUnit = ptr::null_mut();
                check(
                    AudioComponentInstanceNew(comp, NonNull::from(&mut unit)),
                    "AudioComponentInstanceNew",
                )?;
                // From here on `drop` cleans up, whatever fails
                let me = Output {
                    unit,
                    mixer: Box::into_raw(Box::new(mixer)),
                };
                me.configure()?;
                check(AudioUnitInitialize(me.unit), "AudioUnitInitialize")?;
                check(AudioOutputUnitStart(me.unit), "AudioOutputUnitStart")?;
                Ok(me)
            }
        }

        unsafe fn configure(&self) -> Result<(), String> {
            // 44.1 kHz interleaved stereo float; the output unit converts to the device's own format
            let fmt = AudioStreamBasicDescription {
                mSampleRate: SAMPLE_RATE,
                mFormatID: kAudioFormatLinearPCM,
                mFormatFlags: kAudioFormatFlagsNativeFloatPacked,
                mBytesPerPacket: 8,
                mFramesPerPacket: 1,
                mBytesPerFrame: 8,
                mChannelsPerFrame: 2,
                mBitsPerChannel: 32,
                mReserved: 0,
            };
            check(
                AudioUnitSetProperty(
                    self.unit,
                    kAudioUnitProperty_StreamFormat,
                    kAudioUnitScope_Input,
                    0,
                    &fmt as *const _ as *const c_void,
                    std::mem::size_of::<AudioStreamBasicDescription>() as u32,
                ),
                "set stream format",
            )?;
            let cb = AURenderCallbackStruct {
                inputProc: Some(render),
                inputProcRefCon: self.mixer as *mut c_void,
            };
            check(
                AudioUnitSetProperty(
                    self.unit,
                    kAudioUnitProperty_SetRenderCallback,
                    kAudioUnitScope_Input,
                    0,
                    &cb as *const _ as *const c_void,
                    std::mem::size_of::<AURenderCallbackStruct>() as u32,
                ),
                "set render callback",
            )
        }
    }

    impl Drop for Output {
        fn drop(&mut self) {
            unsafe {
                // Stop is synchronous: after it returns the callback no longer runs
                AudioOutputUnitStop(self.unit);
                AudioUnitUninitialize(self.unit);
                AudioComponentInstanceDispose(self.unit);
                drop(Box::from_raw(self.mixer));
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod null {
    use super::Mixer;

    /// Stand-in on other systems so the crate builds and its logic tests run: it plays nothing.
    pub struct Output {
        _mixer: Mixer,
    }

    impl Output {
        pub fn start(mixer: Mixer) -> Result<Self, String> {
            Ok(Self { _mixer: mixer })
        }
    }
}

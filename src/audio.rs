use crate::Res;
use windows::{
    core::{IUnknown, IUnknown_Vtbl, Interface, GUID, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::Com::{
            StructuredStorage::{PropVariantClear, PropVariantToStringAlloc},
            *,
        },
    },
};

// Desktop PolicyConfig client. Keep the communications role independent.
#[repr(C)]
struct PolicyTable {
    base: IUnknown_Vtbl,
    methods: [usize; 10],
    set: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
}
#[derive(Clone)]
#[repr(transparent)]
struct Policy(IUnknown);
unsafe impl Interface for Policy {
    type Vtable = PolicyTable;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}
const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
unsafe fn take(p: PWSTR) -> Res<String> {
    let s = p.to_string();
    CoTaskMemFree(Some(p.0.cast()));
    Ok(s?)
}
unsafe fn name(d: &IMMDevice) -> Res<String> {
    let store = d.OpenPropertyStore(STGM_READ)?;
    let mut val = store.GetValue(&PKEY_Device_FriendlyName)?;
    let p = PropVariantToStringAlloc(&val);
    PropVariantClear(&mut val)?;
    take(p?)
}
pub struct Audio(IMMDeviceEnumerator);
impl Audio {
    pub fn new() -> Res<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            Ok(Self(CoCreateInstance(
                &MMDeviceEnumerator,
                None,
                CLSCTX_ALL,
            )?))
        }
    }
    fn device(&self, flow: EDataFlow, pattern: &str) -> Res<IMMDevice> {
        unsafe {
            let list = self.0.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
            let mut matched = None;
            for i in 0..list.GetCount()? {
                let dev = list.Item(i)?;
                if name(&dev)
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains(pattern)
                {
                    if matched.is_some() {
                        return Err("multiple devices".into());
                    }
                    matched = Some(dev);
                }
            }
            matched.ok_or_else(|| "device offline".into())
        }
    }
    pub fn current(&self) -> Res<&'static str> {
        unsafe {
            let n = name(&self.0.GetDefaultAudioEndpoint(eRender, eMultimedia)?)?.to_lowercase();
            Ok(if n.contains("edifier qr30") {
                "QR30"
            } else if n.contains("inzone buds - game") {
                "BUDS"
            } else {
                "OTHER"
            })
        }
    }
    pub fn mic(&self, toggle: bool) -> Res<bool> {
        unsafe {
            let d = self.device(eCapture, "chat mic (tc-helicon goxlr)")?;
            let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
            let start = v.GetMute()?.as_bool();
            if !toggle {
                return Ok(start);
            }
            v.SetMute(!start, std::ptr::null())?;
            let now = v.GetMute()?.as_bool();
            if start == now {
                return Err("mute failed".into());
            }
            Ok(now)
        }
    }
    pub fn switch(&self, which: &str) -> Res<()> {
        unsafe {
            let d = self.device(
                eRender,
                match which {
                    "QR30" => "edifier qr30",
                    "BUDS" => "inzone buds - game",
                    _ => return Err("unknown output".into()),
                },
            )?;
            let id = take(d.GetId()?)?;
            let policy: Policy = CoCreateInstance(&CLIENT, None, CLSCTX_ALL)?;
            let set = |id: &str, r: ERole| {
                let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
                (policy.vtable().set)(policy.as_raw(), PCWSTR(wide.as_ptr()), r).ok()
            };
            let old = take(self.0.GetDefaultAudioEndpoint(eRender, eConsole)?.GetId()?)?;
            let media = take(
                self.0
                    .GetDefaultAudioEndpoint(eRender, eMultimedia)?
                    .GetId()?,
            )?;
            if old != id || media != id {
                set(&id, eConsole)?;
                if let Err(e) = set(&id, eMultimedia) {
                    let _ = set(&old, eConsole);
                    return Err(e.into());
                }
                if self.current().ok() != Some(which) {
                    let _ = set(&old, eConsole);
                    let _ = set(&media, eMultimedia);
                    return Err("verify output".into());
                }
            }
            Ok(())
        }
    }
    pub fn report(&self) -> Res<String> {
        unsafe {
            let mut vals = vec![];
            for r in [eConsole, eMultimedia, eCommunications] {
                vals.push(name(&self.0.GetDefaultAudioEndpoint(eRender, r)?)?)
            }
            Ok(format!(
                "{:?} mic_muted={:?} qr30={} buds={}",
                vals,
                self.mic(false).ok(),
                self.device(eRender, "edifier qr30").is_ok(),
                self.device(eRender, "inzone buds - game").is_ok()
            ))
        }
    }
}

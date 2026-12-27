//! Brightness of a built-in screen of a laptop. It has no DDC/CI, Windows changes it through WMI.

use windows::Win32::System::Com::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::*;
use windows::core::{BSTR, HRESULT, PCWSTR, Result, w};

pub struct Panel {
    services: IWbemServices,
    /// What `WmiSetBrightness` takes.
    signature: IWbemClassObject,
}

impl Panel {
    /// Only for the thread that called it.
    pub fn open() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let empty = BSTR::new();
            let services = locator.ConnectServer(&BSTR::from(r"root\wmi"), &empty, &empty, &empty, 0, &empty, None)?;
            CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            let mut class = None;
            services.GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                WBEM_FLAG_RETURN_WBEM_COMPLETE,
                None,
                Some(&mut class),
                None,
            )?;
            let (mut signature, mut out) = (None, None);
            let class = class.ok_or(HRESULT(WBEM_E_NOT_FOUND.0))?;
            class.GetMethod(w!("WmiSetBrightness"), 0, &mut signature, &mut out)?;
            let signature = signature.ok_or(HRESULT(WBEM_E_NOT_FOUND.0))?;
            Ok(Self { services, signature })
        }
    }

    pub fn read(&self) -> Option<f32> {
        let monitor = self.first("SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active = TRUE")?;
        let level = get(&monitor, w!("CurrentBrightness"))?;
        u32::try_from(&level).ok().map(|level| level.min(100) as f32)
    }

    pub fn write(&self, percent: f32) -> bool {
        let run = || -> Option<()> {
            let monitor = self.first("SELECT * FROM WmiMonitorBrightnessMethods WHERE Active = TRUE")?;
            let path = BSTR::try_from(&get(&monitor, w!("__PATH"))?).ok()?;
            unsafe {
                let input = self.signature.SpawnInstance(0).ok()?;
                input.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0).ok()?;
                input.Put(w!("Brightness"), 0, &VARIANT::from(percent.round() as u8), 0).ok()?;
                let method = BSTR::from("WmiSetBrightness");
                self.services.ExecMethod(&path, &method, Default::default(), None, &input, None, None).ok()
            }
        };
        run().is_some()
    }

    fn first(&self, query: &str) -> Option<IWbemClassObject> {
        const WAIT_MS: i32 = 5_000;
        unsafe {
            let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
            let found = self.services.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), flags, None).ok()?;
            let (mut row, mut count) = ([None], 0);
            found.Next(WAIT_MS, &mut row, &mut count).ok().ok()?;
            row[0].take()
        }
    }
}

fn get(object: &IWbemClassObject, name: PCWSTR) -> Option<VARIANT> {
    let mut value = VARIANT::default();
    unsafe { object.Get(name, 0, &mut value, None, None).ok()? };
    Some(value)
}

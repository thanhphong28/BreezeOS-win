//! Bridges to Windows' own Energy, screen saver and sign-in settings.
//!
//! BreezeOS deliberately does not emulate Windows Hello or persist credentials. Those are
//! security-bound Windows features, so Settings opens the corresponding Windows page. Power
//! schemes and screen-saver timing use native APIs with read-back verification.

use crate::launch;
use windows::core::GUID;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::System::Power::{PowerGetActiveScheme, PowerSetActiveScheme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerScheme {
    Balanced,
    BestEfficiency,
    BestPerformance,
}

impl PowerScheme {
    pub const ALL: [Self; 3] = [Self::Balanced, Self::BestEfficiency, Self::BestPerformance];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
            Self::BestEfficiency => "Power saver",
            Self::BestPerformance => "High performance",
        }
    }

    const fn guid(self) -> GUID {
        match self {
            Self::Balanced => GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e),
            Self::BestEfficiency => GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a),
            Self::BestPerformance => GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c),
        }
    }
}

pub fn active_scheme() -> windows::core::Result<Option<PowerScheme>> {
    unsafe {
        let mut ptr = std::ptr::null_mut();
        PowerGetActiveScheme(None, &mut ptr).ok()?;
        if ptr.is_null() {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_POINTER,
            ));
        }
        let guid = *ptr;
        let _ = LocalFree(Some(HLOCAL(ptr.cast())));
        Ok(PowerScheme::ALL.into_iter().find(|s| s.guid() == guid))
    }
}

/// Preserve OEM plans; unsupported plans return the Windows error instead of a fake success.
pub fn set_scheme(scheme: PowerScheme) -> windows::core::Result<()> {
    unsafe {
        PowerSetActiveScheme(None, Some(&scheme.guid())).ok()?;
    }
    if active_scheme()? != Some(scheme) {
        return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL));
    }
    Ok(())
}

/// Opens native Windows Energy settings for sleep, battery saver and per-app use.
pub fn open_energy_settings() {
    launch::open("ms-settings:powersleep");
}

/// Opens the native screen saver control panel. Windows owns the selected `.scr`, timeout
/// and secure-on-resume policy, so we do not duplicate security-sensitive configuration.
pub fn open_screen_saver_settings() {
    launch::show("control.exe", "desk.cpl,,@screensaver");
}

#[derive(Clone, Copy, Debug)]
pub struct ScreenSaver {
    pub enabled: bool,
    pub timeout_seconds: u32,
}

pub fn screen_saver() -> windows::core::Result<ScreenSaver> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let (mut enabled, mut seconds) = (0u32, 0u32);
    unsafe {
        SystemParametersInfoW(
            SPI_GETSCREENSAVEACTIVE,
            0,
            Some((&mut enabled as *mut u32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
        SystemParametersInfoW(
            SPI_GETSCREENSAVETIMEOUT,
            0,
            Some((&mut seconds as *mut u32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
    }
    Ok(ScreenSaver {
        enabled: enabled != 0,
        timeout_seconds: seconds,
    })
}

pub fn set_screen_saver_enabled(enabled: bool) -> windows::core::Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        SystemParametersInfoW(
            SPI_SETSCREENSAVEACTIVE,
            u32::from(enabled),
            None,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )?;
    }
    if screen_saver()?.enabled != enabled {
        return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL));
    }
    Ok(())
}

pub fn set_screen_saver_timeout(seconds: u32) -> windows::core::Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    if !(60..=86400).contains(&seconds) {
        return Err(windows::core::Error::from_hresult(
            windows::Win32::Foundation::E_INVALIDARG,
        ));
    }
    unsafe {
        SystemParametersInfoW(
            SPI_SETSCREENSAVETIMEOUT,
            seconds,
            None,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )?;
    }
    if screen_saver()?.timeout_seconds != seconds {
        return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL));
    }
    Ok(())
}

/// Opens Windows Hello and password controls. Biometric enrollment stays in the authenticated
/// Windows surface; BreezeOS never receives biometric data.
pub fn open_sign_in_options() {
    launch::open("ms-settings:signinoptions");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_only_supported_windows_power_schemes() {
        assert_eq!(
            PowerScheme::ALL,
            [
                PowerScheme::Balanced,
                PowerScheme::BestEfficiency,
                PowerScheme::BestPerformance
            ]
        );
        assert_eq!(
            PowerScheme::BestEfficiency.guid(),
            GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a)
        );
        assert_eq!(
            PowerScheme::BestPerformance.guid(),
            GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c)
        );
    }
}

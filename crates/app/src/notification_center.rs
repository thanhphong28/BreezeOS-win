//! Recent Breeze notifications; Windows remains the complete notification archive.
use crate::{
    dock::menu::{Item, Menu, MENU_CLOSE, MENU_PICK},
    prefs,
};
use nacre_core::display::Area;
use nacre_platform::notifs::{self, NoticeItem};
use nacre_ui::{gfx::Gfx, glass::Tier};
use std::cell::RefCell;
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    UI::Composition::Compositor,
};

struct Center {
    menu: Menu,
    hwnd: HWND,
    items: Vec<NoticeItem>,
    area: Area,
    bar_h: i32,
}
thread_local! { static CENTER: RefCell<Option<Center>> = const { RefCell::new(None) }; }

pub fn close() {
    if let Some(mut c) = CENTER.with(|s| s.borrow_mut().take()) {
        c.menu.destroy();
        unsafe {
            let _ = DestroyWindow(c.hwnd);
        }
    }
}

pub fn toggle(comp: &Compositor, area: Area, bar_h: i32, dpi: f32) {
    if CENTER.with(|s| s.borrow().is_some()) {
        close();
        return;
    }
    let open = || -> windows::core::Result<Center> {
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: w!("BreezeNotificationsController"),
                ..Default::default()
            });
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("BreezeNotificationsController"),
                w!(""),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };
        let setup = || -> windows::core::Result<(Menu, Vec<NoticeItem>)> {
            let available = (area.h - bar_h) as f32 / dpi.max(0.5);
            let count = ((available - 170.0).max(90.0) / 90.0) as usize;
            let items: Vec<_> = notifs::recent().into_iter().take(count.clamp(1, 5)).collect();
            let mut rows = vec![Item::heading(prefs::tr("Notification Center"))];
            if items.is_empty() {
                rows.push(Item::heading(prefs::tr("No recent notifications")));
            }
            for (i, item) in items.iter().enumerate() {
                rows.push(Item::heading(&item.app));
                let label: String = item.title.chars().take(62).collect();
                rows.push(Item::action(i + 1, &label, !item.aumid.is_empty()));
                if !item.body.is_empty() {
                    let body: String = item.body.chars().take(70).collect();
                    rows.push(Item::action(i + 1, &body, !item.aumid.is_empty()));
                }
            }
            rows.push(Item::separator());
            rows.push(Item::action(101, prefs::tr("Clear recent history"), !items.is_empty()));
            rows.push(Item::action(100, prefs::tr("All Windows notifications"), true));
            let conditions = nacre_platform::sys::conditions();
            let tier = if !conditions.transparency || conditions.battery_saver || conditions.remote_session {
                Tier::Solid
            } else {
                Tier::Full
            };
            let mut menu = Menu::new(comp, hwnd, dpi, tier)?;
            let gfx = Gfx::shared(comp)?;
            if let Err(e) = menu.show_card(
                comp,
                &gfx,
                rows,
                area.right() - (12.0 * dpi) as i32,
                area.y + bar_h + (8.0 * dpi) as i32,
                true,
            ) {
                menu.destroy();
                return Err(e);
            }
            Ok((menu, items))
        };
        match setup() {
            Ok((menu, items)) => Ok(Center {
                menu,
                hwnd,
                items,
                area,
                bar_h,
            }),
            Err(e) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                Err(e)
            }
        }
    };
    match open() {
        Ok(c) => CENTER.with(|s| *s.borrow_mut() = Some(c)),
        Err(e) => {
            nacre_platform::log::line("notifications", &e.to_string());
            notifs::open_notification_center_on(area, bar_h);
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        MENU_CLOSE => {
            close();
            LRESULT(0)
        }
        MENU_PICK => {
            let selected = CENTER.with(|s| {
                s.borrow().as_ref().map(|c| {
                    (
                        c.area,
                        c.bar_h,
                        wp.0.checked_sub(1)
                            .and_then(|i| c.items.get(i))
                            .map(|it| it.aumid.clone()),
                    )
                })
            });
            close();
            if let Some((area, bar_h, app)) = selected {
                match wp.0 {
                    100 => notifs::open_notification_center_on(area, bar_h),
                    101 => notifs::clear_recent(),
                    _ => {
                        if let Some(app) = app {
                            nacre_platform::launch::open(&format!("shell:AppsFolder\\{app}"));
                        }
                    }
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

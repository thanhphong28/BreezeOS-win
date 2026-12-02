#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Always,
    AutoHide,
    OnDemand,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "always" | "fixed" => Some(Mode::Always),
            "auto" | "smart" | "auto-hide" => Some(Mode::AutoHide),
            "peek" | "demand" => Some(Mode::OnDemand),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Inputs {
    pub overlapped: bool,
    pub interacting: bool,
    pub edge_armed: bool,
    pub starting: bool,
    pub fullscreen: bool,
    pub above_fullscreen: bool,
    pub revealing: bool,
}

pub fn should_hide(mode: Mode, i: &Inputs) -> bool {
    if i.revealing {
        return false;
    }
    if i.fullscreen && !i.above_fullscreen {
        return !i.interacting;
    }
    if i.starting {
        return false;
    }
    match mode {
        Mode::Always => false,
        Mode::AutoHide => (i.overlapped || i.fullscreen) && !i.interacting && !i.edge_armed,
        Mode::OnDemand => !i.interacting && !i.edge_armed,
    }
}

pub fn should_show_edge_strip(fullscreen: bool, above_fullscreen: bool, shot_hide: bool, off: bool) -> bool {
    !off && !shot_hide && (!fullscreen || above_fullscreen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn i() -> Inputs {
        Inputs::default()
    }

    #[test]
    fn always_never_hides_except_fullscreen() {
        assert!(!should_hide(Mode::Always, &Inputs { overlapped: true, ..i() }));
        assert!(should_hide(Mode::Always, &Inputs { fullscreen: true, ..i() }));
    }

    #[test]
    fn autohide_hides_only_when_overlapped_and_idle() {
        assert!(!should_hide(Mode::AutoHide, &i()));
        assert!(should_hide(Mode::AutoHide, &Inputs { overlapped: true, ..i() }));
        assert!(!should_hide(Mode::AutoHide, &Inputs { overlapped: true, interacting: true, ..i() }));
        assert!(!should_hide(Mode::AutoHide, &Inputs { overlapped: true, edge_armed: true, ..i() }));
    }

    #[test]
    fn ondemand_hides_unless_used_or_edge_touched() {
        assert!(should_hide(Mode::OnDemand, &i()));
        assert!(!should_hide(Mode::OnDemand, &Inputs { interacting: true, ..i() }));
        assert!(!should_hide(Mode::OnDemand, &Inputs { edge_armed: true, ..i() }));
    }

    #[test]
    fn startup_animation_blocks_hiding() {
        assert!(!should_hide(Mode::OnDemand, &Inputs { starting: true, ..i() }));
    }

    #[test]
    fn fullscreen_hides_even_when_edge_is_armed() {
        assert!(should_hide(Mode::AutoHide, &Inputs { fullscreen: true, edge_armed: true, ..i() }));
        assert!(!should_hide(Mode::AutoHide, &Inputs { fullscreen: true, interacting: true, ..i() }));
    }

    #[test]
    fn smart_mode_stays_hidden_in_fullscreen_even_when_above_fullscreen_is_enabled() {
        // Regression test: YouTube fullscreen with Smart (AutoHide) + above_fullscreen=true
        // must stay hidden until the user actively touches/arms the screen edge.
        let fs_smart = Inputs {
            overlapped: true,
            fullscreen: true,
            above_fullscreen: true,
            ..i()
        };
        assert!(should_hide(Mode::AutoHide, &fs_smart));
        assert!(should_hide(Mode::OnDemand, &fs_smart));
        // Summoning at screen edge is permitted when above_fullscreen=true:
        assert!(!should_hide(Mode::AutoHide, &Inputs { edge_armed: true, ..fs_smart }));
        // Always/Fixed mode stays visible above fullscreen when above_fullscreen=true:
        assert!(!should_hide(Mode::Always, &fs_smart));
        // Edge strip visibility matches above_fullscreen policy:
        assert!(!should_show_edge_strip(true, false, false, false));
        assert!(should_show_edge_strip(true, true, false, false));
    }

    #[test]
    fn minimize_reveal_shows_surface_in_every_mode() {
        for mode in [Mode::Always, Mode::AutoHide, Mode::OnDemand] {
            assert!(!should_hide(mode, &Inputs { revealing: true, overlapped: true, fullscreen: true, ..i() }));
        }
    }

    #[test]
    fn legacy_mode_names_map_to_one_policy() {
        assert_eq!(Mode::parse("fixed"), Some(Mode::Always));
        assert_eq!(Mode::parse("smart"), Some(Mode::AutoHide));
        assert_eq!(Mode::parse("peek"), Some(Mode::OnDemand));
        assert_eq!(Mode::parse("???"), None);
    }
}

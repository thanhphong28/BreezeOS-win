use nacre_core::notch::mascot::{
    render_eye_cozy, render_eye_dewdrop, render_eye_happy, render_eye_heart, render_eye_star,
    render_spirit_body, render_star_crown, render_wind_ribbon, render_wind_wing, routine, EyeShape,
    Mood, CROWN_BASE_Y_DP, EYE_GAP_HALF_DP, EYE_Y_DP, WING_ANCHOR_X_DP, WING_ANCHOR_Y_DP,
};
use nacre_ui::gfx::Gfx;
use windows::Foundation::TimeSpan;
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionColorGradientStop, CompositionDrawingSurface, CompositionEasingFunction,
    CompositionObject, CompositionStretch, Compositor, ContainerVisual, SpriteVisual,
};
use windows_core::{Interface, Result, HSTRING};
use windows_numerics::{Vector2, Vector3};

const BLUSH_X_DP: f32 = 9.4;
const BLUSH_Y_DP: f32 = 4.9;
const BLUSH_W_DP: f32 = 7.4;
const BLUSH_H_DP: f32 = 4.4;

struct WingRig {
    root: ContainerVisual,
    sprite: SpriteVisual,
}

struct EyeRig {
    root: ContainerVisual,
    sprites: [SpriteVisual; 5],
}

pub struct MascotLayer {
    comp: Compositor,
    glow_root: ContainerVisual,
    backdrop: SpriteVisual,
    aura: SpriteVisual,
    aura_s0: CompositionColorGradientStop,
    aura_s1: CompositionColorGradientStop,
    ribbon_a: SpriteVisual,
    ribbon_b: SpriteVisual,
    rim: SpriteVisual,
    rim_mid: CompositionColorGradientStop,
    anchor: ContainerVisual,
    track_rig: ContainerVisual,
    head: ContainerVisual,
    wing_l: WingRig,
    wing_r: WingRig,
    body_sprite: SpriteVisual,
    crown_track: ContainerVisual,
    crown_holder: ContainerVisual,
    crown_sprite: SpriteVisual,
    gaze_track: ContainerVisual,
    gaze_rig: ContainerVisual,
    blush_root: ContainerVisual,
    blushes: [SpriteVisual; 2],
    left: EyeRig,
    right: EyeRig,
    ribbon_size: (f32, f32),
    _surfaces: Vec<CompositionDrawingSurface>,
    active: bool,
}

fn dur(ms: u32) -> TimeSpan {
    TimeSpan { Duration: ms as i64 * 10_000 }
}

fn argb(a: u8, r: u8, g: u8, b: u8) -> Color {
    Color { A: a, R: r, G: g, B: b }
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * k).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * k).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * k).round() as u8,
    ]
}

impl MascotLayer {
    pub fn new(comp: &Compositor, gfx: &Gfx, depth: &ContainerVisual, dpi: f32) -> Result<Self> {
        let glow_root = comp.CreateContainerVisual()?;
        glow_root.SetOpacity(0.0)?;
        depth.Children()?.InsertAtTop(&glow_root)?;

        // Deep velvet midnight-sapphire sanctuary inside the Notch
        let backdrop = comp.CreateSpriteVisual()?;
        let visor_brush = comp.CreateLinearGradientBrush()?;
        visor_brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        visor_brush.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        visor_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(238, 4, 8, 17))?)?;
        visor_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(228, 8, 20, 38))?)?;
        backdrop.SetBrush(&visor_brush)?;
        glow_root.Children()?.InsertAtTop(&backdrop)?;

        // Soft Celestial-Cyan + Theme-Accent atmospheric aura behind Zephyr
        let aura = comp.CreateSpriteVisual()?;
        let aura_brush = comp.CreateRadialGradientBrush()?;
        let aura_s0 = comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(122, 56, 218, 246))?;
        let aura_s1 = comp.CreateColorGradientStopWithOffsetAndColor(0.55, argb(44, 48, 168, 238))?;
        let aura_s2 = comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(0, 24, 110, 210))?;
        aura_brush.ColorStops()?.Append(&aura_s0)?;
        aura_brush.ColorStops()?.Append(&aura_s1)?;
        aura_brush.ColorStops()?.Append(&aura_s2)?;
        aura.SetBrush(&aura_brush)?;
        glow_root.Children()?.InsertAtTop(&aura)?;

        // Dual parallax gossamer S-curve wind ribbons + twinkling starlight motes
        let ribbon_a = comp.CreateSpriteVisual()?;
        ribbon_a.SetOpacity(0.0)?;
        glow_root.Children()?.InsertAtTop(&ribbon_a)?;

        let ribbon_b = comp.CreateSpriteVisual()?;
        ribbon_b.SetOpacity(0.0)?;
        glow_root.Children()?.InsertAtTop(&ribbon_b)?;

        // Iridescent Nacre bottom glass rim highlight
        let rim = comp.CreateSpriteVisual()?;
        let rim_brush = comp.CreateLinearGradientBrush()?;
        rim_brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        rim_brush.SetEndPoint(Vector2 { X: 1.0, Y: 0.0 })?;
        rim_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(0, 72, 224, 248))?)?;
        let rim_mid = comp.CreateColorGradientStopWithOffsetAndColor(0.50, argb(115, 164, 244, 255))?;
        rim_brush.ColorStops()?.Append(&rim_mid)?;
        rim_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(0, 182, 168, 255))?)?;
        rim.SetBrush(&rim_brush)?;
        glow_root.Children()?.InsertAtTop(&rim)?;

        // Character Rig Hierarchy:
        // anchor (notch center) -> track_rig (live cursor spring) -> head (body motion + squash/stretch)
        let anchor = comp.CreateContainerVisual()?;
        depth.Children()?.InsertAtTop(&anchor)?;

        let track_rig = comp.CreateContainerVisual()?;
        anchor.Children()?.InsertAtTop(&track_rig)?;

        let head = comp.CreateContainerVisual()?;
        head.SetOpacity(0.0)?;
        head.SetCenterPoint(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;
        track_rig.Children()?.InsertAtTop(&head)?;

        // 1. Left & Right Translucent Wind-Wings (behind spirit body, pivoted at shoulders)
        let make_wing = || -> Result<WingRig> {
            let root = comp.CreateContainerVisual()?;
            root.SetCenterPoint(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;
            let sprite = comp.CreateSpriteVisual()?;
            root.Children()?.InsertAtTop(&sprite)?;
            head.Children()?.InsertAtTop(&root)?;
            Ok(WingRig { root, sprite })
        };
        let wing_l = make_wing()?;
        let wing_r = make_wing()?;

        // 2. Sculpted Liquid-Glass Wind Spirit Body
        let body_sprite = comp.CreateSpriteVisual()?;
        head.Children()?.InsertAtTop(&body_sprite)?;

        // 3. Floating Celestial 4-Point BreezeOS Star Crown (above forehead with spring lag)
        let crown_track = comp.CreateContainerVisual()?;
        head.Children()?.InsertAtTop(&crown_track)?;
        let crown_holder = comp.CreateContainerVisual()?;
        crown_holder.SetCenterPoint(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;
        crown_track.Children()?.InsertAtTop(&crown_holder)?;
        let crown_sprite = comp.CreateSpriteVisual()?;
        crown_holder.Children()?.InsertAtTop(&crown_sprite)?;

        // 4. 2.5D Inner Face Parallax Rig (Gaze + Blush + Dual Crisp Jewel Eyes)
        let gaze_track = comp.CreateContainerVisual()?;
        head.Children()?.InsertAtTop(&gaze_track)?;
        let gaze_rig = comp.CreateContainerVisual()?;
        gaze_track.Children()?.InsertAtTop(&gaze_rig)?;

        let blush_root = comp.CreateContainerVisual()?;
        blush_root.SetOpacity(0.0)?;
        gaze_rig.Children()?.InsertAtTop(&blush_root)?;
        let blush_brush = comp.CreateRadialGradientBrush()?;
        blush_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(195, 255, 134, 172))?)?;
        blush_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.58, argb(76, 255, 120, 184))?)?;
        blush_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(0, 255, 110, 190))?)?;
        let blush_l = comp.CreateSpriteVisual()?;
        let blush_r = comp.CreateSpriteVisual()?;
        blush_l.SetBrush(&blush_brush)?;
        blush_r.SetBrush(&blush_brush)?;
        blush_root.Children()?.InsertAtTop(&blush_l)?;
        blush_root.Children()?.InsertAtTop(&blush_r)?;

        let make_eye = || -> Result<EyeRig> {
            let root = comp.CreateContainerVisual()?;
            root.SetCenterPoint(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;
            let s0 = comp.CreateSpriteVisual()?;
            let s1 = comp.CreateSpriteVisual()?;
            let s2 = comp.CreateSpriteVisual()?;
            let s3 = comp.CreateSpriteVisual()?;
            let s4 = comp.CreateSpriteVisual()?;
            for s in [&s1, &s2, &s3, &s4] {
                s.SetOpacity(0.0)?;
            }
            for s in [&s0, &s1, &s2, &s3, &s4] {
                root.Children()?.InsertAtTop(s)?;
            }
            gaze_rig.Children()?.InsertAtTop(&root)?;
            Ok(EyeRig { root, sprites: [s0, s1, s2, s3, s4] })
        };
        let left = make_eye()?;
        let right = make_eye()?;

        let mut layer = Self {
            comp: comp.clone(),
            glow_root,
            backdrop,
            aura,
            aura_s0,
            aura_s1,
            ribbon_a,
            ribbon_b,
            rim,
            rim_mid,
            anchor,
            track_rig,
            head,
            wing_l,
            wing_r,
            body_sprite,
            crown_track,
            crown_holder,
            crown_sprite,
            gaze_track,
            gaze_rig,
            blush_root,
            blushes: [blush_l, blush_r],
            left,
            right,
            ribbon_size: (148.0, 26.0),
            _surfaces: Vec::new(),
            active: false,
        };
        layer.set_dpi(gfx, dpi);
        Ok(layer)
    }

    pub fn set_dpi(&mut self, gfx: &Gfx, dpi: f32) {
        let d = dpi.clamp(0.75, 4.0);
        let body_bmp = render_spirit_body(d);
        let wl_bmp = render_wind_wing(d, true);
        let wr_bmp = render_wind_wing(d, false);
        let crown_bmp = render_star_crown(d);
        let rib_a_bmp = render_wind_ribbon(d, false);
        let rib_b_bmp = render_wind_ribbon(d, true);
        let eye_bmps = [
            render_eye_dewdrop(d),
            render_eye_happy(d),
            render_eye_star(d),
            render_eye_heart(d),
            render_eye_cozy(d),
        ];

        let mut kept = Vec::with_capacity(11);
        let mut upload = |bmp: &nacre_core::notch::mascot::MascotBitmap| -> Option<windows::UI::Composition::CompositionSurfaceBrush> {
            let surf = gfx.surface_from_bgra(bmp.w, bmp.h, &bmp.bgra).ok()?;
            let br = self.comp.CreateSurfaceBrushWithSurface(&surf).ok()?;
            let _ = br.SetStretch(CompositionStretch::None);
            kept.push(surf);
            Some(br)
        };

        if let Some(br) = upload(&body_bmp) {
            let _ = self.body_sprite.SetBrush(&br);
        }
        if let Some(br) = upload(&wl_bmp) {
            let _ = self.wing_l.sprite.SetBrush(&br);
        }
        if let Some(br) = upload(&wr_bmp) {
            let _ = self.wing_r.sprite.SetBrush(&br);
        }
        if let Some(br) = upload(&crown_bmp) {
            let _ = self.crown_sprite.SetBrush(&br);
        }
        if let Some(br) = upload(&rib_a_bmp) {
            let _ = self.ribbon_a.SetBrush(&br);
        }
        if let Some(br) = upload(&rib_b_bmp) {
            let _ = self.ribbon_b.SetBrush(&br);
        }
        for (idx, ebmp) in eye_bmps.iter().enumerate() {
            if let Some(br) = upload(ebmp) {
                let _ = self.left.sprites[idx].SetBrush(&br);
                let _ = self.right.sprites[idx].SetBrush(&br);
            }
        }
        self._surfaces = kept;

        // Exact anatomical placement & shoulder/crown/eye pivots
        let (bw, bh) = (body_bmp.w as f32, body_bmp.h as f32);
        let _ = self.body_sprite.SetSize(Vector2 { X: bw, Y: bh });
        let _ = self.body_sprite.SetOffset(Vector3 { X: -bw * 0.5, Y: -bh * 0.52, Z: 0.0 });

        let (ww, wh) = (wl_bmp.w as f32, wl_bmp.h as f32);
        let pivot_inset = 4.5 * d;
        let pivot_y = wh * 0.58;
        let _ = self.wing_l.root.SetOffset(Vector3 {
            X: -WING_ANCHOR_X_DP * d,
            Y: WING_ANCHOR_Y_DP * d,
            Z: 0.0,
        });
        let _ = self.wing_l.sprite.SetSize(Vector2 { X: ww, Y: wh });
        let _ = self.wing_l.sprite.SetOffset(Vector3 {
            X: -(ww - pivot_inset),
            Y: -pivot_y,
            Z: 0.0,
        });

        let _ = self.wing_r.root.SetOffset(Vector3 {
            X: WING_ANCHOR_X_DP * d,
            Y: WING_ANCHOR_Y_DP * d,
            Z: 0.0,
        });
        let _ = self.wing_r.sprite.SetSize(Vector2 { X: ww, Y: wh });
        let _ = self.wing_r.sprite.SetOffset(Vector3 {
            X: -pivot_inset,
            Y: -pivot_y,
            Z: 0.0,
        });

        let (cw, ch) = (crown_bmp.w as f32, crown_bmp.h as f32);
        let _ = self.crown_track.SetOffset(Vector3 { X: 0.0, Y: CROWN_BASE_Y_DP * d, Z: 0.0 });
        let _ = self.crown_sprite.SetSize(Vector2 { X: cw, Y: ch });
        let _ = self.crown_sprite.SetOffset(Vector3 { X: -cw * 0.5, Y: -ch * 0.5, Z: 0.0 });

        let (ew, eh) = (eye_bmps[0].w as f32, eye_bmps[0].h as f32);
        for (side, eye) in [(-1.0f32, &self.left), (1.0f32, &self.right)] {
            let _ = eye.root.SetOffset(Vector3 {
                X: side * EYE_GAP_HALF_DP * d,
                Y: EYE_Y_DP * d,
                Z: 0.0,
            });
            for sp in &eye.sprites {
                let _ = sp.SetSize(Vector2 { X: ew, Y: eh });
                let _ = sp.SetOffset(Vector3 { X: -ew * 0.5, Y: -eh * 0.5, Z: 0.0 });
            }
        }

        let (blw, blh) = (BLUSH_W_DP * d, BLUSH_H_DP * d);
        for (side, b) in [(-1.0f32, &self.blushes[0]), (1.0f32, &self.blushes[1])] {
            let _ = b.SetSize(Vector2 { X: blw, Y: blh });
            let _ = b.SetOffset(Vector3 {
                X: side * BLUSH_X_DP * d - blw * 0.5,
                Y: BLUSH_Y_DP * d - blh * 0.5,
                Z: 0.0,
            });
        }

        let (rw, rh) = (rib_a_bmp.w as f32, rib_a_bmp.h as f32);
        self.ribbon_size = (rw, rh);
        let _ = self.ribbon_a.SetSize(Vector2 { X: rw, Y: rh });
        let _ = self.ribbon_b.SetSize(Vector2 { X: rw, Y: rh });
    }

    pub fn layout(&self, x0: f32, w: f32, h: f32, over: f32, dpi: f32, springy: Option<(f32, u32)>) {
        let _ = self.backdrop.SetOffset(Vector3 { X: x0, Y: -over, Z: 0.0 });
        let _ = self.backdrop.SetSize(Vector2 { X: w, Y: h + over });

        let aura_w = w * 0.88;
        let aura_h = (h * 1.65).max(52.0);
        let _ = self.aura.SetSize(Vector2 { X: aura_w, Y: aura_h });
        let _ = self.aura.SetOffset(Vector3 {
            X: x0 + (w - aura_w) * 0.5,
            Y: h * 0.56 - aura_h * 0.5,
            Z: 0.0,
        });

        let (_, rh) = self.ribbon_size;
        let ry_a = h * 0.54 - rh * 0.5;
        let ry_b = h * 0.44 - rh * 0.5;
        let _ = self.ribbon_a.SetOffset(Vector3 { X: x0 + (w - self.ribbon_size.0) * 0.5, Y: ry_a, Z: 0.0 });
        let _ = self.ribbon_b.SetOffset(Vector3 { X: x0 + (w - self.ribbon_size.0) * 0.5, Y: ry_b, Z: 0.0 });

        let rim_h = (1.5 * dpi).clamp(1.0, 2.5);
        let _ = self.rim.SetSize(Vector2 { X: w * 0.76, Y: rim_h });
        let _ = self.rim.SetOffset(Vector3 { X: x0 + w * 0.12, Y: h - rim_h, Z: 0.0 });

        // Slight downward center (`0.56 * h`) gives generous headroom for the floating 4-point Star Crown!
        let cx = x0 + w * 0.5;
        let cy = h * 0.56;
        match springy {
            Some((ratio, period)) => {
                if let Ok(obj) = self.anchor.cast::<CompositionObject>() {
                    super::spring(&self.comp, &obj, "Offset.X", cx, ratio, period);
                    super::spring(&self.comp, &obj, "Offset.Y", cy, ratio, period);
                }
            }
            None => {
                let _ = self.anchor.SetOffset(Vector3 { X: cx, Y: cy, Z: 0.0 });
            }
        }
    }

    pub fn track_cursor(&self, gx: f32, gy: f32, dpi: f32) {
        if !self.active {
            return;
        }
        let d = dpi.clamp(0.75, 4.0);
        if let Ok(tr) = self.track_rig.cast::<CompositionObject>() {
            super::spring(&self.comp, &tr, "Offset.X", gx * 7.2 * d, 0.78, 120);
            super::spring(&self.comp, &tr, "Offset.Y", gy * 1.5 * d, 0.78, 120);
        }
        if let Ok(gt) = self.gaze_track.cast::<CompositionObject>() {
            super::spring(&self.comp, &gt, "Offset.X", gx * 2.6 * d, 0.72, 95);
            super::spring(&self.comp, &gt, "Offset.Y", gy * 1.6 * d, 0.72, 95);
        }
        if let Ok(ct) = self.crown_track.cast::<CompositionObject>() {
            super::spring(&self.comp, &ct, "Offset.X", -gx * 2.0 * d, 0.58, 145);
        }
    }

    pub fn play(&mut self, mood: Mood, dpi: f32, x0: f32, w: f32, reduce_motion: bool, accent: [u8; 3]) {
        if self.active {
            self.stop();
        }
        self.active = true;
        let d = dpi.clamp(0.75, 4.0);
        let r = routine(mood, reduce_motion);
        let total = dur(r.duration_ms);

        // Harmonize Zephyr's Celestial-Cyan aura subtly (32%) with the user's BreezeOS accent color
        let tint_core = mix_rgb([56, 220, 248], accent, 0.32);
        let tint_mid = mix_rgb([44, 168, 238], accent, 0.35);
        let tint_rim = mix_rgb([156, 242, 255], accent, 0.28);
        let _ = self.aura_s0.SetColor(argb(126, tint_core[0], tint_core[1], tint_core[2]));
        let _ = self.aura_s1.SetColor(argb(46, tint_mid[0], tint_mid[1], tint_mid[2]));
        let _ = self.rim_mid.SetColor(argb(118, tint_rim[0], tint_rim[1], tint_rim[2]));

        let rib_base_x = x0 + (w - self.ribbon_size.0) * 0.5;

        let go = || -> Result<()> {
            let velvet: CompositionEasingFunction = self
                .comp
                .CreateCubicBezierEasingFunction(Vector2 { X: 0.33, Y: 0.0 }, Vector2 { X: 0.20, Y: 1.0 })?
                .cast()?;
            let elastic: CompositionEasingFunction = self
                .comp
                .CreateCubicBezierEasingFunction(Vector2 { X: 0.22, Y: 1.22 }, Vector2 { X: 0.32, Y: 1.0 })?
                .cast()?;
            let linear: CompositionEasingFunction = self.comp.CreateLinearEasingFunction()?.cast()?;

            let scalar_anim = |track: &[(f32, f32)], mult: f32, ease: &CompositionEasingFunction| -> Result<_> {
                let a = self.comp.CreateScalarKeyFrameAnimation()?;
                for &(t, v) in track {
                    if t == 0.0 {
                        a.InsertKeyFrame(0.0, v * mult)?;
                    } else {
                        a.InsertKeyFrameWithEasingFunction(t, v * mult, ease)?;
                    }
                }
                a.SetDuration(total)?;
                Ok(a)
            };

            let vec3_scale_1d = |track: &[(f32, f32)], ease: &CompositionEasingFunction| -> Result<_> {
                let sc = self.comp.CreateVector3KeyFrameAnimation()?;
                for &(t, s) in track {
                    let v = Vector3 { X: s, Y: s, Z: 1.0 };
                    if t == 0.0 {
                        sc.InsertKeyFrame(0.0, v)?;
                    } else {
                        sc.InsertKeyFrameWithEasingFunction(t, v, ease)?;
                    }
                }
                sc.SetDuration(total)?;
                Ok(sc)
            };

            let vec3_scale_2d = |track: &[(f32, f32, f32)], ease: &CompositionEasingFunction| -> Result<_> {
                let sc = self.comp.CreateVector3KeyFrameAnimation()?;
                for &(t, sx, sy) in track {
                    let v = Vector3 { X: sx, Y: sy, Z: 1.0 };
                    if t == 0.0 {
                        sc.InsertKeyFrame(0.0, v)?;
                    } else {
                        sc.InsertKeyFrameWithEasingFunction(t, v, ease)?;
                    }
                }
                sc.SetDuration(total)?;
                Ok(sc)
            };

            let animate_eye_swaps = |eye: &EyeRig, swaps: &[(f32, EyeShape)]| -> Result<()> {
                let initial = swaps.first().map(|s| s.1).unwrap_or(EyeShape::Dewdrop);
                for (idx, shape) in EyeShape::ALL.into_iter().enumerate() {
                    let obj: CompositionObject = eye.sprites[idx].cast()?;
                    let anim = self.comp.CreateScalarKeyFrameAnimation()?;
                    let mut cur = if shape == initial { 1.0f32 } else { 0.0f32 };
                    anim.InsertKeyFrame(0.0, cur)?;
                    for &(t_sw, next_shape) in swaps.iter().skip(1) {
                        let next_v = if shape == next_shape { 1.0f32 } else { 0.0f32 };
                        if (next_v - cur).abs() > 0.5 {
                            let t0 = (t_sw - 0.002).clamp(0.001, 0.996);
                            let t1 = (t_sw + 0.002).clamp(t0 + 0.001, 0.999);
                            anim.InsertKeyFrameWithEasingFunction(t0, cur, &linear)?;
                            anim.InsertKeyFrameWithEasingFunction(t1, next_v, &linear)?;
                            cur = next_v;
                        }
                    }
                    anim.InsertKeyFrameWithEasingFunction(1.0, cur, &linear)?;
                    anim.SetDuration(total)?;
                    obj.StartAnimation(&HSTRING::from("Opacity"), &anim)?;
                }
                Ok(())
            };

            let head_obj: CompositionObject = self.head.cast()?;
            let glow_obj: CompositionObject = self.glow_root.cast()?;
            let wl_obj: CompositionObject = self.wing_l.root.cast()?;
            let wr_obj: CompositionObject = self.wing_r.root.cast()?;
            let crown_obj: CompositionObject = self.crown_holder.cast()?;
            let gaze_obj: CompositionObject = self.gaze_rig.cast()?;
            let blush_obj: CompositionObject = self.blush_root.cast()?;
            let le_obj: CompositionObject = self.left.root.cast()?;
            let re_obj: CompositionObject = self.right.root.cast()?;
            let ra_obj: CompositionObject = self.ribbon_a.cast()?;
            let rb_obj: CompositionObject = self.ribbon_b.cast()?;

            // Spirit Body & Atmosphere
            head_obj.StartAnimation(&HSTRING::from("Offset.X"), &scalar_anim(r.offset_x, d, &velvet)?)?;
            head_obj.StartAnimation(&HSTRING::from("Offset.Y"), &scalar_anim(r.offset_y, d, &elastic)?)?;
            head_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.head_tilt, 1.0, &velvet)?)?;
            head_obj.StartAnimation(&HSTRING::from("Scale"), &vec3_scale_2d(r.body_scale, &velvet)?)?;
            head_obj.StartAnimation(&HSTRING::from("Opacity"), &scalar_anim(r.opacity, 1.0, &velvet)?)?;
            glow_obj.StartAnimation(&HSTRING::from("Opacity"), &scalar_anim(r.glow, 1.0, &velvet)?)?;

            // Overlapping Wind-Wing Flaps
            wl_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.wing_l_deg, 1.0, &velvet)?)?;
            wr_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.wing_r_deg, 1.0, &velvet)?)?;

            // Floating 4-Point Star Crown Follow-Through & Spin
            crown_obj.StartAnimation(&HSTRING::from("Offset.X"), &scalar_anim(r.crown_x, d, &velvet)?)?;
            crown_obj.StartAnimation(&HSTRING::from("Offset.Y"), &scalar_anim(r.crown_y, d, &velvet)?)?;
            crown_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.crown_spin, 1.0, &velvet)?)?;
            crown_obj.StartAnimation(&HSTRING::from("Scale"), &vec3_scale_1d(r.crown_scale, &elastic)?)?;

            // 2.5D Inner Face Gaze + Peach Blush + Blink-Apex Crisp Eye Swaps
            gaze_obj.StartAnimation(&HSTRING::from("Offset.X"), &scalar_anim(r.gaze_x, d, &velvet)?)?;
            gaze_obj.StartAnimation(&HSTRING::from("Offset.Y"), &scalar_anim(r.gaze_y, d, &velvet)?)?;
            blush_obj.StartAnimation(&HSTRING::from("Opacity"), &scalar_anim(r.blush, 1.0, &velvet)?)?;

            le_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.left_tilt, 1.0, &velvet)?)?;
            re_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.right_tilt, 1.0, &velvet)?)?;
            le_obj.StartAnimation(&HSTRING::from("Scale"), &vec3_scale_2d(r.left_scale, &velvet)?)?;
            re_obj.StartAnimation(&HSTRING::from("Scale"), &vec3_scale_2d(r.right_scale, &velvet)?)?;
            animate_eye_swaps(&self.left, r.left_swaps)?;
            animate_eye_swaps(&self.right, r.right_swaps)?;

            // Flowing Parallax Wind Ribbons
            let rx_a = self.comp.CreateScalarKeyFrameAnimation()?;
            let ro_a = self.comp.CreateScalarKeyFrameAnimation()?;
            let rx_b = self.comp.CreateScalarKeyFrameAnimation()?;
            let ro_b = self.comp.CreateScalarKeyFrameAnimation()?;
            for &(t, frac_x, op) in r.ribbon_flow {
                let px_a = rib_base_x + frac_x * w;
                let px_b = rib_base_x - frac_x * w * 0.65 * r.wind_dir;
                let op_b = (op * 0.68).clamp(0.0, 1.0);
                if t == 0.0 {
                    rx_a.InsertKeyFrame(0.0, px_a)?;
                    ro_a.InsertKeyFrame(0.0, op)?;
                    rx_b.InsertKeyFrame(0.0, px_b)?;
                    ro_b.InsertKeyFrame(0.0, op_b)?;
                } else {
                    rx_a.InsertKeyFrameWithEasingFunction(t, px_a, &velvet)?;
                    ro_a.InsertKeyFrameWithEasingFunction(t, op, &velvet)?;
                    rx_b.InsertKeyFrameWithEasingFunction(t, px_b, &velvet)?;
                    ro_b.InsertKeyFrameWithEasingFunction(t, op_b, &velvet)?;
                }
            }
            for a in [&rx_a, &ro_a, &rx_b, &ro_b] {
                a.SetDuration(total)?;
            }
            ra_obj.StartAnimation(&HSTRING::from("Offset.X"), &rx_a)?;
            ra_obj.StartAnimation(&HSTRING::from("Opacity"), &ro_a)?;
            rb_obj.StartAnimation(&HSTRING::from("Offset.X"), &rx_b)?;
            rb_obj.StartAnimation(&HSTRING::from("Opacity"), &ro_b)?;
            Ok(())
        };
        let _ = go();
    }

    pub fn stop(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        let stop_props = |vis: &ContainerVisual, props: &[&str]| {
            if let Ok(o) = vis.cast::<CompositionObject>() {
                for p in props {
                    let _ = o.StopAnimation(&HSTRING::from(*p));
                }
            }
        };
        stop_props(&self.track_rig, &["Offset.X", "Offset.Y"]);
        stop_props(&self.head, &["Offset.X", "Offset.Y", "RotationAngleInDegrees", "Scale", "Opacity"]);
        stop_props(&self.glow_root, &["Opacity"]);
        stop_props(&self.wing_l.root, &["RotationAngleInDegrees"]);
        stop_props(&self.wing_r.root, &["RotationAngleInDegrees"]);
        stop_props(&self.crown_track, &["Offset.X"]);
        stop_props(&self.crown_holder, &["Offset.X", "Offset.Y", "RotationAngleInDegrees", "Scale"]);
        stop_props(&self.gaze_track, &["Offset.X", "Offset.Y"]);
        stop_props(&self.gaze_rig, &["Offset.X", "Offset.Y"]);
        stop_props(&self.blush_root, &["Opacity"]);

        for sp in [&self.ribbon_a, &self.ribbon_b] {
            if let Ok(o) = sp.cast::<CompositionObject>() {
                let _ = o.StopAnimation(&HSTRING::from("Offset.X"));
                let _ = o.StopAnimation(&HSTRING::from("Opacity"));
            }
            let _ = sp.SetOpacity(0.0);
        }

        for eye in [&self.left, &self.right] {
            stop_props(&eye.root, &["Scale", "RotationAngleInDegrees"]);
            let _ = eye.root.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
            let _ = eye.root.SetRotationAngleInDegrees(0.0);
            for (idx, sp) in eye.sprites.iter().enumerate() {
                if let Ok(o) = sp.cast::<CompositionObject>() {
                    let _ = o.StopAnimation(&HSTRING::from("Opacity"));
                }
                let _ = sp.SetOpacity(if idx == 0 { 1.0 } else { 0.0 });
            }
        }

        let _ = self.track_rig.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = self.head.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = self.head.SetRotationAngleInDegrees(0.0);
        let _ = self.head.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
        let _ = self.head.SetOpacity(0.0);
        let _ = self.wing_l.root.SetRotationAngleInDegrees(0.0);
        let _ = self.wing_r.root.SetRotationAngleInDegrees(0.0);
        let _ = self.crown_holder.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = self.crown_holder.SetRotationAngleInDegrees(0.0);
        let _ = self.crown_holder.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
        let _ = self.gaze_track.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = self.gaze_rig.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = self.glow_root.SetOpacity(0.0);
        let _ = self.blush_root.SetOpacity(0.0);
    }
}

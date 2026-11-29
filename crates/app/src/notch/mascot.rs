use nacre_core::notch::mascot::{
    render_eve_crescent, render_eve_heart, render_eve_oval, render_eve_star, routine, EyeShape,
    Mood, EYE_GAP_HALF_DP,
};
use nacre_ui::gfx::Gfx;
use windows::Foundation::TimeSpan;
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionDrawingSurface, CompositionEasingFunction, CompositionObject, CompositionStretch,
    Compositor, ContainerVisual, SpriteVisual,
};
use windows_core::{Interface, Result, HSTRING};
use windows_numerics::{Vector2, Vector3};

const HALO_W_DP: f32 = 50.0;
const HALO_H_DP: f32 = 36.0;
const BLUSH_X_DP: f32 = 24.5;
const BLUSH_Y_DP: f32 = 8.5;
const BLUSH_W_DP: f32 = 18.0;
const BLUSH_H_DP: f32 = 11.0;
const SCAN_BEAM_W_DP: f32 = 38.0;

struct EyeRig {
    root: ContainerVisual,
    halo: SpriteVisual,
    oval: SpriteVisual,
    crescent: SpriteVisual,
    heart: SpriteVisual,
    star: SpriteVisual,
}

impl EyeRig {
    fn alt_sprite(&self, shape: EyeShape) -> &SpriteVisual {
        match shape {
            EyeShape::Crescent => &self.crescent,
            EyeShape::Heart => &self.heart,
            EyeShape::Star => &self.star,
        }
    }
}

pub struct MascotLayer {
    comp: Compositor,
    glow_root: ContainerVisual,
    backdrop: SpriteVisual,
    aura: SpriteVisual,
    scan_beam: SpriteVisual,
    rim: SpriteVisual,
    anchor: ContainerVisual,
    head: ContainerVisual,
    blush_root: ContainerVisual,
    blushes: [SpriteVisual; 2],
    left: EyeRig,
    right: EyeRig,
    _surfaces: Option<[CompositionDrawingSurface; 4]>,
    active: bool,
}

fn dur(ms: u32) -> TimeSpan {
    TimeSpan { Duration: ms as i64 * 10_000 }
}

fn argb(a: u8, r: u8, g: u8, b: u8) -> Color {
    Color { A: a, R: r, G: g, B: b }
}

impl MascotLayer {
    pub fn new(comp: &Compositor, gfx: &Gfx, depth: &ContainerVisual, dpi: f32) -> Result<Self> {
        let glow_root = comp.CreateContainerVisual()?;
        glow_root.SetOpacity(0.0)?;
        depth.Children()?.InsertAtTop(&glow_root)?;

        // Glossy deep obsidian visor interior (like EVE's black glass face visor in WALL-E).
        let backdrop = comp.CreateSpriteVisual()?;
        let visor_brush = comp.CreateLinearGradientBrush()?;
        visor_brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        visor_brush.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        visor_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(246, 5, 7, 12))?)?;
        visor_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(238, 7, 12, 22))?)?;
        backdrop.SetBrush(&visor_brush)?;
        glow_root.Children()?.InsertAtTop(&backdrop)?;

        // Subtle monochrome cryo-blue optical aura behind EVE's enlarged eyes.
        let aura = comp.CreateSpriteVisual()?;
        let aura_brush = comp.CreateRadialGradientBrush()?;
        aura_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(128, 8, 136, 255))?)?;
        aura_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.54, argb(50, 6, 94, 232))?)?;
        aura_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(0, 4, 64, 200))?)?;
        aura.SetBrush(&aura_brush)?;
        glow_root.Children()?.InsertAtTop(&aura)?;

        // EVE's cyan optical scanner curtain (sweeps horizontally during Mood::Scan).
        let scan_beam = comp.CreateSpriteVisual()?;
        scan_beam.SetOpacity(0.0)?;
        let scan_brush = comp.CreateLinearGradientBrush()?;
        scan_brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        scan_brush.SetEndPoint(Vector2 { X: 1.0, Y: 0.0 })?;
        scan_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(0, 20, 180, 255))?)?;
        scan_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.35, argb(110, 36, 198, 255))?)?;
        scan_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.50, argb(205, 180, 246, 255))?)?;
        scan_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.65, argb(110, 36, 198, 255))?)?;
        scan_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(0, 20, 180, 255))?)?;
        scan_beam.SetBrush(&scan_brush)?;
        glow_root.Children()?.InsertAtTop(&scan_beam)?;

        // Crisp subtle cryo-cyan glass visor bottom specular rim.
        let rim = comp.CreateSpriteVisual()?;
        let rim_brush = comp.CreateLinearGradientBrush()?;
        rim_brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        rim_brush.SetEndPoint(Vector2 { X: 1.0, Y: 0.0 })?;
        rim_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(0, 40, 175, 255))?)?;
        rim_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.50, argb(88, 90, 214, 255))?)?;
        rim_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(0, 40, 175, 255))?)?;
        rim.SetBrush(&rim_brush)?;
        glow_root.Children()?.InsertAtTop(&rim)?;

        // Eye rig hierarchy: anchor (tracks notch center) -> head (gaze/float/tilt/opacity).
        let anchor = comp.CreateContainerVisual()?;
        depth.Children()?.InsertAtTop(&anchor)?;
        let head = comp.CreateContainerVisual()?;
        head.SetOpacity(0.0)?;
        head.SetCenterPoint(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;
        anchor.Children()?.InsertAtTop(&head)?;

        // Soft rosy-violet digital cheek blush beneath EVE's eyes for cute moods (Love, Shy, Giggle, Wink).
        let blush_root = comp.CreateContainerVisual()?;
        blush_root.SetOpacity(0.0)?;
        head.Children()?.InsertAtTop(&blush_root)?;
        let blush_brush = comp.CreateRadialGradientBrush()?;
        blush_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(170, 255, 118, 192))?)?;
        blush_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.55, argb(68, 210, 96, 225))?)?;
        blush_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(0, 160, 80, 255))?)?;
        let blush_l = comp.CreateSpriteVisual()?;
        let blush_r = comp.CreateSpriteVisual()?;
        blush_l.SetBrush(&blush_brush)?;
        blush_r.SetBrush(&blush_brush)?;
        blush_root.Children()?.InsertAtTop(&blush_l)?;
        blush_root.Children()?.InsertAtTop(&blush_r)?;

        // Shared soft sapphire-cyan optical bloom behind each eye.
        let halo_brush = comp.CreateRadialGradientBrush()?;
        halo_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(150, 28, 176, 255))?)?;
        halo_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.48, argb(62, 14, 122, 245))?)?;
        halo_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(0, 8, 84, 220))?)?;

        let make_eye = || -> Result<EyeRig> {
            let root = comp.CreateContainerVisual()?;
            root.SetCenterPoint(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;

            let halo = comp.CreateSpriteVisual()?;
            halo.SetBrush(&halo_brush)?;
            root.Children()?.InsertAtTop(&halo)?;

            let oval = comp.CreateSpriteVisual()?;
            root.Children()?.InsertAtTop(&oval)?;

            let crescent = comp.CreateSpriteVisual()?;
            crescent.SetOpacity(0.0)?;
            root.Children()?.InsertAtTop(&crescent)?;

            let heart = comp.CreateSpriteVisual()?;
            heart.SetOpacity(0.0)?;
            root.Children()?.InsertAtTop(&heart)?;

            let star = comp.CreateSpriteVisual()?;
            star.SetOpacity(0.0)?;
            root.Children()?.InsertAtTop(&star)?;

            head.Children()?.InsertAtTop(&root)?;
            Ok(EyeRig { root, halo, oval, crescent, heart, star })
        };

        let left = make_eye()?;
        let right = make_eye()?;

        let mut layer = Self {
            comp: comp.clone(),
            glow_root,
            backdrop,
            aura,
            scan_beam,
            rim,
            anchor,
            head,
            blush_root,
            blushes: [blush_l, blush_r],
            left,
            right,
            _surfaces: None,
            active: false,
        };
        layer.set_dpi(gfx, dpi);
        Ok(layer)
    }

    pub fn set_dpi(&mut self, gfx: &Gfx, dpi: f32) {
        let oval_bmp = render_eve_oval(dpi);
        let cres_bmp = render_eve_crescent(dpi);
        let heart_bmp = render_eve_heart(dpi);
        let star_bmp = render_eve_star(dpi);

        if let (Ok(s_oval), Ok(s_cres), Ok(s_heart), Ok(s_star)) = (
            gfx.surface_from_bgra(oval_bmp.w, oval_bmp.h, &oval_bmp.bgra),
            gfx.surface_from_bgra(cres_bmp.w, cres_bmp.h, &cres_bmp.bgra),
            gfx.surface_from_bgra(heart_bmp.w, heart_bmp.h, &heart_bmp.bgra),
            gfx.surface_from_bgra(star_bmp.w, star_bmp.h, &star_bmp.bgra),
        ) {
            if let (Ok(b_oval), Ok(b_cres), Ok(b_heart), Ok(b_star)) = (
                self.comp.CreateSurfaceBrushWithSurface(&s_oval),
                self.comp.CreateSurfaceBrushWithSurface(&s_cres),
                self.comp.CreateSurfaceBrushWithSurface(&s_heart),
                self.comp.CreateSurfaceBrushWithSurface(&s_star),
            ) {
                for br in [&b_oval, &b_cres, &b_heart, &b_star] {
                    let _ = br.SetStretch(CompositionStretch::None);
                }
                for eye in [&self.left, &self.right] {
                    let _ = eye.oval.SetBrush(&b_oval);
                    let _ = eye.crescent.SetBrush(&b_cres);
                    let _ = eye.heart.SetBrush(&b_heart);
                    let _ = eye.star.SetBrush(&b_star);
                }
            }
            self._surfaces = Some([s_oval, s_cres, s_heart, s_star]);
        }

        let (tw, th) = (oval_bmp.w as f32, oval_bmp.h as f32);
        let (hw, hh) = (HALO_W_DP * dpi, HALO_H_DP * dpi);
        for (side, eye) in [(-1.0f32, &self.left), (1.0f32, &self.right)] {
            let _ = eye.root.SetOffset(Vector3 {
                X: side * EYE_GAP_HALF_DP * dpi,
                Y: 0.0,
                Z: 0.0,
            });
            let _ = eye.halo.SetSize(Vector2 { X: hw, Y: hh });
            let _ = eye.halo.SetOffset(Vector3 { X: -hw * 0.5, Y: -hh * 0.5, Z: 0.0 });
            for sp in [&eye.oval, &eye.crescent, &eye.heart, &eye.star] {
                let _ = sp.SetSize(Vector2 { X: tw, Y: th });
                let _ = sp.SetOffset(Vector3 { X: -tw * 0.5, Y: -th * 0.5, Z: 0.0 });
            }
        }

        let (bw, bh) = (BLUSH_W_DP * dpi, BLUSH_H_DP * dpi);
        for (side, b) in [(-1.0f32, &self.blushes[0]), (1.0f32, &self.blushes[1])] {
            let _ = b.SetSize(Vector2 { X: bw, Y: bh });
            let _ = b.SetOffset(Vector3 {
                X: side * BLUSH_X_DP * dpi - bw * 0.5,
                Y: BLUSH_Y_DP * dpi - bh * 0.5,
                Z: 0.0,
            });
        }
    }

    pub fn layout(&self, x0: f32, w: f32, h: f32, over: f32, dpi: f32, springy: Option<(f32, u32)>) {
        let _ = self.backdrop.SetOffset(Vector3 { X: x0, Y: -over, Z: 0.0 });
        let _ = self.backdrop.SetSize(Vector2 { X: w, Y: h + over });

        let aura_w = w * 0.90;
        let aura_h = (h * 1.55).max(48.0);
        let _ = self.aura.SetSize(Vector2 { X: aura_w, Y: aura_h });
        let _ = self.aura.SetOffset(Vector3 {
            X: x0 + (w - aura_w) * 0.5,
            Y: h * 0.58 - aura_h * 0.5,
            Z: 0.0,
        });

        let beam_w = (SCAN_BEAM_W_DP * dpi).max(22.0);
        let _ = self.scan_beam.SetSize(Vector2 { X: beam_w, Y: h + over });
        let _ = self.scan_beam.SetOffset(Vector3 {
            X: x0 + w * 0.5 - beam_w * 0.5,
            Y: -over,
            Z: 0.0,
        });

        let rim_h = (1.5 * dpi).clamp(1.0, 2.5);
        let _ = self.rim.SetSize(Vector2 { X: w * 0.78, Y: rim_h });
        let _ = self.rim.SetOffset(Vector3 { X: x0 + w * 0.11, Y: h - rim_h, Z: 0.0 });

        let cx = x0 + w * 0.5;
        let cy = h * 0.51;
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

    pub fn play(&mut self, mood: Mood, dpi: f32, x0: f32, w: f32, reduce_motion: bool) {
        // Reset any previous secondary eye sprites cleanly before starting the new routine.
        if self.active {
            self.stop();
        }
        self.active = true;
        let r = routine(mood, reduce_motion);
        let total = dur(r.duration_ms);
        let beam_w = (SCAN_BEAM_W_DP * dpi).max(22.0);
        let beam_center_x = x0 + w * 0.5 - beam_w * 0.5;

        let go = || -> Result<()> {
            let smooth: CompositionEasingFunction = self
                .comp
                .CreateCubicBezierEasingFunction(Vector2 { X: 0.28, Y: 0.0 }, Vector2 { X: 0.18, Y: 1.0 })?
                .cast()?;
            let snappy: CompositionEasingFunction = self
                .comp
                .CreateCubicBezierEasingFunction(Vector2 { X: 0.22, Y: 1.25 }, Vector2 { X: 0.32, Y: 1.0 })?
                .cast()?;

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

            let inv_scalar_anim = |track: &[(f32, f32)], ease: &CompositionEasingFunction| -> Result<_> {
                let a = self.comp.CreateScalarKeyFrameAnimation()?;
                for &(t, v) in track {
                    let iv = (1.0 - v).clamp(0.0, 1.0);
                    if t == 0.0 {
                        a.InsertKeyFrame(0.0, iv)?;
                    } else {
                        a.InsertKeyFrameWithEasingFunction(t, iv, ease)?;
                    }
                }
                a.SetDuration(total)?;
                Ok(a)
            };

            let scale_anim = |track: &[(f32, f32, f32)]| -> Result<_> {
                let sc = self.comp.CreateVector3KeyFrameAnimation()?;
                for &(t, sx, sy) in track {
                    let v = Vector3 { X: sx, Y: sy, Z: 1.0 };
                    if t == 0.0 {
                        sc.InsertKeyFrame(0.0, v)?;
                    } else {
                        sc.InsertKeyFrameWithEasingFunction(t, v, &smooth)?;
                    }
                }
                sc.SetDuration(total)?;
                Ok(sc)
            };

            let head_obj: CompositionObject = self.head.cast()?;
            let glow_obj: CompositionObject = self.glow_root.cast()?;
            let blush_obj: CompositionObject = self.blush_root.cast()?;
            let beam_obj: CompositionObject = self.scan_beam.cast()?;
            let l_root: CompositionObject = self.left.root.cast()?;
            let r_root: CompositionObject = self.right.root.cast()?;
            let l_oval: CompositionObject = self.left.oval.cast()?;
            let l_alt: CompositionObject = self.left.alt_sprite(r.alt_shape).cast()?;
            let r_oval: CompositionObject = self.right.oval.cast()?;
            let r_alt: CompositionObject = self.right.alt_sprite(r.alt_shape).cast()?;

            head_obj.StartAnimation(&HSTRING::from("Offset.X"), &scalar_anim(r.offset_x, dpi, &smooth)?)?;
            head_obj.StartAnimation(&HSTRING::from("Offset.Y"), &scalar_anim(r.offset_y, dpi, &snappy)?)?;
            head_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.head_tilt, 1.0, &smooth)?)?;
            head_obj.StartAnimation(&HSTRING::from("Opacity"), &scalar_anim(r.opacity, 1.0, &smooth)?)?;
            glow_obj.StartAnimation(&HSTRING::from("Opacity"), &scalar_anim(r.glow, 1.0, &smooth)?)?;
            blush_obj.StartAnimation(&HSTRING::from("Opacity"), &scalar_anim(r.blush, 1.0, &smooth)?)?;

            l_root.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.left_tilt, 1.0, &smooth)?)?;
            r_root.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.right_tilt, 1.0, &smooth)?)?;
            l_root.StartAnimation(&HSTRING::from("Scale"), &scale_anim(r.left_scale)?)?;
            r_root.StartAnimation(&HSTRING::from("Scale"), &scale_anim(r.right_scale)?)?;

            l_oval.StartAnimation(&HSTRING::from("Opacity"), &inv_scalar_anim(r.left_morph, &smooth)?)?;
            l_alt.StartAnimation(&HSTRING::from("Opacity"), &scalar_anim(r.left_morph, 1.0, &smooth)?)?;
            r_oval.StartAnimation(&HSTRING::from("Opacity"), &inv_scalar_anim(r.right_morph, &smooth)?)?;
            r_alt.StartAnimation(&HSTRING::from("Opacity"), &scalar_anim(r.right_morph, 1.0, &smooth)?)?;

            let bx = self.comp.CreateScalarKeyFrameAnimation()?;
            let bo = self.comp.CreateScalarKeyFrameAnimation()?;
            for &(t, frac_x, op) in r.scan {
                let px = beam_center_x + frac_x * w;
                if t == 0.0 {
                    bx.InsertKeyFrame(0.0, px)?;
                    bo.InsertKeyFrame(0.0, op)?;
                } else {
                    bx.InsertKeyFrameWithEasingFunction(t, px, &smooth)?;
                    bo.InsertKeyFrameWithEasingFunction(t, op, &smooth)?;
                }
            }
            bx.SetDuration(total)?;
            bo.SetDuration(total)?;
            beam_obj.StartAnimation(&HSTRING::from("Offset.X"), &bx)?;
            beam_obj.StartAnimation(&HSTRING::from("Opacity"), &bo)?;
            Ok(())
        };
        let _ = go();
    }

    pub fn stop(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        if let Ok(head_obj) = self.head.cast::<CompositionObject>() {
            let _ = head_obj.StopAnimation(&HSTRING::from("Offset.X"));
            let _ = head_obj.StopAnimation(&HSTRING::from("Offset.Y"));
            let _ = head_obj.StopAnimation(&HSTRING::from("RotationAngleInDegrees"));
            let _ = head_obj.StopAnimation(&HSTRING::from("Opacity"));
        }
        if let Ok(glow_obj) = self.glow_root.cast::<CompositionObject>() {
            let _ = glow_obj.StopAnimation(&HSTRING::from("Opacity"));
        }
        if let Ok(blush_obj) = self.blush_root.cast::<CompositionObject>() {
            let _ = blush_obj.StopAnimation(&HSTRING::from("Opacity"));
        }
        if let Ok(beam_obj) = self.scan_beam.cast::<CompositionObject>() {
            let _ = beam_obj.StopAnimation(&HSTRING::from("Offset.X"));
            let _ = beam_obj.StopAnimation(&HSTRING::from("Opacity"));
        }
        for eye in [&self.left, &self.right] {
            if let Ok(o) = eye.root.cast::<CompositionObject>() {
                let _ = o.StopAnimation(&HSTRING::from("Scale"));
                let _ = o.StopAnimation(&HSTRING::from("RotationAngleInDegrees"));
            }
            for sp in [&eye.oval, &eye.crescent, &eye.heart, &eye.star] {
                if let Ok(o) = sp.cast::<CompositionObject>() {
                    let _ = o.StopAnimation(&HSTRING::from("Opacity"));
                }
            }
            let _ = eye.root.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
            let _ = eye.root.SetRotationAngleInDegrees(0.0);
            let _ = eye.oval.SetOpacity(1.0);
            let _ = eye.crescent.SetOpacity(0.0);
            let _ = eye.heart.SetOpacity(0.0);
            let _ = eye.star.SetOpacity(0.0);
        }
        let _ = self.head.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = self.head.SetRotationAngleInDegrees(0.0);
        let _ = self.head.SetOpacity(0.0);
        let _ = self.glow_root.SetOpacity(0.0);
        let _ = self.blush_root.SetOpacity(0.0);
        let _ = self.scan_beam.SetOpacity(0.0);
    }
}

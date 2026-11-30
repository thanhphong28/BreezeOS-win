use nacre_core::notch::mascot::{
    render_face_eye, render_face_mouth, render_spark_star, routine, EyeShape, Mood, MouthShape,
    BLUSH_X_DP, BLUSH_Y_DP, EYE_X_DP, EYE_Y_DP, MOUTH_Y_DP, SPARK_X_DP, SPARK_Y_DP,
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

const BLUSH_W_DP: f32 = 17.0;
const BLUSH_H_DP: f32 = 10.0;

struct EyeRig {
    root: ContainerVisual,
    sprites: [SpriteVisual; 6],
}

struct MouthRig {
    track: ContainerVisual,
    root: ContainerVisual,
    sprites: [SpriteVisual; 5],
}

pub struct MascotLayer {
    comp: Compositor,
    anchor: ContainerVisual,
    track_rig: ContainerVisual,
    face_root: ContainerVisual,
    blush_root: ContainerVisual,
    blushes: [SpriteVisual; 2],
    left: EyeRig,
    right: EyeRig,
    mouth: MouthRig,
    spark_root: ContainerVisual,
    spark_sprite: SpriteVisual,
    _surfaces: Vec<CompositionDrawingSurface>,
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
        // Pure native Notch surface — ZERO blue background, ZERO aura box!
        // The Notch pill itself IS the Mascot's sleek face.
        let anchor = comp.CreateContainerVisual()?;
        depth.Children()?.InsertAtTop(&anchor)?;

        let track_rig = comp.CreateContainerVisual()?;
        anchor.Children()?.InsertAtTop(&track_rig)?;

        let face_root = comp.CreateContainerVisual()?;
        face_root.SetOpacity(0.0)?;
        face_root.SetCenterPoint(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;
        track_rig.Children()?.InsertAtTop(&face_root)?;

        // Soft warm coral-rose cheek blushes flanking the outer cheeks of the Notch
        let blush_root = comp.CreateContainerVisual()?;
        blush_root.SetOpacity(0.0)?;
        face_root.Children()?.InsertAtTop(&blush_root)?;
        let blush_brush = comp.CreateRadialGradientBrush()?;
        blush_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(175, 255, 118, 162))?)?;
        blush_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.55, argb(68, 255, 105, 155))?)?;
        blush_brush
            .ColorStops()?
            .Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(0, 255, 95, 150))?)?;
        let blush_l = comp.CreateSpriteVisual()?;
        let blush_r = comp.CreateSpriteVisual()?;
        blush_l.SetBrush(&blush_brush)?;
        blush_r.SetBrush(&blush_brush)?;
        blush_root.Children()?.InsertAtTop(&blush_l)?;
        blush_root.Children()?.InsertAtTop(&blush_r)?;

        // Left & Right Full-Scale Hero Eyes
        let make_eye = || -> Result<EyeRig> {
            let root = comp.CreateContainerVisual()?;
            root.SetCenterPoint(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;
            let sprites = [
                comp.CreateSpriteVisual()?,
                comp.CreateSpriteVisual()?,
                comp.CreateSpriteVisual()?,
                comp.CreateSpriteVisual()?,
                comp.CreateSpriteVisual()?,
                comp.CreateSpriteVisual()?,
            ];
            for (i, s) in sprites.iter().enumerate() {
                if i > 0 {
                    s.SetOpacity(0.0)?;
                }
                root.Children()?.InsertAtTop(s)?;
            }
            face_root.Children()?.InsertAtTop(&root)?;
            Ok(EyeRig { root, sprites })
        };
        let left = make_eye()?;
        let right = make_eye()?;

        // Expressive Center Mouth with 2.5D spherical nose-plane parallax
        let mouth_track = comp.CreateContainerVisual()?;
        face_root.Children()?.InsertAtTop(&mouth_track)?;
        let mouth_root = comp.CreateContainerVisual()?;
        mouth_root.SetCenterPoint(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;
        mouth_track.Children()?.InsertAtTop(&mouth_root)?;
        let mouth_sprites = [
            comp.CreateSpriteVisual()?,
            comp.CreateSpriteVisual()?,
            comp.CreateSpriteVisual()?,
            comp.CreateSpriteVisual()?,
            comp.CreateSpriteVisual()?,
        ];
        for (i, s) in mouth_sprites.iter().enumerate() {
            if i > 0 {
                s.SetOpacity(0.0)?;
            }
            mouth_root.Children()?.InsertAtTop(s)?;
        }
        let mouth = MouthRig { track: mouth_track, root: mouth_root, sprites: mouth_sprites };

        // Crisp 4-point BreezeOS Starlight Spark (`✦`) at the upper-right temple
        let spark_root = comp.CreateContainerVisual()?;
        spark_root.SetCenterPoint(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;
        spark_root.SetScale(Vector3 { X: 0.0, Y: 0.0, Z: 1.0 })?;
        face_root.Children()?.InsertAtTop(&spark_root)?;
        let spark_sprite = comp.CreateSpriteVisual()?;
        spark_root.Children()?.InsertAtTop(&spark_sprite)?;

        let mut layer = Self {
            comp: comp.clone(),
            anchor,
            track_rig,
            face_root,
            blush_root,
            blushes: [blush_l, blush_r],
            left,
            right,
            mouth,
            spark_root,
            spark_sprite,
            _surfaces: Vec::new(),
            active: false,
        };
        layer.set_dpi(gfx, dpi);
        Ok(layer)
    }

    pub fn set_dpi(&mut self, gfx: &Gfx, dpi: f32) {
        let d = dpi.clamp(0.75, 4.0);
        let mut kept = Vec::with_capacity(14);
        let mut upload = |bmp: &nacre_core::notch::mascot::MascotBitmap| -> Option<windows::UI::Composition::CompositionSurfaceBrush> {
            let surf = gfx.surface_from_bgra(bmp.w, bmp.h, &bmp.bgra).ok()?;
            let br = self.comp.CreateSurfaceBrushWithSurface(&surf).ok()?;
            let _ = br.SetStretch(CompositionStretch::None);
            kept.push(surf);
            Some(br)
        };

        let mut eye_size = (34.0 * d, 30.0 * d);
        for (idx, shape) in EyeShape::ALL.into_iter().enumerate() {
            let bmp_l = render_face_eye(d, shape, true);
            eye_size = (bmp_l.w as f32, bmp_l.h as f32);
            if let Some(br_l) = upload(&bmp_l) {
                if shape == EyeShape::SassySlant {
                    let _ = self.left.sprites[idx].SetBrush(&br_l);
                    let bmp_r = render_face_eye(d, shape, false);
                    if let Some(br_r) = upload(&bmp_r) {
                        let _ = self.right.sprites[idx].SetBrush(&br_r);
                    }
                } else {
                    let _ = self.left.sprites[idx].SetBrush(&br_l);
                    let _ = self.right.sprites[idx].SetBrush(&br_l);
                }
            }
        }

        let mut mouth_size = (24.0 * d, 16.0 * d);
        for (idx, shape) in MouthShape::ALL.into_iter().enumerate() {
            let mbmp = render_face_mouth(d, shape);
            mouth_size = (mbmp.w as f32, mbmp.h as f32);
            if let Some(br) = upload(&mbmp) {
                let _ = self.mouth.sprites[idx].SetBrush(&br);
            }
        }

        let sbmp = render_spark_star(d);
        let spark_size = (sbmp.w as f32, sbmp.h as f32);
        if let Some(br) = upload(&sbmp) {
            let _ = self.spark_sprite.SetBrush(&br);
        }
        self._surfaces = kept;

        let (ew, eh) = eye_size;
        for (side, eye) in [(-1.0f32, &self.left), (1.0f32, &self.right)] {
            let _ = eye.root.SetOffset(Vector3 {
                X: side * EYE_X_DP * d,
                Y: EYE_Y_DP * d,
                Z: 0.0,
            });
            for sp in &eye.sprites {
                let _ = sp.SetSize(Vector2 { X: ew, Y: eh });
                let _ = sp.SetOffset(Vector3 { X: -ew * 0.5, Y: -eh * 0.5, Z: 0.0 });
            }
        }

        let (mw, mh) = mouth_size;
        let _ = self.mouth.track.SetOffset(Vector3 { X: 0.0, Y: MOUTH_Y_DP * d, Z: 0.0 });
        for sp in &self.mouth.sprites {
            let _ = sp.SetSize(Vector2 { X: mw, Y: mh });
            let _ = sp.SetOffset(Vector3 { X: -mw * 0.5, Y: -mh * 0.5, Z: 0.0 });
        }

        let (sw, sh) = spark_size;
        let _ = self.spark_root.SetOffset(Vector3 {
            X: SPARK_X_DP * d,
            Y: SPARK_Y_DP * d,
            Z: 0.0,
        });
        let _ = self.spark_sprite.SetSize(Vector2 { X: sw, Y: sh });
        let _ = self.spark_sprite.SetOffset(Vector3 { X: -sw * 0.5, Y: -sh * 0.5, Z: 0.0 });

        let (bw, bh) = (BLUSH_W_DP * d, BLUSH_H_DP * d);
        for (side, b) in [(-1.0f32, &self.blushes[0]), (1.0f32, &self.blushes[1])] {
            let _ = b.SetSize(Vector2 { X: bw, Y: bh });
            let _ = b.SetOffset(Vector3 {
                X: side * BLUSH_X_DP * d - bw * 0.5,
                Y: BLUSH_Y_DP * d - bh * 0.5,
                Z: 0.0,
            });
        }
    }

    pub fn layout(&self, x0: f32, w: f32, h: f32, springy: Option<(f32, u32)>) {
        let cx = x0 + w * 0.5;
        let cy = h * 0.50;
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
        // 2.5D spherical face turn: whole face tracks cursor smoothly, while center mouth shifts 22% extra!
        if let Ok(tr) = self.track_rig.cast::<CompositionObject>() {
            super::spring(&self.comp, &tr, "Offset.X", gx * 10.5 * d, 0.78, 115);
            super::spring(&self.comp, &tr, "Offset.Y", gy * 2.6 * d, 0.78, 115);
        }
        if let Ok(mt) = self.mouth.track.cast::<CompositionObject>() {
            super::spring(&self.comp, &mt, "Offset.X", gx * 2.4 * d, 0.74, 95);
            super::spring(&self.comp, &mt, "Offset.Y", (MOUTH_Y_DP + gy * 0.8) * d, 0.74, 95);
        }
    }

    pub fn play(&mut self, mood: Mood, dpi: f32, reduce_motion: bool) {
        if self.active {
            self.stop();
        }
        self.active = true;
        let d = dpi.clamp(0.75, 4.0);
        let r = routine(mood, reduce_motion);
        let total = dur(r.duration_ms);

        let go = || -> Result<()> {
            let velvet: CompositionEasingFunction = self
                .comp
                .CreateCubicBezierEasingFunction(Vector2 { X: 0.30, Y: 0.0 }, Vector2 { X: 0.18, Y: 1.0 })?
                .cast()?;
            let snappy: CompositionEasingFunction = self
                .comp
                .CreateCubicBezierEasingFunction(Vector2 { X: 0.22, Y: 1.24 }, Vector2 { X: 0.32, Y: 1.0 })?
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
                let initial = swaps.first().map(|s| s.1).unwrap_or(EyeShape::Squircle);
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

            let animate_mouth_swaps = |swaps: &[(f32, MouthShape)]| -> Result<()> {
                let initial = swaps.first().map(|s| s.1).unwrap_or(MouthShape::Smile);
                for (idx, shape) in MouthShape::ALL.into_iter().enumerate() {
                    let obj: CompositionObject = self.mouth.sprites[idx].cast()?;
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

            let face_obj: CompositionObject = self.face_root.cast()?;
            let blush_obj: CompositionObject = self.blush_root.cast()?;
            let le_obj: CompositionObject = self.left.root.cast()?;
            let re_obj: CompositionObject = self.right.root.cast()?;
            let mr_obj: CompositionObject = self.mouth.root.cast()?;
            let sp_obj: CompositionObject = self.spark_root.cast()?;

            face_obj.StartAnimation(&HSTRING::from("Offset.X"), &scalar_anim(r.face_x, d, &velvet)?)?;
            face_obj.StartAnimation(&HSTRING::from("Offset.Y"), &scalar_anim(r.face_y, d, &snappy)?)?;
            face_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.face_tilt, 1.0, &velvet)?)?;
            face_obj.StartAnimation(&HSTRING::from("Opacity"), &scalar_anim(r.opacity, 1.0, &velvet)?)?;
            blush_obj.StartAnimation(&HSTRING::from("Opacity"), &scalar_anim(r.blush, 1.0, &velvet)?)?;

            le_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.left_tilt, 1.0, &velvet)?)?;
            re_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.right_tilt, 1.0, &velvet)?)?;
            le_obj.StartAnimation(&HSTRING::from("Scale"), &vec3_scale_2d(r.left_scale, &velvet)?)?;
            re_obj.StartAnimation(&HSTRING::from("Scale"), &vec3_scale_2d(r.right_scale, &velvet)?)?;
            animate_eye_swaps(&self.left, r.left_swaps)?;
            animate_eye_swaps(&self.right, r.right_swaps)?;

            mr_obj.StartAnimation(&HSTRING::from("Offset.X"), &scalar_anim(r.mouth_parallax_x, d, &velvet)?)?;
            mr_obj.StartAnimation(&HSTRING::from("Scale"), &vec3_scale_2d(r.mouth_scale, &snappy)?)?;
            animate_mouth_swaps(r.mouth_swaps)?;

            sp_obj.StartAnimation(&HSTRING::from("Scale"), &vec3_scale_1d(r.spark_scale, &snappy)?)?;
            sp_obj.StartAnimation(&HSTRING::from("RotationAngleInDegrees"), &scalar_anim(r.spark_spin, 1.0, &velvet)?)?;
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
        stop_props(&self.face_root, &["Offset.X", "Offset.Y", "RotationAngleInDegrees", "Opacity"]);
        stop_props(&self.blush_root, &["Opacity"]);
        stop_props(&self.mouth.track, &["Offset.X", "Offset.Y"]);
        stop_props(&self.mouth.root, &["Offset.X", "Scale"]);
        stop_props(&self.spark_root, &["Scale", "RotationAngleInDegrees"]);

        for eye in [&self.left, &self.right] {
            stop_props(&eye.root, &["Scale", "RotationAngleInDegrees"]);
            let _ = eye.root.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
            let _ = eye.root.SetRotationAngleInDegrees(0.0);
            for (i, sp) in eye.sprites.iter().enumerate() {
                if let Ok(o) = sp.cast::<CompositionObject>() {
                    let _ = o.StopAnimation(&HSTRING::from("Opacity"));
                }
                let _ = sp.SetOpacity(if i == 0 { 1.0 } else { 0.0 });
            }
        }
        for (i, sp) in self.mouth.sprites.iter().enumerate() {
            if let Ok(o) = sp.cast::<CompositionObject>() {
                let _ = o.StopAnimation(&HSTRING::from("Opacity"));
            }
            let _ = sp.SetOpacity(if i == 0 { 1.0 } else { 0.0 });
        }

        let _ = self.track_rig.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = self.face_root.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = self.face_root.SetRotationAngleInDegrees(0.0);
        let _ = self.face_root.SetOpacity(0.0);
        let _ = self.blush_root.SetOpacity(0.0);
        let _ = self.mouth.root.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = self.mouth.root.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
        let _ = self.spark_root.SetScale(Vector3 { X: 0.0, Y: 0.0, Z: 1.0 });
        let _ = self.spark_root.SetRotationAngleInDegrees(0.0);
    }
}

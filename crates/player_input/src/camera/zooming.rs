use crate::camera::camera_settings::CameraSettings;
use crate::camera::main_camera::MainCamera;
use crate::camera::panning::SmoothPanning;
use bevy::input::ButtonInput;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::math::{VectorSpace, ops};
use bevy::prelude::{
    Component, KeyCode, MessageReader, Projection, Real, Res, Single, Time, Transform, Vec2,
    Window, With,
};
use common::constants::BevyResult;

/// How far can we zoom in?
const MIN_ZOOM: f32 = 0.25;

/// How far can we zoom out?
const MAX_ZOOM: f32 = 64.0;

/// Touchpads measure their distance in pixels. That many of them have the same effect as a single step of the mouse wheel.
const PIXELS_PER_STEP: f32 = 100.0;

/// How swiftly should the zooming motion slow down?
const ZOOM_SLOWDOWN: f32 = 10.0;

pub fn zoom_camera_with_buttons(
    settings: Res<CameraSettings>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    mut zoom_factor: Single<&mut SmoothZooming, With<MainCamera>>,
) {
    let mut dir: f32 = 0.0;
    if keys.pressed(KeyCode::KeyR) {
        dir += 1.0;
    }
    if keys.pressed(KeyCode::KeyF) {
        dir -= 1.0;
    }

    if dir.abs() < 0.01 {
        return;
    }

    zoom_factor.zoom_out(dir * time.delta_secs() * settings.zoom_speed_keyboard);
}

pub fn zoom_camera_with_scroll_wheel(
    settings: Res<CameraSettings>,
    mut scroll_event: MessageReader<MouseWheel>,
    mut zoom_factor: Single<&mut SmoothZooming, With<MainCamera>>,
) {
    for event in scroll_event.read() {
        let steps = match event.unit {
            MouseScrollUnit::Line => event.y,
            MouseScrollUnit::Pixel => event.y / PIXELS_PER_STEP,
        };
        zoom_factor.zoom_out(-steps * settings.zoom_speed_mouse);
    }
}

#[allow(clippy::type_complexity)]
pub fn animate_smooth_camera_zoom(
    time: Res<Time<Real>>,
    window: Single<&Window>,
    camera: Single<
        (
            &mut Transform,
            &mut Projection,
            &mut SmoothPanning,
            &SmoothZooming,
        ),
        With<MainCamera>,
    >,
) -> BevyResult {
    let (mut camera_transform, mut projection, mut smooth_pan, smooth_zoom) = camera.into_inner();
    let Projection::Orthographic(ref mut projection) = *projection else {
        return Err("Zooming non-orthographic projections is not supported!".into());
    };
    if smooth_zoom.is_not_needed_this_frame(projection.scale) {
        return Ok(());
    }

    // Don't pan to cursor while we the camera is being moved through other means, that feels weird
    let pan_to_mouse = !smooth_zoom.ignores_mouse
        && smooth_pan.is_not_needed_this_frame(camera_transform.translation);

    // In world space, from the center of the camera
    let offset_of_cursor = if pan_to_mouse {
        // TODO: Consider caching cursor pos and reuse it in case mouse movement delta is too big
        let center = window.size() * 0.5;
        let offset = window.cursor_position().unwrap_or(center) - center;
        Vec2::new(offset.x, -offset.y) * projection.scale
    } else {
        Vec2::default()
    };

    let old_scale = projection.scale;

    let t = time.delta_secs() * ZOOM_SLOWDOWN;
    projection.scale = if t < 1.0 {
        projection.scale.lerp(smooth_zoom.target, t)
    } else {
        // Disable smoothing if we got long frame times
        smooth_zoom.target
    };

    if pan_to_mouse {
        let ratio = projection.scale / old_scale;
        let delta = (1.0 - ratio) * offset_of_cursor;
        camera_transform.translation.x += delta.x;
        camera_transform.translation.y += delta.y;
        smooth_pan.target.x += delta.x;
        smooth_pan.target.y += delta.y;
    }

    Ok(())
}

#[derive(Component)]
pub struct SmoothZooming {
    target: f32,
    /// Whatever is below the mouse stays there otherwise.
    ignores_mouse: bool,
}

impl Default for SmoothZooming {
    fn default() -> Self {
        Self {
            target: 1.0,
            ignores_mouse: false,
        }
    }
}

impl SmoothZooming {
    /// Every step feels the same, no matter how far away the camera already is. Negative steps zoom in.
    fn zoom_out(&mut self, step: f32) {
        self.zoom_to(self.target * ops::exp(step));
    }

    /// Needs to know how large a pixel should be in world space.
    pub fn zoom_to(&mut self, pixel_size: f32) {
        self.target = pixel_size.clamp(MIN_ZOOM, MAX_ZOOM);
        self.ignores_mouse = false;
    }

    /// Same as [Self::zoom_to], but something else decides where the camera is going to be.
    pub fn zoom_to_center(&mut self, pixel_size: f32) {
        self.zoom_to(pixel_size);
        self.ignores_mouse = true;
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Returns true if the provided camera translation is close enough to the target location.
    pub fn is_not_needed_this_frame(&self, camera_scale: f32) -> bool {
        (camera_scale - self.target).abs() < 0.0005
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::ecs::message::Messages;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::touch::TouchPhase;
    use bevy::prelude::{Entity, OrthographicProjection, Vec3, World};
    use bevy::window::WindowResolution;
    use std::time::Duration;

    /// Nobody should have to scroll forever until the entire map is visible.
    #[test]
    fn every_step_has_the_same_effect() {
        let mut zooming = SmoothZooming::default();
        for _ in 0..3 {
            let before = zooming.target;
            zooming.zoom_out(0.2);
            assert!((zooming.target / before - ops::exp(0.2)).abs() < 0.001);
        }
        zooming.zoom_out(-0.6);
        assert!((zooming.target - 1.0).abs() < 0.001);

        zooming.zoom_out(100.0);
        assert_eq!(MAX_ZOOM, zooming.target);
        zooming.zoom_out(-100.0);
        assert_eq!(MIN_ZOOM, zooming.target);
    }

    #[test]
    fn touchpads_do_not_jump_to_the_end() {
        let mut world = World::new();
        world.init_resource::<CameraSettings>();
        world.init_resource::<Messages<MouseWheel>>();
        let camera = (world.spawn((MainCamera, SmoothZooming::default()))).id();
        let mut zoom_after = |unit: MouseScrollUnit, y: f32| {
            world.entity_mut(camera).insert(SmoothZooming::default());
            world.resource_mut::<Messages<MouseWheel>>().clear();
            world.write_message(MouseWheel {
                unit,
                x: 0.0,
                y,
                window: Entity::PLACEHOLDER,
                phase: TouchPhase::Moved,
            });
            (world.run_system_once(zoom_camera_with_scroll_wheel)).unwrap();
            world.get::<SmoothZooming>(camera).unwrap().target
        };
        let wheel = zoom_after(MouseScrollUnit::Line, -1.0);
        let touchpad = zoom_after(MouseScrollUnit::Pixel, -PIXELS_PER_STEP);
        assert!(wheel > 1.0);
        assert_eq!(wheel, touchpad);
    }

    #[test]
    fn whatever_is_below_the_mouse_stays_there() {
        let mut world = World::new();
        let mut time = Time::<Real>::default();
        time.advance_by(Duration::from_millis(20));
        world.insert_resource(time);

        let mut window = Window {
            resolution: WindowResolution::new(800, 600),
            ..Default::default()
        };
        window.set_cursor_position(Some(Vec2::new(500.0, 200.0)));
        world.spawn(window);
        let mut zooming = SmoothZooming::default();
        zooming.zoom_out(1.0);
        let camera = (
            MainCamera,
            Transform::from_xyz(10.0, 20.0, 0.0),
            Projection::from(OrthographicProjection::default_2d()),
            SmoothPanning {
                target: Vec3::new(10.0, 20.0, 0.0),
            },
            zooming,
        );
        let camera = world.spawn(camera).id();

        let below_mouse = |world: &World| {
            let Projection::Orthographic(projection) = world.get(camera).unwrap() else {
                panic!("It's a 2D game");
            };
            let position = world.get::<Transform>(camera).unwrap().translation;
            position.truncate() + Vec2::new(100.0, 100.0) * projection.scale
        };
        let before = below_mouse(&world);
        for _ in 0..3 {
            let position = *world.get::<Transform>(camera).unwrap();
            let result: BevyResult = world.run_system_once(animate_smooth_camera_zoom).unwrap();
            result.unwrap();
            assert_ne!(position, *world.get(camera).unwrap());
            assert!(before.distance(below_mouse(&world)) < 0.01);
        }
    }
}

//! Low-resolution canvas with integer nearest-neighbour upscaling.

use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::{PrimaryWindow, WindowResized};

use crate::quality::{Quality, upscale_for};

/// The 3D camera that renders the world into the canvas. Move this one.
#[derive(Component, Debug)]
pub struct WorldCamera;

#[derive(Component, Debug)]
struct Canvas;

#[derive(Component, Debug)]
struct OuterCamera;

#[derive(Resource, Debug)]
struct CanvasImage(Handle<Image>);

const SCREEN_LAYER: RenderLayers = RenderLayers::layer(1);

/// Sets up the canvas, the world camera and the upscaling camera.
#[derive(Debug, Default)]
pub struct PixelCanvasPlugin;

impl Plugin for PixelCanvasPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Quality>()
            .add_systems(Startup, setup)
            .add_systems(Update, fit_canvas);
    }
}

fn canvas_size(window: UVec2, quality: Quality) -> (UVec2, u32) {
    let scale = upscale_for(window.y, quality.canvas_height());
    let size = (window / scale).max(UVec2::ONE);
    (size, scale)
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    quality: Res<Quality>,
    window: Single<&Window, With<PrimaryWindow>>,
) {
    let (size, scale) = canvas_size(window.physical_size(), *quality);
    let image = images.add(Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Bgra8UnormSrgb,
        None,
    ));
    commands.insert_resource(CanvasImage(image.clone()));

    commands.spawn((
        Camera3d::default(),
        Camera {
            order: -1,
            ..default()
        },
        RenderTarget::Image(image.clone().into()),
        Msaa::Off,
        Transform::from_xyz(0.0, 48.0, 0.0).looking_to(Vec3::new(1.0, -0.35, 1.0), Vec3::Y),
        WorldCamera,
    ));

    commands.spawn((Sprite::from_image(image), Canvas, SCREEN_LAYER));
    commands.spawn((
        Camera2d,
        Camera {
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        Msaa::Off,
        Projection::Orthographic(OrthographicProjection {
            scale: 1.0 / scale as f32,
            ..OrthographicProjection::default_2d()
        }),
        OuterCamera,
        SCREEN_LAYER,
    ));
}

/// Keeps the canvas pixel-perfect when the window or the preset changes.
///
/// Resizing a render-target image in place leaves the camera bound to the old
/// GPU texture, so a new target is created and swapped into the camera and the
/// canvas sprite instead.
#[allow(clippy::too_many_arguments)]
fn fit_canvas(
    mut resized: MessageReader<WindowResized>,
    quality: Res<Quality>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut canvas: ResMut<CanvasImage>,
    mut images: ResMut<Assets<Image>>,
    mut projection: Single<&mut Projection, With<OuterCamera>>,
    mut target: Single<&mut RenderTarget, With<WorldCamera>>,
    mut sprite: Single<&mut Sprite, With<Canvas>>,
) {
    let window_changed = resized.read().count() > 0;
    if !window_changed && !quality.is_changed() {
        return;
    }
    let (size, scale) = canvas_size(window.physical_size(), *quality);
    let current = images.get(&canvas.0).map(Image::size);
    if current != Some(size) {
        let image = images.add(Image::new_target_texture(
            size.x,
            size.y,
            TextureFormat::Bgra8UnormSrgb,
            None,
        ));
        let old = std::mem::replace(&mut canvas.0, image.clone());
        **target = RenderTarget::Image(image.clone().into());
        sprite.image = image;
        images.remove(&old);
    }
    if let Projection::Orthographic(ortho) = &mut **projection {
        // Physical pixels per canvas pixel, corrected for the window's DPI scale.
        ortho.scale = window.scale_factor() / scale as f32;
    }
}

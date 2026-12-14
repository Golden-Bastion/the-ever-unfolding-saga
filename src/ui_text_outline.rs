//! Lightweight glyph outlines for the shared Bevy UI text layer.
//!
//! Bevy exposes text shadows but not a native glyph-stroke component. This
//! renderer extraction pass stamps a small ring of dark glyph copies beneath
//! the original text, keeping layout, wrapping, and text content unchanged.

use bevy::asset::AssetId;
use bevy::camera::visibility::InheritedVisibility;
use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::render::{Extract, ExtractSchedule, RenderApp};
use bevy::text::{EditableText, TextLayoutInfo};
use bevy::ui::{
    CalculatedClip, ComputedNode, ComputedStackIndex, ComputedUiTargetCamera, UiGlobalTransform,
};
use bevy::ui_render::{
    extract_text_shadows, stack_z_offsets, ExtractedGlyph, ExtractedUiItem, ExtractedUiNode,
    ExtractedUiNodes, RenderUiSystems, UiCameraMap,
};

#[derive(Component, Clone, Copy)]
struct UiTextOutline {
    width: f32,
    color: Color,
}

impl Default for UiTextOutline {
    fn default() -> Self {
        Self {
            width: 0.65,
            color: Color::srgba(0.012, 0.010, 0.008, 0.96),
        }
    }
}

/// Adds the shared outline treatment to UI text roots as they are created.
pub(crate) fn install(app: &mut App) {
    app.add_systems(PostUpdate, attach_ui_text_outlines);

    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app.add_systems(
            ExtractSchedule,
            extract_ui_text_outlines
                .after(extract_text_shadows)
                .in_set(RenderUiSystems::ExtractTextShadows),
        );
    }
}

fn attach_ui_text_outlines(
    mut commands: Commands,
    text_roots: Query<Entity, (With<Text>, Without<UiTextOutline>)>,
) {
    for entity in &text_roots {
        commands.entity(entity).insert(UiTextOutline::default());
    }
}

fn insert_outline_batch(
    commands: &mut Commands,
    extracted_uinodes: &mut ExtractedUiNodes,
    source_entity: Entity,
    camera_entity: Entity,
    transform: Affine2,
    z_order: f32,
    clip: Option<CalculatedClip>,
    texture: AssetId<Image>,
    glyphs: Vec<ExtractedGlyph>,
) {
    if glyphs.is_empty() {
        return;
    }

    extracted_uinodes
        .uinodes
        .entry(source_entity.into())
        .or_insert_with(|| (camera_entity, Default::default()))
        .1
        .insert(
            commands.spawn_empty().id(),
            ExtractedUiNode {
                transform,
                z_order,
                image: texture,
                clip,
                item: ExtractedUiItem::Glyphs { glyphs },
            },
        );
}

struct UiTextOutlineBatch {
    source_entity: Entity,
    camera_entity: Entity,
    transform: Affine2,
    z_order: f32,
    clip: Option<CalculatedClip>,
    texture: AssetId<Image>,
    glyphs: Vec<ExtractedGlyph>,
}

fn extract_ui_text_outlines(
    mut commands: Commands,
    mut extracted_uinodes: ResMut<ExtractedUiNodes>,
    text_query: Extract<
        Query<(
            Entity,
            &ComputedNode,
            &ComputedStackIndex,
            &UiGlobalTransform,
            &ComputedUiTargetCamera,
            &InheritedVisibility,
            Option<&CalculatedClip>,
            &TextLayoutInfo,
            &UiTextOutline,
            Option<&EditableText>,
        )>,
    >,
    camera_map: Extract<UiCameraMap>,
) {
    let extracted_uinodes = &mut *extracted_uinodes;
    let mut camera_mapper = camera_map.get_mapper();
    let mut outline_batches = Vec::new();

    for (
        entity,
        node,
        stack_index,
        global_transform,
        target_camera,
        inherited_visibility,
        maybe_clip,
        text_layout,
        outline,
        editable_text,
    ) in extracted_uinodes
        .changed
        .iter()
        .flat_map(|main_entity| text_query.get(main_entity.entity()).ok())
    {
        let stack_index = stack_index.0;
        if !inherited_visibility.get() || node.is_empty() || outline.width <= 0.0 {
            continue;
        }
        let Some(camera_entity) = camera_mapper.map(target_camera) else {
            continue;
        };

        let scale_factor = 1.0 / node.inverse_scale_factor();
        let width = (outline.width * scale_factor).ceil().clamp(1.0, 2.0) as i32;
        let width_squared = width.pow(2);
        let color: LinearRgba = outline.color.into();
        let transform = Affine2::from(*global_transform)
            * Affine2::from_translation(
                node.content_box().min
                    - editable_text.map_or(Vec2::ZERO, |text| text.viewport.offset),
            );
        let clip = if editable_text.is_some() {
            Some(
                maybe_clip
                    .cloned()
                    .unwrap_or_default()
                    .with_rect(node.content_box(), global_transform),
            )
        } else {
            maybe_clip.cloned()
        };
        let z_order = stack_index as f32 + stack_z_offsets::TEXT - 0.001;

        let mut current_texture: Option<AssetId<Image>> = None;
        let mut glyphs = Vec::new();
        for glyph in &text_layout.glyphs {
            let texture = glyph.atlas_info.texture;
            if let Some(previous_texture) = current_texture {
                if previous_texture != texture {
                    outline_batches.push(UiTextOutlineBatch {
                        source_entity: entity,
                        camera_entity,
                        transform,
                        z_order,
                        clip: clip.clone(),
                        texture: previous_texture,
                        glyphs: std::mem::take(&mut glyphs),
                    });
                }
            }
            current_texture = Some(texture);

            for offset_x in -width..=width {
                let height = ((width_squared - offset_x.pow(2)).abs() as f32)
                    .sqrt()
                    .ceil() as i32;
                for offset_y in -height..=height {
                    if offset_x == 0 && offset_y == 0 {
                        continue;
                    }
                    glyphs.push(ExtractedGlyph {
                        color,
                        translation: glyph.position + Vec2::new(offset_x as f32, offset_y as f32),
                        rect: glyph.atlas_info.rect,
                    });
                }
            }
        }

        if let Some(texture) = current_texture {
            outline_batches.push(UiTextOutlineBatch {
                source_entity: entity,
                camera_entity,
                transform,
                z_order,
                clip,
                texture,
                glyphs,
            });
        }
    }

    // Do not mutate the extracted node map while iterating its changed-entity
    // set above. Apply the collected batches only after that immutable borrow ends.
    for batch in outline_batches {
        insert_outline_batch(
            &mut commands,
            extracted_uinodes,
            batch.source_entity,
            batch.camera_entity,
            batch.transform,
            batch.z_order,
            batch.clip,
            batch.texture,
            batch.glyphs,
        );
    }
}

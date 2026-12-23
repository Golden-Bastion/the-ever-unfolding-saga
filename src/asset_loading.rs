//! Runtime loading for protected base assets and mod-owned assets.
//! Bare paths are base-game references and can be replaced by the highest-priority
//! enabled mod. Explicit mod references use stable manifest IDs: mod:<id>/<path>.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::{Assets, Font, Handle, Image};

pub(crate) fn load_font_from_data(
    fonts: &mut Assets<Font>,
    reference: &str,
) -> Result<Handle<Font>, String> {
    let path = crate::mod_manager::resolve_asset_reference(reference)
        .map_err(|error| error.to_string())?;
    if path.extension().and_then(|value| value.to_str()) != Some("ttf") {
        return Err(format!(
            "only TrueType font assets are supported: {}",
            path.display()
        ));
    }
    let bytes = fs::read(&path)
        .map_err(|error| format!("could not read font {}: {error}", path.display()))?;
    Ok(fonts.add(Font::from_bytes(bytes)))
}

pub(crate) fn load_image_from_data(
    images: &mut Assets<Image>,
    reference: &str,
) -> Result<Handle<Image>, String> {
    let path = crate::mod_manager::resolve_asset_reference(reference)
        .map_err(|error| error.to_string())?;
    if path.extension().and_then(|value| value.to_str()) != Some("png") {
        return Err(format!(
            "only PNG image assets are supported: {}",
            path.display()
        ));
    }
    let bytes = fs::read(&path)
        .map_err(|error| format!("could not read asset {}: {error}", path.display()))?;
    let mut image = Image::from_buffer(
        &bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::nearest(),
        RenderAssetUsages::default(),
    )
    .map_err(|error| format!("could not decode PNG asset {}: {error}", path.display()))?;
    image.sampler = ImageSampler::nearest();
    Ok(images.add(image))
}

/// Resolve a trusted mod-aware GLB reference and stage it under Bevy's private
/// asset root. GLB is required to be self-contained so model loading cannot
/// escape the managed asset directory through external URI references.
pub(crate) fn stage_gltf_for_asset_server(reference: &str) -> Result<Option<String>, String> {
    let source = match crate::mod_manager::resolve_asset_reference(reference) {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not resolve 3D model {reference}: {error}")),
    };
    if source.extension().and_then(|value| value.to_str()) != Some("glb") {
        return Err(format!("only binary glTF (.glb) models are supported: {}", source.display()));
    }

    let metadata = fs::metadata(&source)
        .map_err(|error| format!("could not inspect model {}: {error}", source.display()))?;
    const MAX_MODEL_BYTES: u64 = 128 * 1024 * 1024;
    if !(12..=MAX_MODEL_BYTES).contains(&metadata.len()) {
        return Err(format!(
            "GLB model size must be between 12 bytes and {MAX_MODEL_BYTES} bytes: {}",
            source.display()
        ));
    }

    let bytes = fs::read(&source)
        .map_err(|error| format!("could not read model {}: {error}", source.display()))?;
    validate_glb_header(&bytes, &source.display().to_string())?;

    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let relative_path = format!("models/{:016x}.glb", hasher.finish());
    let destination = crate::game_paths::GamePaths::get()
        .asset_server_dir
        .join(&relative_path);
    let parent = destination
        .parent()
        .ok_or_else(|| "staged GLB path has no parent directory".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("could not prepare model cache: {error}"))?;
    if !destination.exists() {
        fs::write(&destination, &bytes)
            .map_err(|error| format!("could not stage model {}: {error}", destination.display()))?;
    }

    Ok(Some(relative_path))
}

fn validate_glb_header(bytes: &[u8], source: &str) -> Result<(), String> {
    if bytes.len() < 12 || &bytes[..4] != b"glTF" {
        return Err(format!("invalid GLB header: {source}"));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let declared_length = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if version != 2 || usize::try_from(declared_length).ok() != Some(bytes.len()) {
        return Err(format!("GLB must use version 2 and declare its exact file length: {source}"));
    }
    Ok(())
}

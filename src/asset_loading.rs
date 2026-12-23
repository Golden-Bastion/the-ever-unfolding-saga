//! Runtime loading for protected base assets and mod-owned assets.
//! Bare paths are base-game references and can be replaced by the highest-priority
//! enabled mod. Explicit mod references use stable manifest IDs: mod:<id>/<path>.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use bevy::asset::io::{AssetReader, AssetReaderError, PathStream, Reader, VecReader};
use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::{Assets, Font, Handle, Image};

/// Reads validated, staged mod models from the app's writable data directory.
///
/// Bevy's Android default reader only sees assets bundled inside the APK. Mod
/// models live in app-private writable storage, so they use a dedicated source
/// backed by the filesystem on every supported platform.
pub(crate) struct StagedModAssetReader {
    root: PathBuf,
}

impl StagedModAssetReader {
    pub(crate) fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn resolve(&self, path: &Path) -> Result<PathBuf, AssetReaderError> {
        if path.as_os_str().is_empty()
            || path
                .components()
                .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err(AssetReaderError::NotFound(path.to_path_buf()));
        }
        Ok(self.root.join(path))
    }
}

impl AssetReader for StagedModAssetReader {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let resolved = self.resolve(path)?;
        let bytes = fs::read(&resolved).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                AssetReaderError::NotFound(path.to_path_buf())
            } else {
                AssetReaderError::Io(Arc::new(error))
            }
        })?;
        Ok(VecReader::new(bytes))
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        Err::<VecReader, AssetReaderError>(AssetReaderError::NotFound(path.to_path_buf()))
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        Err(AssetReaderError::NotFound(path.to_path_buf()))
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        let Ok(resolved) = self.resolve(path) else {
            return Ok(false);
        };
        Ok(resolved.is_dir())
    }
}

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
        return Err(format!(
            "only binary glTF (.glb) models are supported: {}",
            source.display()
        ));
    }

    let metadata = fs::metadata(&source)
        .map_err(|error| format!("could not inspect model {}: {error}", source.display()))?;
    const MAX_MODEL_BYTES: u64 = 64 * 1024 * 1024;
    if !(12..=MAX_MODEL_BYTES).contains(&metadata.len()) {
        return Err(format!(
            "GLB model size must be between 12 bytes and {MAX_MODEL_BYTES} bytes: {}",
            source.display()
        ));
    }

    let bytes = fs::read(&source)
        .map_err(|error| format!("could not read model {}: {error}", source.display()))?;
    validate_gltf_binary(&bytes, &source.display().to_string())?;

    let mut hasher = DefaultHasher::new();
    reference.hash(&mut hasher);
    let relative_path = format!("models/{:016x}.glb", hasher.finish());
    let destination = crate::game_paths::GamePaths::get()
        .asset_server_dir
        .join(&relative_path);
    let parent = destination
        .parent()
        .ok_or_else(|| "staged GLB path has no parent directory".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("could not prepare model cache: {error}"))?;
    fs::write(&destination, &bytes)
        .map_err(|error| format!("could not stage model {}: {error}", destination.display()))?;

    Ok(Some(relative_path))
}

pub(crate) fn validate_gltf_binary(bytes: &[u8], source: &str) -> Result<(), String> {
    if bytes.len() < 20 || &bytes[..4] != b"glTF" {
        return Err(format!("invalid GLB header: {source}"));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let declared_length = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if version != 2 || usize::try_from(declared_length).ok() != Some(bytes.len()) {
        return Err(format!(
            "GLB must use version 2 and declare its exact file length: {source}"
        ));
    }

    let json_length = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    let json_type = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let json_end = 20usize
        .checked_add(json_length)
        .ok_or_else(|| format!("GLB JSON chunk length overflows: {source}"))?;
    if json_type != 0x4E4F_534A || !json_length.is_multiple_of(4) || json_end > bytes.len() {
        return Err(format!(
            "GLB must begin with a complete JSON chunk: {source}"
        ));
    }
    let document: serde_json::Value = serde_json::from_slice(&bytes[20..json_end])
        .map_err(|error| format!("GLB JSON chunk is invalid for {source}: {error}"))?;
    reject_external_gltf_uris(&document, source)?;
    Ok(())
}

fn reject_external_gltf_uris(value: &serde_json::Value, source: &str) -> Result<(), String> {
    match value {
        serde_json::Value::Object(object) => {
            for (key, nested) in object {
                if key == "uri" && nested.as_str().is_none_or(|uri| !uri.starts_with("data:")) {
                    return Err(format!(
                        "GLB {source} references an external resource; embed buffers and textures inside the GLB"
                    ));
                }
                reject_external_gltf_uris(nested, source)?;
            }
        }
        serde_json::Value::Array(values) => {
            for nested in values {
                reject_external_gltf_uris(nested, source)?;
            }
        }
        _ => {}
    }
    Ok(())
}

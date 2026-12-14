//! Asset bytes: content-addressed, and checked to be what their media type says, so nothing that can
//! run (a script dressed as an image, a WebAssembly module) rides along in a bundle that runs no code.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use dotwork_brushwork::dwpt::{validate_dwpt, DWPT_MIME_TYPE};
use dotwork_runtime::schema::{BundleAsset, RuntimeClass, SpirvTarget, SPIRV_MIME_TYPE};
use image::ImageFormat;

use crate::export::error::{ExportError, Result};
use crate::export::hash::{content_hash, hash_hex};

/// The file extension a chunk of this media type gets (`assets/<hash>.<ext>`).
pub fn extension_for(mime_type: &str) -> &'static str {
    match essence(mime_type).as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/avif" => "avif",
        "application/json" => "json",
        "text/plain" => "txt",
        "model/gltf-binary" => "glb",
        SPIRV_MIME_TYPE => "spv",
        DWPT_MIME_TYPE => "dwpt",
        _ => "bin",
    }
}

/// Whether bytes of this media type are binary: anything but JSON and `text/*`. A bundle holding
/// any is written as ZIP by [`crate::export::Container::Auto`].
pub fn is_binary_media(mime_type: &str) -> bool {
    let mime = essence(mime_type);
    !(mime == "application/json" || mime.ends_with("+json") || mime.starts_with("text/"))
}

/// `image/png; charset=x` -> `image/png`.
fn essence(mime_type: &str) -> String {
    mime_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase()
}

fn image_format(mime: &str) -> Option<ImageFormat> {
    match mime {
        "image/png" => Some(ImageFormat::Png),
        "image/webp" => Some(ImageFormat::WebP),
        "image/jpeg" => Some(ImageFormat::Jpeg),
        "image/gif" => Some(ImageFormat::Gif),
        "image/avif" => Some(ImageFormat::Avif),
        _ => None,
    }
}

/// The WebAssembly magic: `\0asm`.
const WASM_MAGIC: &[u8] = b"\0asm";

/// Checks one asset's bytes against its record: the content hash, the byte count, and that the bytes
/// are what the media type says (an image's signature, a SPIR-V header, JSON that parses, UTF-8
/// text). A WebAssembly module is refused unless the bundle runs in a sandboxed frame.
pub fn check_asset(key: &str, asset: &BundleAsset, bytes: &[u8], runtime_class: &RuntimeClass) -> Result<()> {
    let name = format!("Asset \"{key}\"");
    if hash_hex(&asset.hash).is_none() {
        return Err(ExportError::Container(format!(
            "{name} has hash \"{}\"; a content hash is \"sha256:\" and 64 lower-case hex digits.",
            asset.hash
        )));
    }
    let actual = content_hash(bytes);
    if actual != asset.hash {
        return Err(ExportError::Container(format!("{name}'s bytes hash to {actual}, not the {} it records.", asset.hash)));
    }
    if let Some(count) = asset.bytes {
        if count != bytes.len() as u64 {
            return Err(ExportError::Container(format!("{name} records {count} bytes and has {}.", bytes.len())));
        }
    }
    let mime = essence(&asset.mime_type);
    if bytes.starts_with(WASM_MAGIC) && *runtime_class != RuntimeClass::WebFrame {
        return Err(ExportError::Container(format!(
            "{name} is a WebAssembly module; only a web-frame bundle may carry code."
        )));
    }
    if let Some(format) = image_format(&mime) {
        match image::guess_format(bytes) {
            Ok(found) if found == format => {}
            _ => {
                return Err(ExportError::Container(format!(
                    "{name} says it is {mime}, and its bytes don't start like one."
                )))
            }
        }
    } else if mime == SPIRV_MIME_TYPE {
        SpirvTarget::bytes_to_words(bytes).map_err(|problem| ExportError::Container(format!("{name}: {problem}")))?;
    } else if mime == DWPT_MIME_TYPE {
        validate_dwpt(bytes).map_err(|problem| ExportError::Container(format!("{name}: {problem}")))?;
    } else if mime == "application/json" {
        serde_json::from_slice::<serde_json::Value>(bytes)
            .map_err(|error| ExportError::Container(format!("{name} says it is JSON and doesn't parse: {error}.")))?;
    } else if mime.starts_with("text/") && std::str::from_utf8(bytes).is_err() {
        return Err(ExportError::Container(format!("{name} says it is {mime} and isn't UTF-8.")));
    }
    Ok(())
}

pub(crate) fn encode_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub(crate) fn decode_base64(key: &str, text: &str) -> Result<Vec<u8>> {
    STANDARD
        .decode(text.trim())
        .map_err(|error| ExportError::Container(format!("Asset \"{key}\"'s dataBase64 isn't base64: {error}.")))
}

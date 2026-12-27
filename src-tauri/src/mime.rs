//! File types by name. Types stored in a container are untrusted and ignored.

pub fn of(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "3gp" => "video/3gpp",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "txt" | "log" | "csv" => "text/plain",
        "md" => "text/markdown",
        _ => "application/octet-stream",
    }
}

/// Types the media address may serve. Nothing here can run as a page.
pub fn media(name: &str) -> Option<&'static str> {
    Some(of(name)).filter(|m| ["image/", "video/", "audio/"].iter().any(|p| m.starts_with(p)))
}
